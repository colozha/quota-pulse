use super::{Error, Result, UsageUpdate};
use crate::model::{AccountInfo, ProviderId, UsageLimit, UsageSnapshot};
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::time::Duration;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
use tokio::{process::Command, sync::Mutex, time::timeout};

pub struct AntigravityProvider {
    account_id: String,
    executable: PathBuf,
    sequence: AtomicU64,
    cached: Mutex<Option<UsageUpdate>>,
}

impl AntigravityProvider {
    pub fn connect(account_id: String, executable: PathBuf) -> Self {
        Self {
            account_id,
            executable,
            sequence: AtomicU64::new(0),
            cached: Mutex::new(None),
        }
    }

    pub async fn auth_status(&self) -> Result<Option<AccountInfo>> {
        let update = self.fetch_usage().await?;
        *self.cached.lock().await = Some(update);
        Ok(Some(AccountInfo {
            email: None,
            plan: None,
        }))
    }

    pub async fn get_usage(&self) -> Result<UsageUpdate> {
        if let Some(update) = self.cached.lock().await.take() {
            return Ok(update);
        }
        self.fetch_usage().await
    }

    async fn fetch_usage(&self) -> Result<UsageUpdate> {
        let output = timeout(
            Duration::from_secs(10),
            Command::new(&self.executable)
                .args(["usage", "--output-format", "json"])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| Error::AntigravityUnavailable)?
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                Error::AntigravityMissingCli
            } else {
                Error::AntigravityUnavailable
            }
        })?;
        if !output.status.success() {
            return Err(Error::AntigravityUnavailable);
        }
        let value: Value =
            serde_json::from_slice(&output.stdout).map_err(|_| Error::AntigravityProtocol)?;
        let snapshot = map_usage(value, &self.account_id)?;
        Ok(UsageUpdate {
            snapshot,
            sequence: self.sequence.fetch_add(1, Ordering::Relaxed) + 1,
        })
    }
}

pub fn map_usage(value: Value, account_id: &str) -> Result<UsageSnapshot> {
    if value.get("status").and_then(Value::as_str) != Some("SUCCESS") {
        return Err(Error::AntigravityUnavailable);
    }
    let groups = value
        .get("command")
        .and_then(|v| v.get("data"))
        .and_then(|v| v.get("groups"))
        .and_then(Value::as_array)
        .ok_or(Error::AntigravityProtocol)?;
    let mut limits = Vec::new();
    for group in groups {
        let group_name = group
            .get("name")
            .and_then(Value::as_str)
            .ok_or(Error::AntigravityProtocol)?;
        let short_group = group_name.strip_suffix(" Models").unwrap_or(group_name);
        let buckets = group
            .get("buckets")
            .and_then(Value::as_array)
            .ok_or(Error::AntigravityProtocol)?;
        for bucket in buckets {
            let name = bucket
                .get("name")
                .and_then(Value::as_str)
                .ok_or(Error::AntigravityProtocol)?;
            let remaining = bucket
                .get("remaining_fraction")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && (0.0..=1.0).contains(v))
                .ok_or(Error::AntigravityProtocol)?;
            let id = bucket
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{group_name}:{name}"));
            let window_minutes = match bucket.get("window").and_then(Value::as_str) {
                Some("five_hour" | "five-hour" | "5h") => Some(300),
                Some("weekly" | "seven_day" | "seven-day") => Some(10080),
                Some("monthly" | "thirty_day" | "thirty-day") => Some(43200),
                _ => None,
            };
            let resets_at = match bucket.get("reset_time").filter(|v| !v.is_null()) {
                None => None,
                Some(value) => Some(
                    DateTime::parse_from_rfc3339(value.as_str().ok_or(Error::AntigravityProtocol)?)
                        .map_err(|_| Error::AntigravityProtocol)?
                        .with_timezone(&Utc),
                ),
            };
            limits.push(UsageLimit {
                id,
                // Known windows get a localized period appended by the UI
                // ("Gemini · Weekly"); unknown ones keep the bucket name.
                label: match window_minutes {
                    Some(_) => short_group.into(),
                    None => format!("{short_group} · {name}"),
                },
                used_percent: (1.0 - remaining) * 100.0,
                window_minutes,
                resets_at,
            });
        }
    }
    if limits.is_empty() {
        return Err(Error::AntigravityNoQuota);
    }
    Ok(UsageSnapshot {
        account_id: account_id.into(),
        provider: ProviderId::Antigravity,
        limits,
        resets_available: None,
        reset_credit_expirations: vec![],
        credits: None,
        updated_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maps_groups_and_quota_buckets() {
        let snapshot = map_usage(
            json!({"status":"SUCCESS","command":{"data":{"groups":[
                {"name":"Gemini Models","buckets":[
                    {"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.75,"reset_time":"2026-12-13T08:41:42Z"}
                ]},
                {"name":"Claude Models","buckets":[
                    {"id":"claude-five-hour","name":"5 hour limit","window":"five_hour","remaining_fraction":0.25}
                ]}
            ]}}}),
            "antigravity-default",
        )
        .unwrap();
        assert_eq!(snapshot.provider, ProviderId::Antigravity);
        assert_eq!(snapshot.limits.len(), 2);
        assert_eq!(snapshot.limits[0].window_minutes, Some(10080));
        assert_eq!(snapshot.limits[0].remaining(), 75.0);
        assert_eq!(
            snapshot.limits[0].resets_at.unwrap().timestamp(),
            1_797_151_302
        );
        assert_eq!(snapshot.limits[1].window_minutes, Some(300));
        assert_eq!(snapshot.limits[1].remaining(), 25.0);
    }

    #[test]
    fn rejects_invalid_or_empty_quota_data() {
        assert_eq!(
            map_usage(json!({"status":"ERROR"}), "agy").unwrap_err(),
            Error::AntigravityUnavailable
        );
        assert_eq!(
            map_usage(
                json!({"status":"SUCCESS","command":{"data":{"groups":[]}}}),
                "agy"
            )
            .unwrap_err(),
            Error::AntigravityNoQuota
        );
        assert_eq!(
            map_usage(
                json!({"status":"SUCCESS","command":{"data":{"groups":[{"name":"Gemini","buckets":[{"name":"Weekly","remaining_fraction":1.2}]}]}}}),
                "agy"
            ).unwrap_err(),
            Error::AntigravityProtocol
        );
    }
}
