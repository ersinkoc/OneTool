use anyhow::{Context, Result, bail, ensure};
use reqwest::{Client, Response};
use serde_json::Value;
use std::time::{Duration, Instant, SystemTime};
use uuid::Uuid;

pub fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-._:".contains(&c))
}

pub async fn models(http: &Client, bearer: &str) -> Result<Vec<String>> {
    let body: Value = http
        .get("https://api.openai.com/v1/models")
        .bearer_auth(bearer)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(body["models"]
        .as_array()
        .context("missing ChatGPT model catalog")?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .filter_map(|m| m["slug"].as_str())
        .filter(|s| valid_slug(s))
        .map(str::to_owned)
        .collect())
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

pub async fn respond(http: &Client, bearer: &str, request: &Value) -> Result<Vec<Value>> {
    let start = Instant::now();
    let result = tokio::time::timeout(
        Duration::from_secs(180),
        send(
            http.post("https://api.openai.com/v1/responses")
                .bearer_auth(bearer)
                .json(request),
        ),
    )
    .await
    .context("model deadline reached");
    let done = result.and_then(|v| v);
    eprintln!(
        "model={} ms={} stop={}",
        request["model"],
        start.elapsed().as_millis(),
        if done.is_ok() { "completed" } else { "failed" }
    );
    done
}

async fn send(req: reqwest::RequestBuilder) -> Result<Vec<Value>> {
    for attempt in 0..3 {
        let response = req.try_clone().context("invalid request")?.send().await;
        let delay = match response {
            Ok(r) if r.status().is_success() => return stream(r).await,
            Ok(r) if matches!(r.status().as_u16(), 408 | 429 | 500..=599) && attempt < 2 => {
                retry_after(&r)
            }
            Ok(r) if r.status().as_u16() == 401 => {
                bail!("ChatGPT session expired; run onetool login")
            }
            Ok(r) => bail!("Responses returned HTTP {}", r.status()),
            Err(e) if attempt < 2 && (e.is_timeout() || e.is_connect()) => None,
            Err(e) => return Err(e.into()),
        };
        let jitter = Uuid::new_v4().as_u64_pair().0 % (500 << attempt);
        let pause = delay.unwrap_or(Duration::from_millis(jitter));
        ensure!(
            pause <= Duration::from_secs(30),
            "provider requested a longer wait; try later"
        );
        tokio::time::sleep(pause).await;
    }
    bail!("retry limit reached")
}

// No tool runs from deltas. Only a complete, validated terminal event can trigger it.
async fn stream(mut response: Response) -> Result<Vec<Value>> {
    let mut line = Vec::new();
    let mut event = String::new();
    let mut remaining = 4 * 1024 * 1024usize;
    while let Some(chunk) = response.chunk().await? {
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
                        let u = &body["usage"];
                        eprintln!(
                            "input={} cached={} output={}",
                            u["input_tokens"].as_u64().unwrap_or_default(),
                            u["input_tokens_details"]["cached_tokens"]
                                .as_u64()
                                .unwrap_or_default(),
                            u["output_tokens"].as_u64().unwrap_or_default()
                        );
                        return serde_json::from_value(body["output"].take())
                            .context("missing output");
                    }
                    Some("response.incomplete") => bail!("model output truncated"),
                    Some(
                        "response.failed" | "response.cancelled" | "error" | "response.paused",
                    ) => bail!("model stream failed or stopped"),
                    Some(t) if t.starts_with("response.") => (),
                    _ => bail!("unexpected stream event"),
                }
                event.clear();
            }
            line.clear();
        }
    }
    bail!("stream ended without completion")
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
        assert!(matches!(a.accept(items)?,Step::Answer(s) if s=="42"));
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
            "response.output_item.done",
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
            assert!(result.is_err());
        }
        Ok(())
    }
}
