use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    #[default]
    OpenAi,
    Anthropic,
    Antigravity,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountInfo {
    pub email: Option<String>,
    pub plan: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthState {
    #[default]
    SignedOut,
    SigningIn,
    SignedIn,
    NeedsLogin,
}

// Deliberately no Debug: auth URLs contain OAuth state and must never enter logs.
#[derive(Clone)]
pub struct LoginChallenge {
    pub id: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct UsageLimit {
    pub id: String,
    pub label: String,
    pub used_percent: f64,
    pub window_minutes: Option<i64>,
    pub resets_at: Option<DateTime<Utc>>,
}

impl UsageLimit {
    pub fn remaining(&self) -> f64 {
        (100.0 - self.used_percent).clamp(0.0, 100.0)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct CreditBalance {
    pub balance: Option<String>,
    pub unlimited: bool,
    pub has_credits: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct UsageSnapshot {
    pub account_id: String,
    pub provider: ProviderId,
    pub limits: Vec<UsageLimit>,
    pub resets_available: Option<u64>,
    pub reset_credit_expirations: Vec<DateTime<Utc>>,
    pub credits: Option<CreditBalance>,
    pub updated_at: DateTime<Utc>,
}

impl UsageSnapshot {
    pub fn bottleneck(&self) -> Option<f64> {
        self.limits
            .iter()
            .map(UsageLimit::remaining)
            .reduce(f64::min)
    }
}

#[derive(Clone, Default)]
pub struct AccountState {
    pub auth: AuthState,
    pub info: Option<AccountInfo>,
    pub login: Option<LoginChallenge>,
    pub usage: Option<UsageSnapshot>,
    pub connecting: bool,
    pub connected: bool,
    pub refreshing: bool,
    pub auth_busy: bool,
    pub error: Option<String>,
}

impl AccountState {
    pub fn clear_session(&mut self, auth: AuthState) {
        self.auth = auth;
        self.info = None;
        self.login = None;
        self.usage = None;
        self.refreshing = false;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotaStatus {
    Normal,
    Warning,
    Critical,
    Exhausted,
}

pub fn quota_status(remaining: f64, warning: f64, critical: f64) -> QuotaStatus {
    if remaining <= 0.0 {
        QuotaStatus::Exhausted
    } else if remaining < critical {
        QuotaStatus::Critical
    } else if remaining <= warning {
        QuotaStatus::Warning
    } else {
        QuotaStatus::Normal
    }
}

pub fn countdown(reset: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    crate::i18n::countdown(crate::i18n::Language::Id, reset, now)
}

pub fn reset_time(
    reset: Option<DateTime<Utc>>,
    window_minutes: Option<i64>,
    now: DateTime<Utc>,
) -> String {
    crate::i18n::reset_time(crate::i18n::Language::Id, reset, window_minutes, now)
}

pub fn reset_expiration(expirations: &[DateTime<Utc>], now: DateTime<Utc>) -> String {
    crate::i18n::reset_expiration(crate::i18n::Language::Id, expirations, now)
}
