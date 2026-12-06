use super::{
    Error, Result, UsageProvider, UsageUpdate,
    rpc::{ProviderNotice, Rpc},
};
use crate::model::{
    AccountInfo, CreditBalance, LoginChallenge, ProviderId, UsageLimit, UsageSnapshot,
};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::sync::mpsc;

struct Cache {
    value: Value,
    sequence: u64,
}

pub struct CodexProvider {
    rpc: Rpc,
    account_id: String,
    cache: Mutex<Option<Cache>>,
    session: AtomicU64,
}

impl CodexProvider {
    pub async fn connect(
        executable: &Path,
        home: &Path,
        account_id: String,
        connection: u64,
        notices: mpsc::Sender<ProviderNotice>,
    ) -> Result<Self> {
        Self::connect_with_timeout(
            executable,
            home,
            account_id,
            connection,
            notices,
            Duration::from_secs(10),
        )
        .await
    }

    pub async fn connect_with_timeout(
        executable: &Path,
        home: &Path,
        account_id: String,
        connection: u64,
        notices: mpsc::Sender<ProviderNotice>,
        timeout: Duration,
    ) -> Result<Self> {
        let rpc = Rpc::start(executable, home, connection, notices, timeout).await?;
        rpc.request("initialize", json!({"clientInfo": {"name": "quota-pulse", "title": "Quota Pulse", "version": env!("CARGO_PKG_VERSION")}})).await?;
        rpc.notify("initialized").await?;
        Ok(Self {
            rpc,
            account_id,
            cache: Mutex::new(None),
            session: AtomicU64::new(0),
        })
    }

    pub fn clear_cache(&self) {
        self.session.fetch_add(1, Ordering::SeqCst);
        *self.cache.lock().expect("cache mutex") = None;
    }

    pub fn apply_update(&self, update: &Value, sequence: u64) -> Result<Option<UsageUpdate>> {
        let Some(bucket) = update.get("rateLimits") else {
            return Err(Error::Protocol);
        };
        // This connection only monitors Codex; other metered model buckets are not its quota.
        if bucket["limitId"].as_str().is_some_and(|id| id != "codex") {
            return Ok(None);
        }
        let mut cache = self.cache.lock().expect("cache mutex");
        let Some(current) = cache.as_mut() else {
            return Ok(None);
        };
        if sequence <= current.sequence {
            return Ok(None);
        }
        let mut candidate = current.value.clone();
        if candidate["rateLimitsByLimitId"].is_object() {
            let Some(target) = candidate["rateLimitsByLimitId"].get_mut("codex") else {
                return Ok(None);
            };
            merge_non_null(target, bucket);
        } else {
            merge_non_null(&mut candidate["rateLimits"], bucket);
        }
        let snapshot = map_usage(candidate.clone(), &self.account_id)?;
        *current = Cache {
            value: candidate,
            sequence,
        };
        Ok(Some(UsageUpdate { snapshot, sequence }))
    }
}

impl UsageProvider for CodexProvider {
    async fn auth_status(&self) -> Result<Option<AccountInfo>> {
        let reply = self
            .rpc
            .request("account/read", json!({"refreshToken": false}))
            .await?;
        let response: AccountResponse =
            serde_json::from_value(reply.value).map_err(|_| Error::Protocol)?;
        match response.account {
            None => Ok(None),
            Some(account) if account.kind == "chatgpt" => Ok(Some(AccountInfo {
                email: account.email,
                plan: account.plan_type,
            })),
            Some(_) => Err(Error::UnsupportedAuth),
        }
    }

    async fn begin_login(&self) -> Result<LoginChallenge> {
        Err(Error::AuthRequired)
    }

    async fn cancel_login(&self, _id: &str) -> Result<()> {
        Err(Error::AuthRequired)
    }

    async fn logout(&self) -> Result<()> {
        Err(Error::AuthRequired)
    }

    async fn get_usage(&self) -> Result<UsageUpdate> {
        let session = self.session.load(Ordering::SeqCst);
        let reply = self
            .rpc
            .request("account/rateLimits/read", json!({}))
            .await?;
        let mut cache = self.cache.lock().expect("cache mutex");
        if self.session.load(Ordering::SeqCst) != session {
            return Err(Error::AuthRequired);
        }
        if let Some(current) = cache.as_ref().filter(|c| c.sequence > reply.sequence) {
            return Ok(UsageUpdate {
                snapshot: map_usage(current.value.clone(), &self.account_id)?,
                sequence: current.sequence,
            });
        }
        let snapshot = map_usage(reply.value.clone(), &self.account_id)?;
        *cache = Some(Cache {
            value: reply.value,
            sequence: reply.sequence,
        });
        Ok(UsageUpdate {
            snapshot,
            sequence: reply.sequence,
        })
    }

    async fn stop(&self) {
        self.rpc.stop().await;
    }
}

#[derive(Deserialize)]
struct AccountResponse {
    account: Option<RawAccount>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAccount {
    #[serde(rename = "type")]
    kind: String,
    email: Option<String>,
    plan_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RateResponse {
    rate_limits: Option<Bucket>,
    rate_limits_by_limit_id: Option<HashMap<String, Bucket>>,
    rate_limit_reset_credits: Option<ResetCredits>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    limit_id: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
    credits: Option<Credits>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: f64,
    window_duration_mins: Option<i64>,
    resets_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credits {
    balance: Option<String>,
    unlimited: bool,
    has_credits: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetCredits {
    available_count: u64,
    credits: Option<Vec<ResetCredit>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetCredit {
    status: Option<String>,
    expires_at: Option<i64>,
}

pub fn map_usage(value: Value, account_id: &str) -> Result<UsageSnapshot> {
    let response: RateResponse = serde_json::from_value(value).map_err(|_| Error::Protocol)?;
    let bucket = match response.rate_limits_by_limit_id {
        Some(mut buckets) => buckets.remove("codex").ok_or(Error::NoQuota)?,
        None => response.rate_limits.ok_or(Error::NoQuota)?,
    };
    if bucket.limit_id.as_deref().is_some_and(|id| id != "codex") {
        return Err(Error::NoQuota);
    }
    let mut limits = Vec::new();
    for (id, window) in [("primary", bucket.primary), ("secondary", bucket.secondary)] {
        if let Some(window) = window {
            if !window.used_percent.is_finite()
                || window.window_duration_mins.is_some_and(|n| n <= 0)
            {
                return Err(Error::Protocol);
            }
            let label =
                crate::i18n::period(crate::i18n::Language::Id, id, window.window_duration_mins);
            let resets_at = window
                .resets_at
                .map(|timestamp| DateTime::from_timestamp(timestamp, 0).ok_or(Error::Protocol))
                .transpose()?;
            limits.push(UsageLimit {
                id: id.into(),
                label,
                used_percent: window.used_percent,
                window_minutes: window.window_duration_mins,
                resets_at,
            });
        }
    }
    let reset_credit_expirations = response
        .rate_limit_reset_credits
        .as_ref()
        .and_then(|summary| summary.credits.as_ref())
        .into_iter()
        .flatten()
        .filter(|credit| credit.status.as_deref() == Some("available"))
        .filter_map(|credit| {
            credit
                .expires_at
                .and_then(|at| DateTime::from_timestamp(at, 0))
        })
        .collect();
    Ok(UsageSnapshot {
        account_id: account_id.into(),
        provider: ProviderId::OpenAi,
        limits,
        resets_available: response
            .rate_limit_reset_credits
            .map(|credits| credits.available_count),
        reset_credit_expirations,
        credits: bucket.credits.map(|credits| CreditBalance {
            balance: credits.balance,
            unlimited: credits.unlimited,
            has_credits: credits.has_credits,
        }),
        updated_at: Utc::now(),
    })
}

pub fn merge_non_null(target: &mut Value, patch: &Value) {
    if let (Some(target), Some(patch)) = (target.as_object_mut(), patch.as_object()) {
        for (key, value) in patch {
            if !value.is_null() {
                let entry = target.entry(key.clone()).or_insert(Value::Null);
                if entry.is_object() && value.is_object() {
                    merge_non_null(entry, value)
                } else {
                    *entry = value.clone()
                }
            }
        }
    }
}

pub fn valid_login_url(value: &str) -> bool {
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(
            url.host_str(),
            Some("auth.openai.com" | "chatgpt.com" | "auth.chatgpt.com")
        )
}
