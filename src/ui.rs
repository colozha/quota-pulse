//! Display-only state shared by the tray and the optional GTK panel.
use crate::{
    app::Action,
    config::Config,
    i18n::{self, Language, Theme},
    model::{AccountState, AuthState, ProviderId, QuotaStatus, quota_status},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub action: Action,
    pub label: String,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimitView {
    pub label: String,
    pub remaining: f64,
    pub resets_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub window_minutes: Option<i64>,
    pub tone: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiSnapshot {
    #[serde(default)]
    pub language: Language,
    #[serde(default)]
    pub selected_provider: ProviderId,
    #[serde(default)]
    pub theme: Theme,
    pub provider: String,
    pub email: Option<String>,
    pub plan: Option<String>,
    pub status: String,
    #[serde(default)]
    pub connected: bool,
    #[serde(default)]
    pub authenticated: bool,
    pub stale: bool,
    pub has_error: bool,
    pub limits: Vec<LimitView>,
    pub quota_message: Option<String>,
    pub resets_available: Option<u64>,
    #[serde(default)]
    pub reset_credit_expirations: Vec<DateTime<Utc>>,
    pub credits: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
    pub controls: Vec<Control>,
}

fn display_text(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(200).collect()
}

impl UiSnapshot {
    pub fn new(state: &AccountState, config: &Config) -> Self {
        let language = config.language;
        let claude = config.selected_provider == ProviderId::Anthropic;
        let antigravity = config.selected_provider == ProviderId::Antigravity;
        let stale = state
            .usage
            .as_ref()
            .is_some_and(|u| (Utc::now() - u.updated_at).num_seconds() >= 900);
        let status = if let Some(error) = &state.error {
            display_text(&i18n::message(language, error))
        } else if state.connecting {
            i18n::tr(
                language,
                if claude {
                    "Menyambungkan ke Claude…"
                } else if antigravity {
                    "Menyambungkan ke Antigravity…"
                } else {
                    "Menyambungkan ke Codex…"
                },
            )
            .into()
        } else {
            i18n::tr(
                language,
                match state.auth {
                    AuthState::SignedOut if antigravity => "Masuk melalui Antigravity CLI, lalu segarkan",
                    AuthState::SignedOut if claude => "Sesi Claude tidak tersedia atau berakhir; jalankan claude auth login lalu segarkan",
                    AuthState::SignedOut => "Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan",
                    AuthState::SigningIn => "Selesaikan login di browser",
                    AuthState::NeedsLogin if antigravity => "Masuk melalui Antigravity CLI, lalu segarkan",
                    AuthState::NeedsLogin if !claude => "Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan",
                    AuthState::NeedsLogin => "Sesi berakhir; masuk kembali",
                    AuthState::SignedIn if stale => "Data kuota sudah kedaluwarsa",
                    AuthState::SignedIn if state.refreshing => "Memperbarui kuota…",
                    AuthState::SignedIn => "Terhubung",
                },
            )
            .into()
        };
        let mut controls = Vec::new();
        let mut control = |action, label: &str, enabled| {
            controls.push(Control {
                action,
                label: i18n::tr(language, label).into(),
                enabled,
            })
        };
        control(
            Action::Refresh,
            "Segarkan",
            !state.refreshing
                && !state.connecting
                && !state.auth_busy
                && config.active_account().is_some(),
        );
        control(Action::Quit, "Tutup Quota Pulse", true);
        let limits: Vec<_> = state
            .usage
            .as_ref()
            .map(|usage| {
                usage
                    .limits
                    .iter()
                    .map(|limit| {
                        let remaining = limit.remaining();
                        let tone = match quota_status(
                            remaining,
                            config.warning_threshold,
                            config.critical_threshold,
                        ) {
                            QuotaStatus::Normal => "normal",
                            QuotaStatus::Warning => "warning",
                            QuotaStatus::Critical | QuotaStatus::Exhausted => "critical",
                        };
                        LimitView {
                            label: if usage.provider == ProviderId::Antigravity {
                                match limit.window_minutes {
                                    Some(_) => format!(
                                        "{} · {}",
                                        display_text(&limit.label),
                                        i18n::period(language, &limit.id, limit.window_minutes)
                                    ),
                                    None => display_text(&limit.label),
                                }
                            } else {
                                i18n::period(language, &limit.id, limit.window_minutes)
                            },
                            remaining,
                            resets_at: limit.resets_at,
                            window_minutes: limit.window_minutes,
                            tone: tone.into(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let quota_message = limits.is_empty().then(|| {
            i18n::tr(
                language,
                match state.auth {
                    AuthState::SignedOut | AuthState::NeedsLogin if antigravity => {
                        "Masuk melalui Antigravity CLI, lalu segarkan"
                    }
                    AuthState::SignedOut | AuthState::NeedsLogin if claude => {
                        "Sesi Claude tidak tersedia atau berakhir; jalankan claude auth login lalu segarkan"
                    }
                    AuthState::SignedOut | AuthState::NeedsLogin => {
                        "Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan"
                    }
                    AuthState::SigningIn => {
                        "Selesaikan login di browser. Kuota akan muncul setelah akun terhubung."
                    }
                    AuthState::SignedIn if state.refreshing => "Mengambil data kuota…",
                    AuthState::SignedIn => "Batas kuota belum tersedia.",
                },
            )
            .into()
        });
        let credits = state
            .usage
            .as_ref()
            .and_then(|u| u.credits.as_ref())
            .map(|credits| {
                if credits.unlimited {
                    i18n::tr(language, "Tanpa batas").into()
                } else if let Some(value) = &credits.balance {
                    display_text(value)
                } else if !credits.has_credits {
                    "0".into()
                } else {
                    i18n::tr(language, "Saldo belum tersedia").into()
                }
            });
        Self {
            selected_provider: config.selected_provider,
            language,
            theme: config.theme,
            provider: config
                .active_account()
                .map(|a| display_text(&a.display_name))
                .unwrap_or_else(|| "OpenAI · Codex".into()),
            email: state
                .info
                .as_ref()
                .and_then(|i| i.email.as_ref())
                .map(|v| display_text(v)),
            plan: state
                .info
                .as_ref()
                .and_then(|i| i.plan.as_ref())
                .map(|v| display_text(v)),
            status,
            connected: state.connected
                && state.auth == AuthState::SignedIn
                && !state.connecting
                && state.error.is_none(),
            authenticated: state.auth == AuthState::SignedIn,
            stale,
            has_error: state.error.is_some(),
            limits,
            quota_message,
            resets_available: state.usage.as_ref().and_then(|u| u.resets_available),
            reset_credit_expirations: state
                .usage
                .as_ref()
                .map(|u| u.reset_credit_expirations.clone())
                .unwrap_or_default(),
            credits,
            updated_at: state.usage.as_ref().map(|u| u.updated_at),
            controls,
        }
    }

    pub fn json(&self) -> String {
        // All fields are display values; LoginChallenge and credentials never enter this DTO.
        serde_json::to_string(self).expect("display snapshot is serializable")
    }
}

pub type AppearanceRequest = (
    Language,
    Theme,
    tokio::sync::oneshot::Sender<Result<(), String>>,
);

pub type TrayRequest = (
    crate::config::ProviderTrayConfig,
    tokio::sync::oneshot::Sender<Result<(), String>>,
);

pub type ProviderRequest = (ProviderId, tokio::sync::oneshot::Sender<Result<(), String>>);

pub struct DesktopInterface {
    pub provider_views: Vec<UiSnapshot>,
    pub tray_settings: Vec<crate::config::ProviderTrayConfig>,
    pub tray_requests: Option<mpsc::Sender<TrayRequest>>,
    pub targeted: Option<mpsc::Sender<(ProviderId, Action)>>,
    pub selected_provider: ProviderId,
    pub providers: Option<mpsc::Sender<ProviderRequest>>,
    pub appearance: Option<mpsc::Sender<AppearanceRequest>>,
    pub view: UiSnapshot,
    pub autostart: crate::autostart::Autostart,
    actions: mpsc::Sender<Action>,
    pub codex_path: String,
}

impl DesktopInterface {
    pub fn new(state: &AccountState, config: &Config, actions: mpsc::Sender<Action>) -> Self {
        Self {
            provider_views: vec![],
            tray_settings: [ProviderId::OpenAi, ProviderId::Anthropic]
                .into_iter()
                .chain([ProviderId::Antigravity])
                .map(|p| config.tray_for(p))
                .collect(),
            tray_requests: None,
            targeted: None,
            selected_provider: config.selected_provider,
            providers: None,
            view: UiSnapshot::new(state, config),
            autostart: Default::default(),
            actions,
            codex_path: config.codex_path.to_string_lossy().into_owned(),
            appearance: None,
        }
    }
}

#[zbus::interface(name = "org.quotapulse.App")]
impl DesktopInterface {
    #[zbus(property)]
    fn tray_settings(&self) -> String {
        serde_json::to_string(&self.tray_settings).expect("tray settings serialize")
    }

    async fn set_provider_tray(
        &self,
        provider: &str,
        enabled: bool,
        palette: &str,
    ) -> zbus::fdo::Result<()> {
        let provider = serde_json::from_value(serde_json::Value::String(provider.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Unknown provider".into()))?;
        let palette = serde_json::from_value(serde_json::Value::String(palette.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Unknown tray palette".into()))?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.tray_requests
            .as_ref()
            .ok_or_else(|| zbus::fdo::Error::Failed("Settings unavailable".into()))?
            .try_send((
                crate::config::ProviderTrayConfig {
                    provider,
                    enabled,
                    palette,
                },
                tx,
            ))
            .map_err(|_| zbus::fdo::Error::Failed("Application busy".into()))?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("Application closed".into()))?
            .map_err(zbus::fdo::Error::Failed)
    }

    #[zbus(property)]
    fn provider_snapshots(&self) -> String {
        serde_json::to_string(&self.provider_views).expect("provider views serialize")
    }

    fn refresh_providers(&self) -> zbus::fdo::Result<()> {
        self.actions
            .try_send(Action::RefreshAll)
            .map_err(|_| zbus::fdo::Error::Failed("Application busy".into()))
    }

    fn perform_provider(&self, provider: &str, action: &str) -> zbus::fdo::Result<()> {
        let provider: ProviderId =
            serde_json::from_value(serde_json::Value::String(provider.into())).map_err(|_| {
                zbus::fdo::Error::InvalidArgs("Expected openai or anthropic".into())
            })?;
        let action: Action = serde_json::from_value(serde_json::Value::String(action.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Unknown action".into()))?;
        if !matches!(
            action,
            Action::Login
                | Action::Logout
                | Action::CancelLogin
                | Action::ReopenLogin
                | Action::Refresh
        ) || !self.provider_views.iter().any(|v| {
            v.selected_provider == provider
                && v.controls.iter().any(|c| c.action == action && c.enabled)
        }) {
            return Err(zbus::fdo::Error::Failed("Action unavailable".into()));
        }
        self.targeted
            .as_ref()
            .ok_or_else(|| zbus::fdo::Error::Failed("Settings unavailable".into()))?
            .try_send((provider, action))
            .map_err(|_| zbus::fdo::Error::Failed("Application busy".into()))
    }

    #[zbus(property)]
    fn selected_provider(&self) -> String {
        match self.selected_provider {
            ProviderId::OpenAi => "openai",
            ProviderId::Anthropic => "anthropic",
            ProviderId::Antigravity => "antigravity",
        }
        .into()
    }

    async fn set_selected_provider(&self, provider: &str) -> zbus::fdo::Result<()> {
        let provider = serde_json::from_value(serde_json::Value::String(provider.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Unknown provider".into()))?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.providers
            .as_ref()
            .ok_or_else(|| zbus::fdo::Error::Failed("Settings unavailable".into()))?
            .try_send((provider, tx))
            .map_err(|_| zbus::fdo::Error::Failed("Application busy".into()))?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("Application closed".into()))?
            .map_err(zbus::fdo::Error::Failed)
    }

    async fn set_appearance(&self, language: &str, theme: &str) -> zbus::fdo::Result<()> {
        let language = serde_json::from_value(serde_json::Value::String(language.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Expected en or id".into()))?;
        let theme = serde_json::from_value(serde_json::Value::String(theme.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Expected light or dark".into()))?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.appearance
            .as_ref()
            .ok_or_else(|| zbus::fdo::Error::Failed("Settings unavailable".into()))?
            .try_send((language, theme, tx))
            .map_err(|_| zbus::fdo::Error::Failed("Application busy".into()))?;
        rx.await
            .map_err(|_| zbus::fdo::Error::Failed("Application closed".into()))?
            .map_err(zbus::fdo::Error::Failed)
    }

    #[zbus(property)]
    fn codex_path(&self) -> String {
        self.codex_path.clone()
    }

    #[zbus(property)]
    fn autostart(&self) -> String {
        serde_json::to_string(&self.autostart).expect("autostart state serializes")
    }

    fn refresh_autostart(&self) -> zbus::fdo::Result<()> {
        self.actions
            .try_send(Action::CheckAutostart)
            .map_err(|_| zbus::fdo::Error::Failed("Aplikasi sedang sibuk".into()))
    }

    fn set_autostart(&self, enabled: bool) -> zbus::fdo::Result<()> {
        if self.autostart.busy || self.autostart.enabled.is_none() {
            return Err(zbus::fdo::Error::Failed(
                "Pengaturan autostart belum tersedia".into(),
            ));
        }
        self.actions
            .try_send(if enabled {
                Action::EnableAutostart
            } else {
                Action::DisableAutostart
            })
            .map_err(|_| zbus::fdo::Error::Failed("Aplikasi sedang sibuk".into()))
    }

    #[zbus(property)]
    fn snapshot(&self) -> String {
        self.view.json()
    }

    fn perform(&self, action: &str) -> zbus::fdo::Result<()> {
        let action: Action = serde_json::from_value(serde_json::Value::String(action.into()))
            .map_err(|_| zbus::fdo::Error::InvalidArgs("Tindakan tidak dikenal".into()))?;
        if !self
            .view
            .controls
            .iter()
            .any(|c| c.action == action && c.enabled)
        {
            return Err(zbus::fdo::Error::Failed("Tindakan belum tersedia".into()));
        }
        self.actions
            .try_send(action)
            .map_err(|_| zbus::fdo::Error::Failed("Aplikasi sedang sibuk".into()))
    }
}

#[cfg(test)]
mod provider_controls_tests {
    use super::*;

    #[tokio::test]
    async fn targeted_actions_and_refresh_all_use_separate_routes() {
        let (tx, mut actions) = mpsc::channel(8);
        let (target_tx, mut targeted) = mpsc::channel(8);
        let config = Config::default();
        let state = AccountState {
            connected: true,
            ..Default::default()
        };
        let mut desktop = DesktopInterface::new(&state, &config, tx);
        desktop.provider_views = vec![UiSnapshot::new(&state, &config)];
        desktop.targeted = Some(target_tx);
        assert!(desktop.perform_provider("openai", "login").is_err());
        assert!(desktop.perform_provider("openai", "logout").is_err());
        desktop.perform_provider("openai", "refresh").unwrap();
        assert_eq!(
            targeted.recv().await,
            Some((ProviderId::OpenAi, Action::Refresh))
        );
        assert!(desktop.perform_provider("anthropic", "login").is_err());
        assert!(desktop.perform_provider("openai", "quit").is_err());
        assert!(desktop.perform_provider("unknown", "refresh").is_err());
        desktop.refresh_providers().unwrap();
        assert_eq!(actions.recv().await, Some(Action::RefreshAll));
        let views: Vec<UiSnapshot> = serde_json::from_str(&desktop.provider_snapshots()).unwrap();
        assert!(!views[0].authenticated);
    }
}
