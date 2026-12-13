use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs::{self, File},
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    time::timeout,
};
use uuid::Uuid;

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const NEW: &str = "dynamic_agent_client";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";

#[derive(Serialize, Deserialize)]
struct State {
    host: String,
    client: Option<String>,
    subject: Option<String>,
    grant: Option<Grant>,
}

#[derive(Serialize, Deserialize)]
struct Grant {
    access: String,
    refresh: String,
    expires: u64,
    scope: String,
}

#[derive(Deserialize)]
struct Exchange {
    access_token: String,
    refresh_token: Option<String>,
    token_type: String,
    scope: Option<String>,
    expires_in: u64,
    id_token: Option<String>,
}

impl Exchange {
    fn grant(self, old: Option<&Grant>) -> Result<Grant> {
        let scope = self
            .scope
            .or_else(|| old.map(|g| g.scope.clone()))
            .context("missing granted scopes")?;
        ensure!(
            scope
                .split_whitespace()
                .any(|s| s == "chatgpt.tokens.use.direct"),
            "ChatGPT plan usage not authorized"
        );
        ensure!(
            self.token_type.eq_ignore_ascii_case("bearer")
                && !self.access_token.is_empty()
                && self.expires_in > 0,
            "invalid OAuth response"
        );
        let refresh = self
            .refresh_token
            .or_else(|| old.map(|g| g.refresh.clone()))
            .filter(|s| !s.is_empty())
            .context("missing refresh grant")?;
        Ok(Grant {
            access: self.access_token,
            refresh,
            expires: now()?
                .checked_add(self.expires_in)
                .context("invalid expiry")?,
            scope,
        })
    }
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

pub struct Login {
    _lock: File,
    dir: PathBuf,
    state: State,
}

#[cfg(test)]
pub fn account_dir() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("ONETOOL_TEST_ACCOUNT").context("missing isolated test directory")?,
    ))
}

#[cfg(not(test))]
pub fn account_dir() -> Result<PathBuf> {
    Ok(std::env::home_dir()
        .context("missing home directory")?
        .join(".onetool"))
}

// Diagnostics must not create storage, refresh a grant, or print account data.
pub fn readiness(dir: &std::path::Path) -> Result<&'static str> {
    use std::io::Read;
    let lock = dir.join("lock");
    let _guard = if lock.try_exists()? {
        let file = File::open(lock).context("check account lock permissions")?;
        file.try_lock_shared()
            .context("close the other OneTool process and retry")?;
        Some(file)
    } else {
        None
    };
    let record = dir.join("session.json");
    ensure!(record.try_exists()?, "not signed in; run onetool login");
    let meta = fs::symlink_metadata(&record)?;
    ensure!(
        meta.is_file() && meta.len() <= 1024 * 1024,
        "check the local account file and run onetool login"
    );
    let state: State =
        serde_json::from_reader(File::open(record)?.take(1024 * 1024)).map_err(|_| {
            anyhow::anyhow!(
                "invalid account record; back up session.json, move it aside and run onetool login"
            )
        })?;
    let grant = state.grant.context("not signed in; run onetool login")?;
    ensure!(
        state.client.is_some_and(|s| !s.trim().is_empty())
            && !grant.access.trim().is_empty()
            && !grant.refresh.trim().is_empty()
            && grant
                .scope
                .split_whitespace()
                .any(|s| s == "chatgpt.tokens.use.direct"),
        "incomplete account; run onetool login"
    );
    Ok(if grant.expires <= now()?.saturating_add(60) {
        "refresh required on next use; verify with onetool models or run onetool login"
    } else {
        "signed in locally (not checked online)"
    })
}

impl Login {
    pub fn open() -> Result<Self> {
        Self::at(account_dir()?)
    }

    fn at(dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
        }
        let lock = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(dir.join("lock"))?;
        lock.try_lock()
            .context("another OneTool session is active")?;
        let file = dir.join("session.json");
        let state = if file.try_exists()? {
            serde_json::from_reader(File::open(file)?)
                .map_err(|_| anyhow::anyhow!("invalid OneTool account record"))?
        } else {
            State {
                host: Uuid::new_v4().urn().to_string(),
                client: None,
                subject: None,
                grant: None,
            }
        };
        Ok(Self {
            _lock: lock,
            dir,
            state,
        })
    }

    fn save(&self) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(&mut file, &self.state)?;
        file.as_file().sync_all()?;
        file.persist(self.dir.join("session.json"))?;
        Ok(())
    }

    pub async fn sign_in(&mut self, http: &Client) -> Result<()> {
        self.save()?;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let redirect = format!("http://{}/auth/callback", listener.local_addr()?);
        let state = Uuid::new_v4().to_string();
        let nonce = Uuid::new_v4().to_string();
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let saved = self.state.client.as_deref();
        let mut url = Url::parse(&format!("{ISSUER}/api/accounts/authorize"))?;
        url.query_pairs_mut().extend_pairs([
            ("client_id", saved.unwrap_or(NEW)),
            ("ext_agent_host_id", self.state.host.as_str()),
            ("response_type", "code"),
            ("resource", RESOURCE),
            ("scope", SCOPES),
            ("redirect_uri", &redirect),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ]);
        if saved.is_none() {
            url.query_pairs_mut()
                .append_pair("agent_name_hint", "OneTool");
        }
        eprintln!("Continue with ChatGPT in your browser to authorize ChatGPT plan usage.");
        webbrowser::open(url.as_str())
            .map_err(|_| anyhow::anyhow!("cannot open default browser"))?;
        let (client, code) = timeout(Duration::from_secs(300), callback(listener, &state, saved))
            .await
            .context("login timed out")??;
        let reply = exchange(
            http,
            &[
                ("grant_type", "authorization_code"),
                ("client_id", &client),
                ("code", &code),
                ("code_verifier", &verifier),
                ("redirect_uri", &redirect),
                ("resource", RESOURCE),
            ],
        )
        .await?;
        let jwt = reply.id_token.as_deref().context("missing ID token")?;
        let keys: JwkSet = http
            .get(format!("{ISSUER}/.well-known/jwks.json"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        let sub = identity(jwt, &keys, &client, &nonce)
            .map_err(|_| anyhow::anyhow!("ChatGPT identity validation failed"))?;
        ensure!(
            self.state.subject.as_ref().is_none_or(|s| s == &sub),
            "unexpected ChatGPT account"
        );
        self.state.grant = Some(reply.grant(None)?);
        self.state.client = Some(client);
        self.state.subject = Some(sub);
        self.save()?;
        eprintln!("Signed in with ChatGPT.");
        Ok(())
    }

    pub fn session_root(&self) -> PathBuf {
        self.dir.join("sessions")
    }

    pub async fn access(&mut self, http: &Client) -> Result<&str> {
        let grant = self
            .state
            .grant
            .as_ref()
            .context("run onetool login first")?;
        if grant.expires <= now()?.saturating_add(60) {
            let client = self
                .state
                .client
                .as_deref()
                .context("missing registration")?;
            let reply = exchange(
                http,
                &[
                    ("grant_type", "refresh_token"),
                    ("client_id", client),
                    ("refresh_token", &grant.refresh),
                    ("resource", RESOURCE),
                ],
            )
            .await?;
            self.state.grant = Some(reply.grant(Some(grant))?);
            self.save()?;
        }
        Ok(&self.state.grant.as_ref().context("missing grant")?.access)
    }

    pub async fn logout(&mut self, http: &Client) -> Result<()> {
        if let Some(g) = &self.state.grant {
            let client = self
                .state
                .client
                .as_deref()
                .context("missing registration")?;
            let response = http
                .post(format!("{ISSUER}/api/accounts/oauth/revoke"))
                .form(&[
                    ("token", g.refresh.as_str()),
                    ("token_type_hint", "refresh_token"),
                    ("client_id", client),
                ])
                .send()
                .await?;
            ensure!(
                response.status().as_u16() == 200,
                "revocation failed; session retained, retry logout"
            );
            self.state.grant = None;
            self.save()?;
        }
        eprintln!("Signed out.");
        Ok(())
    }
}

async fn exchange(http: &Client, fields: &[(&str, &str)]) -> Result<Exchange> {
    let r = http
        .post(format!("{ISSUER}/api/accounts/oauth/token"))
        .form(fields)
        .send()
        .await?;
    ensure!(
        r.status().is_success(),
        "OAuth exchange failed ({}); run onetool login",
        r.status()
    );
    r.json()
        .await
        .map_err(|_| anyhow::anyhow!("invalid OAuth exchange"))
}

fn identity(jwt: &str, keys: &JwkSet, client: &str, nonce: &str) -> Result<String> {
    #[derive(Deserialize)]
    struct Claims {
        sub: String,
        nonce: String,
    }
    let kid = decode_header(jwt)?.kid.context("missing key id")?;
    let key = DecodingKey::from_jwk(keys.find(&kid).context("unknown signing key")?)?;
    let mut checks = Validation::new(Algorithm::RS256);
    checks.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    checks.set_issuer(&[ISSUER]);
    checks.set_audience(&[client]);
    checks.validate_nbf = true;
    checks.leeway = 0;
    let claims = decode::<Claims>(jwt, &key, &checks)?.claims;
    ensure!(
        claims.nonce == nonce && !claims.sub.is_empty(),
        "invalid login claims"
    );
    Ok(claims.sub)
}

async fn callback(
    listener: TcpListener,
    state: &str,
    saved: Option<&str>,
) -> Result<(String, String)> {
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut line = String::new();
        if !matches!(
            timeout(
                Duration::from_secs(4),
                BufReader::new((&mut socket).take(8192)).read_line(&mut line)
            )
            .await,
            Ok(Ok(_))
        ) {
            continue;
        }
        let Some(target) = line
            .strip_prefix("GET ")
            .and_then(|s| s.split_once(" HTTP/").map(|v| v.0))
        else {
            continue;
        };
        if !target.starts_with("/auth/callback?") {
            continue;
        }
        let parsed = parse_callback(target, state, saved);
        let _=socket.write_all(b"HTTP/1.1 200 OK\r\nCache-Control: no-store\r\nContent-Type: text/plain\r\nConnection: close\r\n\r\nReturn to OneTool for the sign-in result.").await;
        return parsed;
    }
}

fn parse_callback(target: &str, state: &str, saved: Option<&str>) -> Result<(String, String)> {
    ensure!(
        target.starts_with("/auth/callback?"),
        "invalid callback path"
    );
    let url = Url::parse(&format!("http://127.0.0.1{target}"))?;
    let mut args = HashMap::new();
    for (key, value) in url.query_pairs() {
        ensure!(args.insert(key, value).is_none(), "duplicate parameter");
    }
    ensure!(
        args.get("state").is_some_and(|s| s == state),
        "invalid OAuth state"
    );
    ensure!(!args.contains_key("error"), "ChatGPT authorization denied");
    let client = args
        .get("client_id")
        .map(|s| s.as_ref())
        .or(saved)
        .context("missing client id")?;
    ensure!(
        !client.is_empty() && client != NEW && saved.is_none_or(|s| s == client),
        "invalid client id"
    );
    Ok((
        client.to_owned(),
        args.get("code")
            .filter(|c| !c.is_empty())
            .context("missing authorization code")?
            .to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_binding() -> Result<()> {
        let path = "/auth/callback?state=a&client_id=b&code=c";
        assert_eq!(parse_callback(path, "a", None)?, ("b".into(), "c".into()));
        assert!(parse_callback(path, "wrong", None).is_err());
        assert!(parse_callback(path, "a", Some("different")).is_err());
        assert!(parse_callback("/auth/callback?code=c", "a", Some("b")).is_err());
        assert!(parse_callback(&format!("{path}&error=denied"), "a", None).is_err());
        assert!(parse_callback(&format!("{path}&state=a"), "a", None).is_err());
        assert_eq!(
            parse_callback("/auth/callback?state=a&code=c", "a", Some("b"))?.0,
            "b"
        );
        Ok(())
    }

    #[tokio::test]
    async fn rotation_and_exclusive_storage() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut login = Login::at(dir.path().into())?;
        let host = login.state.host.clone();
        assert!(Login::at(dir.path().into()).is_err());
        let http = Client::new();
        assert!(login.access(&http).await.is_err());
        let reply = |scope: Option<String>| Exchange {
            access_token: Uuid::new_v4().to_string(),
            refresh_token: Some(Uuid::new_v4().to_string()),
            token_type: "Bearer".into(),
            scope,
            expires_in: 3600,
            id_token: None,
        };
        assert!(reply(Some("openid".into())).grant(None).is_err());
        let first = reply(Some(SCOPES.into())).grant(None)?;
        let renewed = reply(None).grant(Some(&first))?;
        assert_ne!(renewed.refresh, first.refresh);
        let expected = renewed.access.clone();
        login.state.grant = Some(renewed);
        login.save()?;
        drop(login);
        let mut restored = Login::at(dir.path().into())?;
        assert_eq!(host, restored.state.host);
        assert!(restored.access(&http).await? == expected);
        Ok(())
    }
}
