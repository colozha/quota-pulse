use super::{Error, Result, UsageUpdate};
use crate::model::{AccountInfo, ProviderId, UsageLimit, UsageSnapshot};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Refresh a little before expiry so a request never races the deadline.
const REFRESH_MARGIN_MS: i64 = 60_000;
/// Avoid re-running the CLI every tick when the session is truly gone.
const REFRESH_COOLDOWN: Duration = Duration::from_secs(300);

pub struct ClaudeProvider {
    credentials: PathBuf,
    /// Claude CLI used to renew an expired session; it rewrites its own credentials.
    executable: Option<PathBuf>,
    last_refresh: tokio::sync::Mutex<Option<Instant>>,
    client: reqwest::Client,
    account_id: String,
    retry_at: Mutex<Option<Instant>>,
    sequence: AtomicU64,
}

#[derive(Deserialize)]
struct Credentials {
    #[serde(rename = "claudeAiOauth")]
    oauth: OAuth,
}
#[derive(Deserialize)]
struct OAuth {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "expiresAt")]
    expires_at: Option<i64>,
    #[serde(rename = "subscriptionType")]
    subscription_type: Option<String>,
}

impl ClaudeProvider {
    pub fn connect(account_id: String) -> Result<Self> {
        let root = std::env::var_os("CLAUDE_CONFIG_DIR")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".claude")))
            .ok_or(Error::ClaudeAuth)?;
        Ok(Self {
            credentials: root.join(".credentials.json"),
            executable: crate::config::find_claude(),
            last_refresh: tokio::sync::Mutex::new(None),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| Error::ClaudeUnavailable)?,
            account_id,
            retry_at: Mutex::new(None),
            sequence: AtomicU64::new(0),
        })
    }

    fn read_credentials(&self) -> Result<OAuth> {
        let bytes = std::fs::read(&self.credentials).map_err(|_| Error::ClaudeAuth)?;
        let credentials: Credentials =
            serde_json::from_slice(&bytes).map_err(|_| Error::ClaudeAuth)?;
        let oauth = credentials.oauth;
        if oauth.access_token.trim().is_empty() {
            return Err(Error::ClaudeAuth);
        }
        Ok(oauth)
    }

    fn expires_within(oauth: &OAuth, margin_ms: i64) -> bool {
        oauth
            .expires_at
            .is_some_and(|t| t <= Utc::now().timestamp_millis() + margin_ms)
    }

    /// Reads the CLI session; when it has (nearly) expired, lets the Claude CLI renew it
    /// with `claude doctor`, which refreshes OAuth without running inference.
    async fn credentials(&self) -> Result<OAuth> {
        let oauth = self.read_credentials()?;
        if !Self::expires_within(&oauth, REFRESH_MARGIN_MS) {
            return Ok(oauth);
        }
        if let Some(executable) = &self.executable {
            let mut last = self.last_refresh.lock().await;
            if last.is_none_or(|at| at.elapsed() >= REFRESH_COOLDOWN) {
                *last = Some(Instant::now());
                run_refresh(executable).await;
            }
        }
        let oauth = self.read_credentials()?;
        if Self::expires_within(&oauth, 0) {
            return Err(Error::ClaudeAuth);
        }
        Ok(oauth)
    }

    pub async fn auth_status(&self) -> Result<Option<AccountInfo>> {
        let oauth = self.credentials().await?;
        Ok(Some(AccountInfo {
            email: None,
            plan: oauth.subscription_type,
        }))
    }

    pub async fn get_usage(&self) -> Result<UsageUpdate> {
        self.fetch_usage("https://api.anthropic.com/api/oauth/usage")
            .await
    }

    async fn fetch_usage(&self, endpoint: &str) -> Result<UsageUpdate> {
        if self
            .retry_at
            .lock()
            .unwrap()
            .is_some_and(|at| Instant::now() < at)
        {
            return Err(Error::ClaudeRateLimited);
        }
        let oauth = self.credentials().await?;
        let mut response = self
            .client
            .get(endpoint)
            .query(&[("cedar_ember", "1")])
            .bearer_auth(&oauth.access_token)
            .header("anthropic-beta", "oauth-2025-04-20")
            // shortcut: reset inventory requires a CLI identity, update if upstream changes it.
            .header("User-Agent", "claude-cli/2.1.322 (external, cli)")
            .send()
            .await
            .map_err(|_| Error::ClaudeUnavailable)?;
        if matches!(response.status().as_u16(), 400 | 403) {
            response = self
                .client
                .get(endpoint)
                .bearer_auth(&oauth.access_token)
                .header("anthropic-beta", "oauth-2025-04-20")
                .send()
                .await
                .map_err(|_| Error::ClaudeUnavailable)?;
        }
        match response.status().as_u16() {
            401 | 403 => return Err(Error::ClaudeAuth),
            429 => {
                let delay = response
                    .headers()
                    .get("retry-after")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| {
                        v.parse::<u64>().ok().or_else(|| {
                            chrono::DateTime::parse_from_rfc2822(v).ok().map(|t| {
                                (t.with_timezone(&Utc) - Utc::now()).num_seconds().max(1) as u64
                            })
                        })
                    })
                    .unwrap_or(300)
                    .clamp(1, 86400);
                *self.retry_at.lock().unwrap() = Some(Instant::now() + Duration::from_secs(delay));
                return Err(Error::ClaudeRateLimited);
            }
            200 => (),
            _ => return Err(Error::ClaudeUnavailable),
        }
        let value = response.json().await.map_err(|_| Error::ClaudeProtocol)?;
        Ok(UsageUpdate {
            snapshot: map_usage(value, &self.account_id)?,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed) + 1,
        })
    }
}

async fn run_refresh(executable: &std::path::Path) {
    let mut command = tokio::process::Command::new(executable);
    command
        .arg("doctor")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    // doctor reads settings from the working directory; keep it out of arbitrary ones.
    if let Some(home) = std::env::var_os("HOME") {
        command.current_dir(home);
    }
    let result = tokio::time::timeout(Duration::from_secs(30), command.status()).await;
    if !matches!(result, Ok(Ok(status)) if status.success()) {
        tracing::warn!("Pembaruan sesi Claude melalui CLI gagal");
    }
}

#[derive(Deserialize)]
struct ResetGrant {
    resets_left: u64,
    resets_total: Option<u64>,
    paused: bool,
    starts_at: Option<DateTime<Utc>>,
    ends_at: Option<DateTime<Utc>>,
}

fn reset_credits(
    value: &serde_json::Value,
    now: DateTime<Utc>,
) -> Option<(u64, Vec<DateTime<Utc>>)> {
    let block = value.get("cedar_ember")?;
    if !block.get("eligible")?.as_bool()? {
        return None;
    }
    let grants = block.get("grants")?.as_array()?;
    let mut count = 0_u64;
    let mut expirations = Vec::new();
    let mut valid = grants.is_empty();
    for value in grants {
        let Ok(grant) = serde_json::from_value::<ResetGrant>(value.clone()) else {
            continue;
        };
        if grant
            .resets_total
            .is_some_and(|total| grant.resets_left > total)
        {
            continue;
        }
        valid = true;
        if grant.paused
            || grant.resets_left == 0
            || grant.starts_at.is_some_and(|at| at > now)
            || grant.ends_at.is_some_and(|at| at <= now)
        {
            continue;
        }
        count = count.checked_add(grant.resets_left)?;
        if let Some(at) = grant.ends_at {
            expirations.push(at);
        }
    }
    valid.then_some((count, expirations))
}

pub fn map_usage(value: serde_json::Value, account_id: &str) -> Result<UsageSnapshot> {
    let mut limits = Vec::new();
    for (id, label, minutes) in [
        ("five_hour", "5 jam", 300),
        ("seven_day", "Mingguan", 10080),
    ] {
        let Some(window) = value.get(id).filter(|v| !v.is_null()) else {
            continue;
        };
        let used_percent = window
            .get("utilization")
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
            .ok_or(Error::ClaudeProtocol)?;
        let resets_at = match window.get("resets_at").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => Some(
                chrono::DateTime::parse_from_rfc3339(v.as_str().ok_or(Error::ClaudeProtocol)?)
                    .map_err(|_| Error::ClaudeProtocol)?
                    .with_timezone(&Utc),
            ),
        };
        limits.push(UsageLimit {
            id: id.into(),
            label: label.into(),
            used_percent,
            window_minutes: Some(minutes),
            resets_at,
        });
    }
    if limits.is_empty() {
        return Err(Error::ClaudeNoQuota);
    }
    let now = Utc::now();
    let resets = reset_credits(&value, now);
    Ok(UsageSnapshot {
        account_id: account_id.into(),
        provider: ProviderId::Anthropic,
        limits,
        resets_available: resets.as_ref().map(|(count, _)| *count),
        reset_credit_expirations: resets
            .map(|(_, expirations)| expirations)
            .unwrap_or_default(),
        credits: None,
        updated_at: now,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{Read, Write};

    fn provider() -> (ClaudeProvider, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let credentials = dir.path().join(".credentials.json");
        std::fs::write(
            &credentials,
            json!({"claudeAiOauth":{"accessToken":"synthetic","expiresAt":4102444800000_i64}})
                .to_string(),
        )
        .unwrap();
        (
            ClaudeProvider {
                credentials,
                executable: None,
                last_refresh: tokio::sync::Mutex::new(None),
                client: reqwest::Client::builder()
                    .timeout(Duration::from_millis(100))
                    .build()
                    .unwrap(),
                account_id: "test".into(),
                retry_at: Mutex::new(None),
                sequence: AtomicU64::new(0),
            },
            dir,
        )
    }

    fn server(status: &str, body: &str) -> (String, std::thread::JoinHandle<()>) {
        if status.starts_with("403") {
            return server_sequence(&[(status, body), (status, body)]);
        }
        server_sequence(&[(status, body)])
    }

    fn server_sequence(responses: &[(&str, &str)]) -> (String, std::thread::JoinHandle<()>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let responses: Vec<_> = responses.iter().map(|(status, body)| format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nRetry-After: 300\r\nConnection: close\r\n\r\n{body}", body.len()
        )).collect();
        let task = std::thread::spawn(move || {
            for (index, response) in responses.iter().enumerate() {
                let (mut stream, _) = listener.accept().unwrap();
                let mut bytes = [0; 4096];
                let size = stream.read(&mut bytes).unwrap();
                let request = String::from_utf8_lossy(&bytes[..size]).to_ascii_lowercase();
                assert!(request.contains("authorization: bearer synthetic\r\n"));
                assert!(request.contains("anthropic-beta: oauth-2025-04-20\r\n"));
                if index == 0 {
                    assert!(request.starts_with("get /?cedar_ember=1 http/1.1\r\n"));
                    assert!(request.contains("user-agent: claude-cli/2.1.322 (external, cli)\r\n"));
                } else {
                    assert!(request.starts_with("get / http/1.1\r\n"));
                    assert!(!request.contains("user-agent: claude-cli/"));
                }
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        (url, task)
    }

    #[test]
    fn maps_available_reset_grants_without_hiding_usage() {
        let now = Utc::now();
        let future = now + chrono::Duration::days(2);
        let later = now + chrono::Duration::days(5);
        let grant = json!({"resets_left":1,"resets_total":1,"paused":false,
            "starts_at":null,"ends_at":future,"usable_now":false});
        let mut other = grant.clone();
        other["ends_at"] = json!(later);
        let value = json!({"five_hour":{"utilization":25},
            "cedar_ember":{"eligible":true,"grants":[other,grant]}});
        let usage = map_usage(value.clone(), "test").unwrap();
        assert_eq!(usage.resets_available, Some(2));
        assert_eq!(usage.reset_credit_expirations.iter().min(), Some(&future));
        assert_eq!(usage.limits[0].remaining(), 75.0);

        for (field, replacement, expected) in [
            ("paused", json!(true), Some(0)),
            ("resets_left", json!(0), Some(0)),
            ("starts_at", json!(later), Some(0)),
            ("ends_at", json!(now), Some(0)),
            ("resets_left", json!(-1), None),
            ("resets_left", json!(2), None),
            ("paused", json!("bad"), None),
            ("ends_at", json!("bad"), None),
        ] {
            let mut changed = grant.clone();
            changed[field] = replacement;
            let mut input = value.clone();
            input["cedar_ember"]["grants"] = json!([changed]);
            let usage = map_usage(input, "test").unwrap();
            assert_eq!(usage.resets_available, expected, "{field}");
            assert!(usage.reset_credit_expirations.is_empty());
        }
        for block in [
            serde_json::Value::Null,
            json!({}),
            json!({"eligible":false,"grants":[]}),
            json!({"eligible":true,"grants":"bad"}),
        ] {
            let mut input = value.clone();
            input["cedar_ember"] = block;
            assert!(map_usage(input, "test").unwrap().resets_available.is_none());
        }
        let mut input = value.clone();
        input["cedar_ember"]["grants"] = json!([]);
        assert_eq!(
            map_usage(input.clone(), "test").unwrap().resets_available,
            Some(0)
        );
        input["cedar_ember"]["grants"] = json!([{}, grant]);
        assert_eq!(map_usage(input, "test").unwrap().resets_available, Some(1));
        let unbounded = json!({"resets_left":3,"paused":false});
        assert_eq!(
            reset_credits(
                &json!({"cedar_ember":{"eligible":true,"grants":[unbounded]}}),
                now
            ),
            Some((3, vec![]))
        );
    }

    #[tokio::test]
    async fn retries_optional_inventory_rejection_once() {
        let (provider, _dir) = provider();
        for status in ["400 Bad Request", "403 Forbidden"] {
            let (url, task) = server_sequence(&[
                (status, "{}"),
                ("200 OK", r#"{"five_hour":{"utilization":25}}"#),
            ]);
            assert_eq!(
                provider.fetch_usage(&url).await.unwrap().snapshot.limits[0].remaining(),
                75.0
            );
            task.join().unwrap();
        }
        let (url, task) =
            server_sequence(&[("400 Bad Request", "{}"), ("429 Too Many Requests", "{}")]);
        assert!(matches!(
            provider.fetch_usage(&url).await,
            Err(Error::ClaudeRateLimited)
        ));
        task.join().unwrap();
        assert!(matches!(
            provider.fetch_usage(&url).await,
            Err(Error::ClaudeRateLimited)
        ));
    }

    #[test]
    fn maps_windows_and_rejects_invalid_values() {
        let usage = map_usage(json!({"five_hour":{"utilization":25,"resets_at":"2026-10-30T01:00:00Z"},"seven_day":{"utilization":80}}), "test").unwrap();
        assert_eq!(usage.limits[0].remaining(), 75.0);
        assert_eq!(usage.limits[1].window_minutes, Some(10080));
        assert!(usage.credits.is_none());
        for value in [
            json!({}),
            json!({"five_hour":null}),
            json!({"five_hour":{"utilization":101}}),
            json!({"five_hour":{"utilization":"bad"}}),
            json!({"five_hour":{"utilization":2,"resets_at":"bad"}}),
        ] {
            assert!(map_usage(value, "test").is_err());
        }
        assert_eq!(
            map_usage(
                json!({"five_hour":null,"seven_day":{"utilization":50}}),
                "test"
            )
            .unwrap()
            .limits
            .len(),
            1
        );
    }

    #[tokio::test]
    async fn rereads_credentials_and_never_writes_them() {
        let (provider, _dir) = provider();
        let bytes = std::fs::read(&provider.credentials).unwrap();
        assert!(provider.auth_status().await.unwrap().is_some());
        assert_eq!(std::fs::read(&provider.credentials).unwrap(), bytes);
        std::fs::write(&provider.credentials, "{}").unwrap();
        assert!(matches!(
            provider.auth_status().await,
            Err(Error::ClaudeAuth)
        ));
        std::fs::write(
            &provider.credentials,
            json!({"claudeAiOauth":{"accessToken":"new","expiresAt":1}}).to_string(),
        )
        .unwrap();
        assert!(matches!(
            provider.auth_status().await,
            Err(Error::ClaudeAuth)
        ));
        std::fs::write(&provider.credentials, bytes).unwrap();
        assert!(provider.auth_status().await.is_ok());
        std::fs::remove_file(&provider.credentials).unwrap();
        assert!(matches!(
            provider.auth_status().await,
            Err(Error::ClaudeAuth)
        ));
    }

    #[tokio::test]
    async fn renews_expired_session_through_cli_once_per_cooldown() {
        use std::os::unix::fs::PermissionsExt;
        let (mut provider, dir) = provider();
        let expired = json!({"claudeAiOauth":{"accessToken":"old","expiresAt":1}}).to_string();
        std::fs::write(&provider.credentials, &expired).unwrap();
        let renewed = dir.path().join("renewed.json");
        std::fs::write(
            &renewed,
            json!({"claudeAiOauth":{"accessToken":"new","expiresAt":4102444800000_i64}})
                .to_string(),
        )
        .unwrap();
        let calls = dir.path().join("calls");
        let script = dir.path().join("claude");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\n[ \"$1\" = doctor ] || exit 2\necho x >> '{}'\ncp '{}' '{}'\n",
                calls.display(),
                renewed.display(),
                provider.credentials.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        provider.executable = Some(script);

        assert!(provider.auth_status().await.unwrap().is_some());
        assert_eq!(provider.read_credentials().unwrap().access_token, "new");
        // Still logged out after renewal: within cooldown the CLI is not run again.
        std::fs::write(&provider.credentials, &expired).unwrap();
        assert!(matches!(
            provider.auth_status().await,
            Err(Error::ClaudeAuth)
        ));
        assert_eq!(std::fs::read_to_string(&calls).unwrap().lines().count(), 1);
    }

    #[tokio::test]
    async fn request_timeout_is_sanitized() {
        let (provider, _dir) = provider();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = std::thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            std::thread::sleep(Duration::from_millis(250));
        });
        assert!(matches!(
            provider.fetch_usage(&url).await,
            Err(Error::ClaudeUnavailable)
        ));
        task.join().unwrap();
    }

    #[tokio::test]
    async fn handles_http_errors_and_cooldown() {
        let (provider, _dir) = provider();
        for status in ["401 Unauthorized", "403 Forbidden"] {
            let (url, task) = server(status, "{}");
            assert!(matches!(
                provider.fetch_usage(&url).await,
                Err(Error::ClaudeAuth)
            ));
            task.join().unwrap();
        }
        let (url, task) = server("200 OK", r#"{"five_hour":{"utilization":25}}"#);
        assert_eq!(
            provider.fetch_usage(&url).await.unwrap().snapshot.limits[0].remaining(),
            75.0
        );
        task.join().unwrap();
        let (url, task) = server("429 Too Many Requests", "{}");
        assert!(matches!(
            provider.fetch_usage(&url).await,
            Err(Error::ClaudeRateLimited)
        ));
        task.join().unwrap();
        // The listener is closed: this must return the cooldown error without another request.
        assert!(matches!(
            provider.fetch_usage(&url).await,
            Err(Error::ClaudeRateLimited)
        ));
    }
}
