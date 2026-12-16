use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Response};
use serde_json::Value;
use std::time::{Duration, SystemTime};
use uuid::Uuid;

pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._:".contains(&c))
}

#[derive(Clone, Debug)]
pub struct Model {
    pub slug: String,
    pub window: Option<u64>,
    pub budget: Option<usize>,
}

impl Model {
    fn from_metadata(slug: &str, row: &Value) -> Self {
        let positive = |key: &str| row[key].as_u64().filter(|n| *n > 0);
        let window = positive("context_window")
            .or_else(|| positive("context_window_size"))
            .or_else(|| positive("context_length"))
            .or(match slug {
                "gpt-6.3-astra" | "gpt-6.2-sol" | "gpt-6.2-astra" | "gpt-6.1-terra"
                | "gpt-6.1-sol" => Some(828_000),
                _ => None,
            });
        let budget = window.map(|n| {
            let percent = positive("effective_context_window_percent")
                .filter(|p| *p <= 100)
                .unwrap_or(100);
            let usable = n.saturating_mul(percent) / 100;
            let capped = usable.min(positive("auto_compact_token_limit").unwrap_or(usable));
            // One serialized byte per available token before the 80% threshold.
            usize::try_from(capped.min(2 * 1024 * 1024)).unwrap_or(0)
        });
        Self {
            slug: slug.into(),
            window,
            budget,
        }
    }

    pub fn describe(&self) -> String {
        match self.window {
            Some(tokens) => format!("{}\t{tokens} tokens", self.slug),
            None => format!("{}\tcontext unknown", self.slug),
        }
    }
}

#[cfg(not(test))]
fn request(
    http: &Client,
    method: reqwest::Method,
    path: &str,
    bearer: &str,
) -> Result<reqwest::RequestBuilder> {
    Ok(http
        .request(method, format!("https://api.openai.com/v1/{path}"))
        .bearer_auth(bearer))
}

#[cfg(test)]
fn request(
    http: &Client,
    method: reqwest::Method,
    path: &str,
    _: &str,
) -> Result<reqwest::RequestBuilder> {
    let port: u16 = std::env::var("ONETOOL_TEST_PORT")?.parse()?;
    Ok(http.request(method, format!("http://127.0.0.1:{port}/v1/{path}")))
}

pub async fn models(http: &Client, bearer: &str) -> Result<Vec<Model>> {
    let body: Value = request(http, reqwest::Method::GET, "models", bearer)?
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    catalog(&body)
}

fn catalog(body: &Value) -> Result<Vec<Model>> {
    let rows = body["models"]
        .as_array()
        .or_else(|| body["data"].as_array())
        .context("missing ChatGPT model catalog")?;
    Ok(rows
        .iter()
        .filter_map(|row| {
            if !row["visibility"].is_null() && row["visibility"] != "list" {
                return None;
            }
            let slug = row["slug"]
                .as_str()
                .or_else(|| row["id"].as_str())
                .filter(|s| valid_slug(s))?;
            Some(Model::from_metadata(slug, row))
        })
        .collect())
}

pub async fn select_model(http: &Client, bearer: &str, requested: Option<&str>) -> Result<Model> {
    if let Some(slug) = requested {
        ensure!(valid_slug(slug), "invalid model slug");
    }
    let catalog = models(http, bearer).await;
    let model = if let Some(slug) = requested {
        // The requested slug is still usable, but budget trimming loses the
        // catalog's context window, so say why instead of degrading silently.
        catalog
            .unwrap_or_else(|error| {
                eprintln!(
                    "Warning: model catalog unavailable ({error:#}); using {slug} with default context limits."
                );
                Vec::new()
            })
            .into_iter()
            .find(|m| m.slug == slug)
            .unwrap_or_else(|| Model::from_metadata(slug, &Value::Null))
    } else {
        catalog?
            .into_iter()
            .next()
            .context("no available ChatGPT models")?
    };
    let window = model.window.map_or_else(
        || "window not reported".to_owned(),
        |n| format!("{n} token window"),
    );
    crate::progress::detail(format_args!("MODEL    {}  |  {window}", model.slug));
    Ok(model)
}

#[test]
fn positive_catalog_windows_precede_fallbacks() -> Result<()> {
    let rows = catalog(&serde_json::json!({"models":[
        {"slug":"gpt-6.3-astra","context_window":272000},
        {"slug":"gpt-6.2-sol","context_window":500000},
        {"id":"gpt-6.2-astra","context_length":272000},
        {"slug":"gpt-6.1-terra","context_window_size":500000},
        {"slug":"gpt-6.1-sol"},
        {"slug":"gpt-6.2-sol-preview","context_window":500000}
    ]}))?;
    assert_eq!(rows.len(), 6);
    for (model, expected) in rows
        .iter()
        .zip([272_000, 500_000, 272_000, 500_000, 828_000, 500_000])
    {
        assert_eq!(
            model.describe(),
            format!("{}\t{expected} tokens", model.slug)
        );
        assert_eq!(model.budget, Some(expected));
    }
    assert_eq!(rows[5].window, Some(500_000));
    Ok(())
}

#[test]
fn model_windows_are_per_slug_and_never_guessed() -> Result<()> {
    let rows = catalog(&serde_json::json!({"models":[
        {"slug":"a","visibility":"list","context_window":400000,"effective_context_window_percent":95},
        {"slug":"b","context_window":1000000,"auto_compact_token_limit":800000},
        {"slug":"hidden","visibility":"hide","context_window":1},
        {"slug":"c","context_window":0}
    ]}))?;
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].window, Some(400000));
    assert_eq!(rows[0].budget, Some(380000));
    assert_eq!(rows[1].budget, Some(800000));
    assert_eq!(rows[2].budget, None);
    assert_eq!(
        catalog(&serde_json::json!({"data":[{"id":"plain"}]}))?[0].window,
        None
    );
    Ok(())
}

fn retry_after(r: &Response) -> Option<Duration> {
    let header = r.headers().get("retry-after")?.to_str().ok()?;
    header.parse().ok().map(Duration::from_secs).or_else(|| {
        Some(
            httpdate::parse_http_date(header)
                .ok()?
                .duration_since(SystemTime::now())
                .unwrap_or_default(),
        )
    })
}

pub struct Completion {
    pub items: Vec<Value>,
    pub usage: Value,
}

pub async fn respond(http: &Client, bearer: &str, request: &Value) -> Result<Completion> {
    respond_counted(http, bearer, request, |_| {}).await
}

pub async fn respond_counted(
    http: &Client,
    bearer: &str,
    request: &Value,
    on_attempt: impl Fn(bool),
) -> Result<Completion> {
    send_counted(
        self::request(http, reqwest::Method::POST, "responses", bearer)?.json(request),
        on_attempt,
    )
    .await
}

const MODEL_BUDGET: Duration = Duration::from_secs(600);
const ATTEMPTS: u32 = 3;

#[cfg(test)]
async fn send(req: reqwest::RequestBuilder) -> Result<Completion> {
    send_counted(req, |_| {}).await
}

async fn send_counted(
    req: reqwest::RequestBuilder,
    on_attempt: impl Fn(bool),
) -> Result<Completion> {
    // Override the shared client's total timeout for Responses only. Its per-read
    // idle timeout still resets on data. All attempts and waits share one deadline.
    tokio::time::timeout(MODEL_BUDGET, retry(req.timeout(MODEL_BUDGET), on_attempt))
        .await
        .context("transport: model deadline reached (10 minutes including retries)")?
}

// Only transport interruptions can retry a started stream. Protocol errors
// propagate through Result; nothing reaches the agent until completion.
enum StreamEnd {
    Complete(Completion),
    Interrupted(&'static str),
}

async fn retry(req: reqwest::RequestBuilder, on_attempt: impl Fn(bool)) -> Result<Completion> {
    for attempt in 1..=ATTEMPTS {
        let next = req.try_clone().context("invalid request")?;
        on_attempt(attempt > 1);
        let response = next.send().await;
        let (reason, delay) = match response {
            Ok(r) if r.status().is_success() => match stream(r).await? {
                StreamEnd::Complete(items) => return Ok(items),
                StreamEnd::Interrupted(reason) => (reason.to_owned(), None),
            },
            Ok(r) if matches!(r.status().as_u16(), 408 | 429 | 500..=599) => (
                format!("model HTTP {}", r.status().as_u16()),
                retry_after(&r),
            ),
            Ok(r) if r.status().as_u16() == 401 => {
                bail!("ChatGPT session expired; run onetool login")
            }
            Ok(r) => bail!("Responses returned HTTP {}", r.status()),
            Err(e) if e.is_timeout() => ("model request timed out".into(), None),
            Err(e) if e.is_connect() => ("model connection failed".into(), None),
            Err(e) => return Err(e.into()),
        };
        ensure!(
            attempt < ATTEMPTS,
            "transport: {reason} after {attempt} attempts; check the connection and try again"
        );
        let jitter = Uuid::new_v4().as_u64_pair().0 % (500 << (attempt - 1));
        let pause = delay.unwrap_or(Duration::from_millis(jitter));
        ensure!(
            pause <= Duration::from_secs(30),
            "transport: {reason}: provider requested a longer wait; try later"
        );
        crate::progress::detail(format_args!(
            "RETRY    {reason}; retrying model request {}/{ATTEMPTS} in {} ms",
            attempt + 1,
            pause.as_millis()
        ));
        tokio::time::sleep(pause).await;
    }
    bail!("retry limit reached")
}

// No tool runs from deltas. Only a complete, validated terminal event can trigger it.
async fn stream(mut response: Response) -> Result<StreamEnd> {
    let mut line = Vec::new();
    let mut event = String::new();
    let mut remaining = 4 * 1024 * 1024usize;
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => {
                return Ok(StreamEnd::Interrupted(
                    "model stream ended without completion",
                ));
            }
            Err(e) if e.is_timeout() => {
                return Ok(StreamEnd::Interrupted("model stream idle timeout"));
            }
            // reqwest reports interrupted body reads as decode errors too. Only
            // classify errors here, never JSON, UTF-8 or terminal event failures.
            Err(e) if e.is_body() || e.is_decode() => {
                return Ok(StreamEnd::Interrupted("model stream disconnected"));
            }
            Err(e) => return Err(e.into()),
        };
        remaining = remaining
            .checked_sub(chunk.len())
            .context("response too large")?;
        for byte in chunk {
            if byte != b'\n' {
                line.push(byte);
                continue;
            }
            let row = std::str::from_utf8(&line)?.trim_end_matches('\r');
            if let Some(data) = row.strip_prefix("data:") {
                event.push_str(data);
                event.push('\n');
            } else if row.is_empty() && !event.is_empty() {
                let mut frame: Value =
                    serde_json::from_str(&event).context("invalid Responses event")?;
                match frame["type"].as_str() {
                    Some("response.completed") => {
                        let body = &mut frame["response"];
                        ensure!(
                            body["status"] == "completed" && body["error"].is_null(),
                            "inconsistent completion"
                        );
                        if let Some(line) = crate::progress::usage(&body["usage"]) {
                            crate::progress::detail(format_args!("{line}"));
                        }
                        let items = serde_json::from_value(body["output"].take())
                            .context("missing model output; no command executed")?;
                        return Ok(StreamEnd::Complete(Completion {
                            items,
                            usage: body["usage"].take(),
                        }));
                    }
                    Some("response.incomplete") => bail!(
                        "model output truncated; no command executed. Try a smaller task or narrower output"
                    ),
                    Some(
                        "response.failed" | "response.cancelled" | "error" | "response.paused",
                    ) => bail!("model stream failed or stopped"),
                    Some("response.refusal.delta" | "response.refusal.done") => {
                        bail!("model refused this task")
                    }
                    Some(t) if t.starts_with("response.") => (),
                    _ => bail!("unexpected stream event"),
                }
                event.clear();
            }
            line.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{Agent, Step};
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    // Drain the request before closing: Windows resets TCP with unread data.
    async fn request_headers(peer: &mut tokio::net::TcpStream) -> Result<String> {
        let mut bytes = Vec::new();
        while !bytes.ends_with(b"\r\n\r\n") {
            bytes.push(peer.read_u8().await?);
            ensure!(bytes.len() <= 8192, "oversized headers");
        }
        Ok(String::from_utf8(bytes)?)
    }

    #[tokio::test]
    async fn streamed_bash_roundtrip() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/v1/responses", socket.local_addr()?);
        let http = Client::builder().no_proxy().build()?;
        let agent = Agent::new("demo".into(), Some("high".into()), "Multiply 6 by 7".into());
        let mut shell = crate::shell::Shell::default();
        let provider = async {
            let mut requests = Vec::new();
            for fixture in [
                include_str!("../tests/bash.sse"),
                include_str!("../tests/answer.sse"),
            ] {
                let (mut peer, _) = socket.accept().await?;
                let headers = request_headers(&mut peer).await?;
                let len: usize = headers
                    .to_ascii_lowercase()
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .context("missing request length")?
                    .parse()?;
                ensure!(len <= 96 * 1024, "request too large");
                let mut body = vec![0; len];
                peer.read_exact(&mut body).await?;
                requests.push(serde_json::from_slice::<Value>(&body)?);
                peer.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await?;
                peer.write_all(fixture.as_bytes()).await?;
            }
            Ok::<_, anyhow::Error>(requests)
        };
        let result = tokio::time::timeout(Duration::from_secs(130), async {
            let task = crate::run_task(agent, &mut shell, async |request| {
                send(http.post(&url).json(request)).await
            });
            tokio::try_join!(provider, task)
        })
        .await;
        let task = result.context("round trip timed out").and_then(|done| done);
        let (requests, answer) = crate::finish(task, shell.close().await)?;
        let [first, second] = requests.as_slice() else {
            bail!("expected two requests")
        };
        assert_eq!(first["reasoning"]["effort"], "high");
        assert_eq!(first["input"][0], second["input"][0]);
        let history = second["input"].as_array().context("missing history")?;
        assert_eq!(history.len(), 4);
        assert_eq!(history[1]["encrypted_content"], "fixture");
        assert_eq!(history[2]["call_id"], "call_1");
        assert_eq!(history[3]["type"], "function_call_output");
        assert_eq!(history[3]["call_id"], "call_1");
        assert!(
            history[3]["output"]
                .as_str()
                .is_some_and(|s| s.contains("stdout:\n42\n"))
        );
        assert_eq!(answer, "42");
        Ok(())
    }

    #[tokio::test]
    async fn active_stream_outlives_client_total_timeout() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", socket.local_addr()?);
        // Scale the shared client's total/read limits down for this loopback test.
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_millis(900))
            .read_timeout(Duration::from_millis(600))
            .build()?;
        let server = async {
            let (mut peer, _) = socket.accept().await?;
            request_headers(&mut peer).await?;
            peer.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                .await?;
            let mut heartbeat = tokio::time::interval(Duration::from_millis(150));
            for _ in 0..10 {
                heartbeat.tick().await;
                peer.write_all(b": keep-alive\r\n\r\n").await?;
            }
            peer.write_all(include_bytes!("../tests/answer.sse"))
                .await?;
            Ok::<_, anyhow::Error>(())
        };
        let ((), items) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::try_join!(server, send(http.post(url)))
        })
        .await??;
        assert_eq!(items.items[0]["content"][0]["text"], "42");
        Ok(())
    }

    #[tokio::test]
    async fn idle_stream_retries_without_carrying_over_partial_events() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", socket.local_addr()?);
        let http = Client::builder()
            .no_proxy()
            .read_timeout(Duration::from_millis(500))
            .build()?;
        let server = async {
            let (mut first, _) = socket.accept().await?;
            request_headers(&mut first).await?;
            first
                .write_all(
                    b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"type\":\"response.compl",
                )
                .await?;
            // Keep the first connection open until the client initiates its retry.
            let (mut second, _) = socket.accept().await?;
            request_headers(&mut second).await?;
            second
                .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                .await?;
            second
                .write_all(include_bytes!("../tests/answer.sse"))
                .await?;
            Ok::<_, anyhow::Error>(())
        };
        let ((), items) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::try_join!(server, send(http.post(url)))
        })
        .await??;
        assert_eq!(items.items[0]["content"][0]["text"], "42");
        Ok(())
    }

    #[tokio::test]
    async fn rate_limit_then_success() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", socket.local_addr()?);
        let server = async {
            for status in ["429 Too Many Requests", "200 OK"] {
                let (mut client, _) = socket.accept().await?;
                request_headers(&mut client).await?;
                client
                    .write_all(
                        format!("HTTP/1.1 {status}\r\nRetry-After: 0\r\nConnection: close\r\n\r\n")
                            .as_bytes(),
                    )
                    .await?;
                if status.starts_with("200") {
                    client
                        .write_all(include_bytes!("../tests/answer.sse"))
                        .await?;
                }
            }
            Ok::<_, anyhow::Error>(())
        };
        let req = Client::builder().no_proxy().build()?.post(url);
        let ((), items) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::try_join!(server, send(req))
        })
        .await??;
        let mut a = Agent::new("demo".into(), None, "test".into());
        assert!(matches!(a.accept(items.items)?,Step::Answer(s) if s=="42"));
        Ok(())
    }

    #[tokio::test]
    async fn cancelling_stream_releases_transport() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let http = Client::builder().no_proxy().build()?;
        let url = format!("http://{}", socket.local_addr()?);
        tokio::time::timeout(Duration::from_secs(5), async {
            let server = async {
                let (mut peer, _) = socket.accept().await?;
                request_headers(&mut peer).await?;
                peer.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {\"type\":\"response.created\"}\n\n").await?;
                Ok::<_,anyhow::Error>(peer)
            };
            let (mut peer, response) = tokio::join!(server,http.post(url).send());
            let mut reader = Box::pin(stream(response?));
            assert!(std::future::poll_fn(|cx|std::task::Poll::Ready(std::future::Future::poll(reader.as_mut(),cx).is_pending())).await);
            drop(reader);
            let closed = peer.as_mut().map_err(|_|anyhow::anyhow!("mock failed"))?.read(&mut [0]).await;
            assert!(matches!(closed,Ok(0)) || closed.is_err_and(|e|e.kind()==std::io::ErrorKind::ConnectionReset));
            Ok::<_,anyhow::Error>(())
        }).await?
    }

    #[tokio::test]
    async fn incomplete_stream_never_executes_partial_calls() -> Result<()> {
        let socket = TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", socket.local_addr()?);
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(3))
            .build()?;
        for end in [
            "response.failed",
            "response.incomplete",
            "error",
            "response.paused",
            "response.cancelled",
            "response.refusal.delta",
            "response.refusal.done",
        ] {
            let server = async {
                let (mut peer, _) = socket.accept().await?;
                request_headers(&mut peer).await?;
                peer.write_all(format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {{\"type\":\"{end}\"}}\r\n\r\n").as_bytes()).await?;
                Ok::<_, anyhow::Error>(())
            };
            let (served, result) = tokio::time::timeout(Duration::from_secs(5), async {
                tokio::join!(server, send(http.post(&url)))
            })
            .await?;
            served?;
            let error = result.err().context("terminal failure accepted")?;
            assert!(matches!(
                error.to_string().as_str(),
                "model output truncated; no command executed. Try a smaller task or narrower output"
                    | "model stream failed or stopped"
                    | "model refused this task"
            ));
        }
        Ok(())
    }
}
