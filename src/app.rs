use crate::{
    autostart::{self, Autostart},
    config::Config,
    model::{AccountInfo, AccountState, AuthState, LoginChallenge, ProviderId},
    provider::{
        Error, Provider, UsageUpdate,
        codex::CodexProvider,
        rpc::{Notice, ProviderNotice},
    },
    tray::TrayManager,
    ui::{DesktopInterface, UiSnapshot},
};
use chrono::Utc;
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::mpsc, task::JoinSet, time::Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    OpenPanel,
    CheckAutostart,
    EnableAutostart,
    DisableAutostart,
    Login,
    CancelLogin,
    Logout,
    ReopenLogin,
    Refresh,
    RefreshAll,
    MenuOpened,
    Quit,
}

enum Completion {
    Autostart(Autostart),
    Connected(u64, crate::provider::Result<Arc<Provider>>),
    Auth(u64, crate::provider::Result<Option<AccountInfo>>),
    Login(u64, crate::provider::Result<LoginChallenge>),
    Cancel(u64, crate::provider::Result<()>),
    Logout(u64, crate::provider::Result<()>),
    Usage(u64, crate::provider::Result<UsageUpdate>),
    Browser(u64, crate::provider::Result<()>),
}

#[derive(Default)]
struct SessionGuard {
    epoch: u64,
    usage_sequence: u64,
    refreshing: bool,
}

impl SessionGuard {
    fn invalidate(&mut self) {
        self.epoch += 1;
        self.usage_sequence = 0;
        self.refreshing = false;
    }
    fn begin_refresh(&mut self) -> Option<u64> {
        if self.refreshing {
            None
        } else {
            self.refreshing = true;
            Some(self.epoch)
        }
    }
    fn accepts(&self, epoch: u64) -> bool {
        self.epoch == epoch
    }
    fn accept_usage(&mut self, epoch: u64, sequence: u64) -> bool {
        if !self.accepts(epoch) || sequence < self.usage_sequence {
            return false;
        }
        self.usage_sequence = sequence;
        true
    }
}

struct Runtime {
    autostart: Autostart,
    config: Config,
    home: PathBuf,
    state: AccountState,
    provider: Option<Arc<Provider>>,
    guard: SessionGuard,
    connection: u64,
    failures: usize,
    connected_at: Option<Instant>,
    retry_at: Option<Instant>,
    login_deadline: Option<Instant>,
    early_login: Option<(Option<String>, bool)>,
    auth_dirty: bool,
    tasks: JoinSet<()>,
    completions: mpsc::Sender<Completion>,
    notices: mpsc::Sender<ProviderNotice>,
}

impl Runtime {
    fn new(
        config: Config,
        home: PathBuf,
        provider_id: ProviderId,
    ) -> (
        Self,
        mpsc::Receiver<Completion>,
        mpsc::Receiver<ProviderNotice>,
    ) {
        let (completions, rx) = mpsc::channel(64);
        let (notices, notice_rx) = mpsc::channel(128);
        let mut config = config;
        config.selected_provider = provider_id;
        (
            Self {
                autostart: Autostart::default(),
                config,
                home,
                state: AccountState::default(),
                provider: None,
                guard: SessionGuard::default(),
                connection: 0,
                failures: 0,
                connected_at: None,
                retry_at: None,
                login_deadline: None,
                early_login: None,
                auth_dirty: false,
                tasks: JoinSet::new(),
                completions,
                notices,
            },
            rx,
            notice_rx,
        )
    }

    async fn handle_action(&mut self, action: Action) {
        if self.config.selected_provider == ProviderId::OpenAi && action == Action::Refresh {
            if self.state.connecting || self.state.auth_busy {
                return;
            }
            self.stop().await;
            self.state = AccountState::default();
            self.failures = 0;
            self.connect();
        } else {
            self.action(action);
        }
    }

    fn tick(&mut self) {
        if self.provider.is_some() {
            if self.state.auth == AuthState::SignedIn {
                self.refresh();
            } else if self.state.auth != AuthState::SigningIn {
                self.authenticate();
            }
        }
    }

    fn expire_login(&mut self) {
        if self.state.auth_busy {
            self.login_deadline = Some(Instant::now() + Duration::from_secs(1));
        } else {
            self.action(Action::CancelLogin);
            self.state.error = Some("Login melewati batas waktu; silakan masuk kembali".into());
        }
    }

    async fn stop(&mut self) {
        self.guard.invalidate();
        self.connection += 1;
        self.login_deadline = None;
        self.early_login = None;
        self.auth_dirty = false;
        self.retry_at = None;
        self.connected_at = None;
        if let Some(provider) = self.provider.take() {
            if let Some(login) = self.state.login.take() {
                let _ = provider.cancel_login(&login.id).await;
            }
            provider.stop().await;
        }
    }

    fn update_autostart(&mut self, enabled: Option<bool>) {
        if self.autostart.busy {
            return;
        }
        if enabled.is_some() && self.autostart.enabled.is_none() {
            return;
        }
        self.autostart.busy = true;
        self.autostart.message = None;
        let tx = self.completions.clone();
        self.tasks.spawn(async move {
            let state = match enabled {
                Some(enabled) => autostart::set(enabled).await,
                None => autostart::read().await,
            };
            let _ = tx.send(Completion::Autostart(state)).await;
        });
    }
    fn connect(&mut self) {
        if self.state.connecting || self.provider.is_some() {
            return;
        }
        let Some((provider_id, id)) = self
            .config
            .active_account()
            .map(|account| (account.provider, account.id.clone()))
        else {
            return;
        };
        if provider_id == ProviderId::OpenAi {
            if let Some(path) = crate::config::find_codex(&self.config.codex_path) {
                self.config.codex_path = path;
            }
        }
        self.connection += 1;
        self.retry_at = None;
        self.state.connecting = true;
        let (connection, executable, home, id, notices, tx) = (
            self.connection,
            self.config.codex_path.clone(),
            self.home.clone(),
            id,
            self.notices.clone(),
            self.completions.clone(),
        );
        self.tasks.spawn(async move {
            // Exhaustive registration: adding a provider ID requires wiring its adapter.
            let result = match provider_id {
                ProviderId::OpenAi => {
                    CodexProvider::connect(&executable, &home, id, connection, notices)
                        .await
                        .map(|p| Provider::Codex(Box::new(p)))
                }
                ProviderId::Anthropic => {
                    crate::provider::claude::ClaudeProvider::connect(id).map(Provider::Claude)
                }
                ProviderId::Antigravity => crate::config::find_agy()
                    .map(|executable| {
                        Provider::Antigravity(
                            crate::provider::antigravity::AntigravityProvider::connect(
                                id, executable,
                            ),
                        )
                    })
                    .ok_or(Error::AntigravityMissingCli),
            }
            .map(Arc::new);
            let _ = tx.send(Completion::Connected(connection, result)).await;
        });
    }

    fn authenticate(&mut self) {
        if self.state.auth_busy {
            return;
        }
        let Some(provider) = self.provider.clone() else {
            return;
        };
        self.state.auth_busy = true;
        self.auth_dirty = false;
        let (epoch, tx) = (self.guard.epoch, self.completions.clone());
        self.tasks.spawn(async move {
            let _ = tx
                .send(Completion::Auth(epoch, provider.auth_status().await))
                .await;
        });
    }

    fn refresh(&mut self) {
        if self.state.auth != AuthState::SignedIn || self.state.auth_busy {
            return;
        }
        let Some(provider) = self.provider.clone() else {
            return;
        };
        let Some(epoch) = self.guard.begin_refresh() else {
            return;
        };
        self.state.refreshing = true;
        let tx = self.completions.clone();
        self.tasks.spawn(async move {
            let _ = tx
                .send(Completion::Usage(epoch, provider.get_usage().await))
                .await;
        });
    }

    fn fail(&mut self, error: Error) {
        tracing::warn!(error = %error, "Operasi provider gagal");
        self.state.error = Some(error.to_string());
        if matches!(
            error,
            Error::AuthRequired | Error::UnsupportedAuth | Error::ClaudeAuth
        ) {
            self.guard.invalidate();
            self.state.clear_session(AuthState::NeedsLogin);
            self.state.auth_busy = false;
            if let Some(provider) = &self.provider {
                provider.clear_cache();
            }
        } else if error.terminal() || self.provider.is_none() {
            if self
                .connected_at
                .is_some_and(|at| at.elapsed() >= Duration::from_secs(60))
            {
                self.failures = 0
            }
            let delay = restart_delay(self.failures);
            self.failures += 1;
            self.retry_at = Some(Instant::now() + delay);
            self.connected_at = None;
            self.guard.invalidate();
            self.state.connecting = false;
            self.state.connected = false;
            self.state.refreshing = false;
            self.state.auth_busy = false;
            self.state.login = None;
            self.login_deadline = None;
            if self.state.auth == AuthState::SigningIn {
                self.state.auth = AuthState::SignedOut
            }
            if let Some(provider) = self.provider.take() {
                self.tasks.spawn(async move {
                    provider.stop().await;
                });
            }
        }
    }

    fn open_browser(&mut self) {
        let Some(login) = &self.state.login else {
            return;
        };
        let (url, epoch, tx) = (
            login.url.clone(),
            self.guard.epoch,
            self.completions.clone(),
        );
        self.tasks.spawn(async move {
            // Pass as an argument, never shell-evaluate an auth URL or capture browser output.
            let result = match tokio::process::Command::new("xdg-open")
                .arg(url)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(mut child) => {
                    match tokio::time::timeout(Duration::from_secs(10), child.wait()).await {
                        Ok(Ok(status)) if status.success() => Ok(()),
                        _ => Err(Error::Browser),
                    }
                }
                Err(_) => Err(Error::Browser),
            };
            let _ = tx.send(Completion::Browser(epoch, result)).await;
        });
    }

    fn action(&mut self, action: Action) {
        if self.config.selected_provider == ProviderId::OpenAi
            && matches!(
                action,
                Action::Login | Action::Logout | Action::CancelLogin | Action::ReopenLogin
            )
        {
            return;
        }

        match action {
            Action::OpenPanel => {
                self.update_autostart(None);
                self.action(Action::MenuOpened);
                self.tasks.spawn(async {
                    let result = async {
                        let path = std::env::current_exe()?.with_file_name("quota-pulse-panel");
                        tokio::process::Command::new(path)
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::null())
                            .stderr(std::process::Stdio::null())
                            .spawn()?
                            .wait()
                            .await
                    }.await;
                    if !matches!(result, Ok(status) if status.success()) {
                        tracing::warn!("Panel tidak dapat dibuka; periksa executable quota-pulse-panel dan sesi grafis");
                    }
                });
            }
            Action::CheckAutostart => self.update_autostart(None),
            Action::EnableAutostart => self.update_autostart(Some(true)),
            Action::DisableAutostart => self.update_autostart(Some(false)),
            Action::Refresh => {
                if self.provider.is_none() {
                    self.connect();
                } else if matches!(
                    self.state.auth,
                    AuthState::SignedOut | AuthState::NeedsLogin
                ) {
                    self.authenticate();
                } else {
                    self.refresh();
                }
            }
            Action::MenuOpened => {
                if self
                    .state
                    .usage
                    .as_ref()
                    .is_none_or(|u| (Utc::now() - u.updated_at).num_seconds() > 30)
                {
                    self.refresh();
                }
            }
            Action::Login if !self.state.auth_busy && self.state.auth != AuthState::SigningIn => {
                let Some(provider) = self.provider.clone() else {
                    return;
                };
                self.guard.invalidate();
                self.state.clear_session(AuthState::SigningIn);
                self.state.auth_busy = true;
                self.state.error = None;
                self.early_login = None;
                let (epoch, tx) = (self.guard.epoch, self.completions.clone());
                self.tasks.spawn(async move {
                    let _ = tx
                        .send(Completion::Login(epoch, provider.begin_login().await))
                        .await;
                });
            }
            Action::CancelLogin if !self.state.auth_busy => {
                let (Some(provider), Some(login)) =
                    (self.provider.clone(), self.state.login.take())
                else {
                    return;
                };
                self.guard.invalidate();
                self.state.auth = AuthState::SignedOut;
                self.state.auth_busy = true;
                self.login_deadline = None;
                self.early_login = None;
                let (epoch, tx) = (self.guard.epoch, self.completions.clone());
                self.tasks.spawn(async move {
                    let _ = tx
                        .send(Completion::Cancel(
                            epoch,
                            provider.cancel_login(&login.id).await,
                        ))
                        .await;
                });
            }
            Action::Logout if !self.state.auth_busy => {
                let Some(provider) = self.provider.clone() else {
                    return;
                };
                self.guard.invalidate();
                self.state.usage = None;
                self.state.refreshing = false;
                self.state.auth_busy = true;
                let (epoch, tx) = (self.guard.epoch, self.completions.clone());
                self.tasks.spawn(async move {
                    let _ = tx
                        .send(Completion::Logout(epoch, provider.logout().await))
                        .await;
                });
            }
            Action::ReopenLogin => self.open_browser(),
            _ => (),
        }
    }

    fn completed(&mut self, completion: Completion) {
        // Settings have their own lifecycle; a login/logout must not discard their result.
        let completion = match completion {
            Completion::Autostart(state) => {
                self.autostart = state;
                return;
            }
            other => other,
        };
        let epoch = match &completion {
            Completion::Connected(connection, _) => {
                if *connection != self.connection {
                    return;
                }
                self.guard.epoch
            }
            Completion::Auth(e, _)
            | Completion::Login(e, _)
            | Completion::Cancel(e, _)
            | Completion::Logout(e, _)
            | Completion::Usage(e, _)
            | Completion::Browser(e, _) => *e,
            Completion::Autostart(_) => unreachable!(),
        };
        if !self.guard.accepts(epoch) {
            return;
        }
        match completion {
            Completion::Connected(_, Ok(provider)) => {
                self.state.connecting = false;
                self.state.connected = true;
                self.provider = Some(provider);
                self.connected_at = Some(Instant::now());
                self.authenticate();
            }
            Completion::Connected(_, Err(error)) => {
                self.state.connecting = false;
                self.fail(error);
            }
            Completion::Auth(_, result) => {
                self.state.auth_busy = false;
                if self.auth_dirty {
                    self.guard.invalidate();
                    self.state.usage = None;
                    self.state.refreshing = false;
                    self.authenticate();
                    return;
                }
                match result {
                    Ok(Some(info)) => {
                        if self.state.info.as_ref().is_some_and(|old| old != &info) {
                            self.guard.invalidate();
                            self.state.usage = None;
                        }
                        self.state.info = Some(info);
                        self.state.auth = AuthState::SignedIn;
                        self.state.login = None;
                        self.login_deadline = None;
                        self.state.error = None;
                        self.refresh();
                    }
                    Ok(None) => {
                        self.guard.invalidate();
                        self.state.clear_session(AuthState::SignedOut);
                        self.state.error = None;
                    }
                    Err(error) => self.fail(error),
                }
            }
            Completion::Login(_, result) => {
                self.state.auth_busy = false;
                match result {
                    Ok(login) => {
                        self.state.login = Some(login);
                        self.login_deadline = Some(Instant::now() + Duration::from_secs(600));
                        let early = self.early_login.take().filter(|(id, _)| {
                            self.state.login.as_ref().map(|login| login.id.as_str())
                                == id.as_deref()
                        });
                        if let Some((id, success)) = early {
                            self.login_completed(id, success);
                        } else {
                            self.open_browser();
                        }
                    }
                    Err(error) => {
                        self.state.auth = AuthState::SignedOut;
                        self.fail(error);
                    }
                }
            }
            Completion::Cancel(_, result) => {
                self.state.auth_busy = false;
                if let Err(error) = result {
                    self.fail(error)
                } else {
                    self.state.error = None;
                    self.authenticate();
                }
            }
            Completion::Logout(_, result) => {
                self.state.auth_busy = false;
                if let Err(error) = result {
                    self.fail(error)
                } else {
                    self.state.clear_session(AuthState::SignedOut);
                    self.state.error = None;
                    tracing::info!("Akun keluar");
                }
            }
            Completion::Usage(_, result) => {
                self.guard.refreshing = false;
                self.state.refreshing = false;
                match result {
                    Ok(update)
                        if self.state.auth == AuthState::SignedIn
                            && self.guard.accept_usage(epoch, update.sequence) =>
                    {
                        self.state.usage = Some(update.snapshot);
                        self.state.error = None;
                        self.state.error = None;
                        tracing::info!("Kuota diperbarui");
                    }
                    Ok(_) => (),
                    Err(error) => self.fail(error),
                }
            }
            Completion::Browser(_, Err(error)) => self.state.error = Some(error.to_string()),
            Completion::Browser(_, Ok(())) => (),
            Completion::Autostart(_) => unreachable!(),
        }
    }

    fn login_completed(&mut self, id: Option<String>, success: bool) {
        if self.state.auth != AuthState::SigningIn {
            return;
        }
        if self.state.login.is_none() {
            self.early_login = Some((id, success));
            return;
        }
        if self.state.login.as_ref().map(|login| login.id.as_str()) != id.as_deref() {
            return;
        }
        self.state.login = None;
        self.login_deadline = None;
        if success {
            self.authenticate();
        } else {
            self.state.auth = AuthState::SignedOut;
            self.state.error = Some(Error::Login.to_string());
        }
    }

    fn notice(&mut self, message: ProviderNotice) {
        if message.connection != self.connection || self.provider.is_none() {
            return;
        }
        match message.notice {
            Notice::Disconnected(error) => self.fail(error),
            Notice::LoginCompleted { id, success } => self.login_completed(id, success),
            Notice::AuthUpdated if !self.state.auth_busy => {
                self.guard.invalidate();
                self.state.usage = None;
                self.state.refreshing = false;
                if let Some(provider) = &self.provider {
                    provider.clear_cache();
                }
                self.authenticate();
            }
            Notice::AuthUpdated => self.auth_dirty = true,
            Notice::Usage { value, sequence }
                if self.state.auth == AuthState::SignedIn && !self.state.auth_busy =>
            {
                if let Some(provider) = &self.provider {
                    match provider.apply_update(&value, sequence) {
                        Ok(Some(update)) if self.guard.accept_usage(self.guard.epoch, sequence) => {
                            self.state.usage = Some(update.snapshot);
                        }
                        Ok(_) => (),
                        Err(error) => self.fail(error),
                    }
                }
            }
            _ => (),
        }
    }
}

pub fn restart_delay(failures: usize) -> Duration {
    Duration::from_secs([1, 2, 5, 10, 30][failures.min(4)])
}

pub async fn run(config: Config, home: PathBuf) -> Result<(), String> {
    run_with_config(
        config,
        home,
        crate::config::config_path().map_err(|_| "Lokasi konfigurasi tidak tersedia")?,
    )
    .await
}

pub async fn run_with_config(
    config: Config,
    home: PathBuf,
    config_path: PathBuf,
) -> Result<(), String> {
    let (providers_tx, mut providers) = mpsc::channel(1);
    let (appearance_tx, mut appearance) = mpsc::channel(1);
    let (tray_tx, mut tray_requests) = mpsc::channel::<crate::ui::TrayRequest>(8);
    let (target_tx, mut targeted) = mpsc::channel(32);
    let (actions_tx, mut actions) = mpsc::channel(32);
    let mut config = config;
    let state = AccountState::default();
    let mut desktop = DesktopInterface::new(&state, &config, actions_tx.clone());
    desktop.providers = Some(providers_tx);
    desktop.appearance = Some(appearance_tx);
    desktop.targeted = Some(target_tx.clone());
    desktop.tray_requests = Some(tray_tx);
    let instance = zbus::connection::Builder::session()
        .map_err(|_| "D-Bus sesi tidak tersedia")?
        .name("org.quotapulse.App")
        .map_err(|_| "Nama aplikasi tidak valid")?
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .serve_at("/org/quotapulse/App", desktop)
        .map_err(|_| "Interface panel tidak dapat dibuat")?
        .build()
        .await
        .map_err(|_| "Quota Pulse sudah berjalan atau D-Bus tidak tersedia")?;
    let mut tray = TrayManager::new(actions_tx, target_tx);
    tray.sync(&config, &[]).await?;
    let (mut codex, mut codex_completions, mut codex_notices) =
        Runtime::new(config.clone(), home.clone(), ProviderId::OpenAi);
    let (mut claude, mut claude_completions, mut claude_notices) =
        Runtime::new(config.clone(), home.clone(), ProviderId::Anthropic);
    let (mut antigravity, mut agy_completions, mut agy_notices) =
        Runtime::new(config.clone(), home, ProviderId::Antigravity);
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|_| "Handler SIGTERM gagal")?;
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let mut timer = tokio::time::interval(Duration::from_secs(config.refresh_interval_seconds));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    codex.update_autostart(None);
    codex.connect();
    claude.connect();
    antigravity.connect();
    loop {
        let far_future = Instant::now() + Duration::from_secs(86400 * 365);
        tokio::select! {
            _ = &mut interrupt => break,
            _ = terminate.recv() => break,
            Some(action) = actions.recv() => {
                match action {
                    Action::Quit => break,
                    Action::RefreshAll => {
                        codex.handle_action(Action::Refresh).await;
                        claude.handle_action(Action::Refresh).await;
                        antigravity.handle_action(Action::Refresh).await;
                    }
                    Action::OpenPanel => {
                        codex.action(Action::OpenPanel);
                        claude.action(Action::MenuOpened);
                        antigravity.action(Action::MenuOpened);
                    }
                    Action::CheckAutostart | Action::EnableAutostart | Action::DisableAutostart => codex.action(action),
                    _ => {
                        let runtime = match config.selected_provider {
                            ProviderId::OpenAi => &mut codex,
                            ProviderId::Anthropic => &mut claude,
                            ProviderId::Antigravity => &mut antigravity,
                        };
                        runtime.handle_action(action).await;
                    }
                }
            }
            Some((provider, action)) = targeted.recv() => {
                let runtime = match provider {
                    ProviderId::OpenAi => &mut codex,
                    ProviderId::Anthropic => &mut claude,
                    ProviderId::Antigravity => &mut antigravity,
                };
                runtime.handle_action(action).await;
            }
            Some((setting, reply)) = tray_requests.recv() => {
                let runtime = match setting.provider {
                    ProviderId::OpenAi => &codex,
                    ProviderId::Anthropic => &claude,
                    ProviderId::Antigravity => &antigravity,
                };
                let result = if runtime.state.auth != AuthState::SignedIn || !config.accounts.iter().any(|a| a.enabled && a.provider == setting.provider) {
                    Err("Pengaturan tray tersedia setelah login".to_string())
                } else {
                    let mut next = config.clone();
                    next.tray.retain(|s| s.provider != setting.provider);
                    next.tray.push(setting);
                    next.save(&config_path).map(|()| config = next)
                };
                let _ = reply.send(result);
            }
            Some((language, theme, reply)) = appearance.recv() => {
                let mut next = config.clone();
                next.language = language;
                next.theme = theme;
                let result = next.save(&config_path).map(|()| config = next);
                let _ = reply.send(result);
            }
            Some((provider, reply)) = providers.recv() => {
                let mut next = config.clone();
                next.selected_provider = provider;
                let result = next.save(&config_path).map(|()| config = next);
                let _ = reply.send(result);
            }
            Some(completion) = codex_completions.recv() => codex.completed(completion),
            Some(completion) = claude_completions.recv() => claude.completed(completion),
            Some(completion) = agy_completions.recv() => antigravity.completed(completion),
            Some(notice) = codex_notices.recv() => codex.notice(notice),
            Some(notice) = claude_notices.recv() => claude.notice(notice),
            Some(notice) = agy_notices.recv() => antigravity.notice(notice),
            _ = timer.tick() => { codex.tick(); claude.tick(); antigravity.tick(); }
            _ = tokio::time::sleep_until(codex.retry_at.unwrap_or(far_future)), if codex.retry_at.is_some() => codex.connect(),
            _ = tokio::time::sleep_until(claude.retry_at.unwrap_or(far_future)), if claude.retry_at.is_some() => claude.connect(),
            _ = tokio::time::sleep_until(antigravity.retry_at.unwrap_or(far_future)), if antigravity.retry_at.is_some() => antigravity.connect(),
            _ = tokio::time::sleep_until(codex.login_deadline.unwrap_or(far_future)), if codex.login_deadline.is_some() => codex.expire_login(),
            _ = tokio::time::sleep_until(claude.login_deadline.unwrap_or(far_future)), if claude.login_deadline.is_some() => claude.expire_login(),
            _ = tokio::time::sleep_until(antigravity.login_deadline.unwrap_or(far_future)), if antigravity.login_deadline.is_some() => antigravity.expire_login(),
            Some(result) = codex.tasks.join_next(), if !codex.tasks.is_empty() => {
                if result.is_err() { codex.fail(Error::Transport); }
            }
            Some(result) = claude.tasks.join_next(), if !claude.tasks.is_empty() => {
                if result.is_err() { claude.fail(Error::ClaudeUnavailable); }
            }
            Some(result) = antigravity.tasks.join_next(), if !antigravity.tasks.is_empty() => {
                if result.is_err() { antigravity.fail(Error::AntigravityUnavailable); }
            }
        }
        // Provider identity stays pinned inside each runtime; appearance is shared.
        for runtime in [&mut codex, &mut claude, &mut antigravity] {
            runtime.config.language = config.language;
            runtime.config.theme = config.theme;
        }
        config.codex_path = codex.config.codex_path.clone();
        let state = match config.selected_provider {
            ProviderId::OpenAi => &codex.state,
            ProviderId::Anthropic => &claude.state,
            ProviderId::Antigravity => &antigravity.state,
        };
        let snapshot = UiSnapshot::new(state, &config);
        let provider_views = vec![
            UiSnapshot::new(&codex.state, &codex.config),
            UiSnapshot::new(&claude.state, &claude.config),
            UiSnapshot::new(&antigravity.state, &antigravity.config),
        ];
        let interface = instance
            .object_server()
            .interface::<_, DesktopInterface>("/org/quotapulse/App")
            .await
            .map_err(|_| "Interface panel tidak tersedia")?;
        let mut desktop = interface.get_mut().await;
        if desktop.provider_views != provider_views {
            desktop.provider_views = provider_views;
            let _ = desktop
                .provider_snapshots_changed(interface.signal_emitter())
                .await;
        }
        if desktop.view != snapshot {
            desktop.view = snapshot;
            let _ = desktop.snapshot_changed(interface.signal_emitter()).await;
        }
        if desktop.autostart != codex.autostart {
            desktop.autostart = codex.autostart.clone();
            let _ = desktop.autostart_changed(interface.signal_emitter()).await;
        }
        if desktop.selected_provider != config.selected_provider {
            desktop.selected_provider = config.selected_provider;
            let _ = desktop
                .selected_provider_changed(interface.signal_emitter())
                .await;
        }
        let path = config.codex_path.to_string_lossy().into_owned();
        if desktop.codex_path != path {
            desktop.codex_path = path;
            let _ = desktop.codex_path_changed(interface.signal_emitter()).await;
        }
        let settings = [
            ProviderId::OpenAi,
            ProviderId::Anthropic,
            ProviderId::Antigravity,
        ]
        .into_iter()
        .map(|p| config.tray_for(p))
        .collect::<Vec<_>>();
        if desktop.tray_settings != settings {
            desktop.tray_settings = settings;
            let _ = desktop
                .tray_settings_changed(interface.signal_emitter())
                .await;
        }
        drop(desktop);
        if let Err(error) = tray
            .sync(
                &config,
                &[
                    (ProviderId::OpenAi, &codex.state),
                    (ProviderId::Anthropic, &claude.state),
                    (ProviderId::Antigravity, &antigravity.state),
                ],
            )
            .await
        {
            tracing::warn!(%error, "Tray update failed");
        }
    }
    codex.tasks.shutdown().await;
    claude.tasks.shutdown().await;
    antigravity.tasks.shutdown().await;
    codex.stop().await;
    claude.stop().await;
    antigravity.stop().await;
    tray.shutdown().await;
    tracing::info!("Quota Pulse ditutup");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refresh_is_deduplicated_and_previous_sessions_are_ignored() {
        let mut guard = SessionGuard::default();
        let epoch = guard.begin_refresh().unwrap();
        assert!(guard.begin_refresh().is_none());
        assert!(guard.accept_usage(epoch, 8));
        assert!(!guard.accept_usage(epoch, 7));
        guard.invalidate();
        assert!(!guard.accept_usage(epoch, 99));
        assert!(guard.begin_refresh().is_some());
    }
    #[tokio::test]
    async fn provider_sessions_keep_snapshots_and_invalidation_independent() {
        let temp = tempfile::tempdir().unwrap();
        let (mut codex, _, _) =
            Runtime::new(Config::default(), temp.path().into(), ProviderId::OpenAi);
        let (mut claude, _, _) =
            Runtime::new(Config::default(), temp.path().into(), ProviderId::Anthropic);
        for runtime in [&mut codex, &mut claude] {
            runtime.state.auth = AuthState::SignedIn;
            runtime.state.connected = true;
        }
        let usage = crate::provider::claude::map_usage(
            serde_json::json!({"five_hour":{"utilization":13}}),
            "test",
        )
        .unwrap();
        let epoch = claude.guard.begin_refresh().unwrap();
        claude.completed(Completion::Usage(
            epoch,
            Ok(UsageUpdate {
                snapshot: usage.clone(),
                sequence: 1,
            }),
        ));
        let codex_epoch = codex.guard.begin_refresh().unwrap();
        codex.guard.invalidate();
        codex.completed(Completion::Usage(
            codex_epoch,
            Ok(UsageUpdate {
                snapshot: usage.clone(),
                sequence: 1,
            }),
        ));
        assert!(codex.state.usage.is_none());
        assert_eq!(
            claude.state.usage.as_ref().unwrap().limits[0].remaining(),
            87.0
        );
        codex.fail(Error::AuthRequired);
        assert_eq!(claude.state.auth, AuthState::SignedIn);
        claude.fail(Error::ClaudeUnavailable);
        assert!(claude.state.usage.is_some());
        claude.fail(Error::ClaudeAuth);
        assert!(claude.state.usage.is_none());
        assert_eq!(claude.state.auth, AuthState::NeedsLogin);
        codex.stop().await;
        claude.stop().await;
    }

    #[test]
    fn restart_backoff_is_capped() {
        let delays: Vec<_> = (0..7).map(|n| restart_delay(n).as_secs()).collect();
        assert_eq!(delays, [1, 2, 5, 10, 30, 30, 30]);
    }
}
