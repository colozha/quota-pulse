use crate::{
    app::Action,
    config::Config,
    i18n::{countdown, tr},
    model::{AccountState, ProviderId, UsageLimit},
    ui::UiSnapshot,
};
use chrono::{Local, Utc};
use ksni::{MenuItem, menu::StandardItem};
use tokio::sync::mpsc;

const DEFAULT_TEXT_COLOR: [u8; 3] = [25, 30, 38];
const LONG_PERIOD_TEXT_COLOR: [u8; 3] = [29, 78, 216];

pub fn visible_providers(
    config: &Config,
    states: &[(ProviderId, &AccountState)],
) -> Vec<ProviderId> {
    states
        .iter()
        .filter(|(provider, state)| {
            state.auth == crate::model::AuthState::SignedIn
                && config
                    .accounts
                    .iter()
                    .any(|a| a.enabled && a.provider == *provider)
                && config.tray_for(*provider).enabled
        })
        .take(crate::config::MAX_TRAY_PROVIDERS)
        .map(|(provider, _)| *provider)
        .collect()
}

pub struct TrayManager {
    handles: Vec<(Option<ProviderId>, ksni::Handle<QuotaTray>)>,
    actions: mpsc::Sender<Action>,
    targeted: mpsc::Sender<(ProviderId, Action)>,
}

impl TrayManager {
    pub fn new(
        actions: mpsc::Sender<Action>,
        targeted: mpsc::Sender<(ProviderId, Action)>,
    ) -> Self {
        Self {
            handles: vec![],
            actions,
            targeted,
        }
    }
    pub async fn sync(
        &mut self,
        config: &Config,
        states: &[(ProviderId, &AccountState)],
    ) -> Result<(), String> {
        use ksni::TrayMethods;
        let visible = visible_providers(config, states);
        let desired: Vec<_> = if visible.is_empty() {
            vec![None]
        } else {
            visible.into_iter().map(Some).collect()
        };
        for provider in &desired {
            let mut pinned = config.clone();
            let state = provider
                .and_then(|id| {
                    states
                        .iter()
                        .find(|(p, _)| *p == id)
                        .map(|(_, s)| (*s).clone())
                })
                .unwrap_or_default();
            if let Some(id) = provider {
                pinned.selected_provider = *id;
            }
            if let Some((_, handle)) = self.handles.iter().find(|(id, _)| id == provider) {
                handle
                    .update(|tray| {
                        tray.state = state.clone();
                        tray.set_config(pinned.clone());
                    })
                    .await;
            } else {
                let tray = match provider {
                    Some(id) => QuotaTray::for_provider(
                        state,
                        pinned,
                        *id,
                        self.actions.clone(),
                        self.targeted.clone(),
                    ),
                    None => QuotaTray::neutral(pinned, self.actions.clone()),
                };
                let handle = tray.assume_sni_available(true).spawn().await.map_err(|_| {
                    "Tray tidak dapat dibuat; periksa D-Bus dan ekstensi AppIndicator GNOME"
                        .to_string()
                })?;
                self.handles.push((*provider, handle));
            }
        }
        let mut index = 0;
        while index < self.handles.len() {
            if desired.contains(&self.handles[index].0) {
                index += 1;
            } else {
                let (_, handle) = self.handles.remove(index);
                handle.shutdown().await;
            }
        }
        Ok(())
    }
    pub async fn shutdown(&mut self) {
        for (_, handle) in self.handles.drain(..) {
            handle.shutdown().await;
        }
    }
}

pub struct QuotaTray {
    pub state: AccountState,
    config: Config,
    actions: mpsc::Sender<Action>,
    targeted: Option<mpsc::Sender<(ProviderId, Action)>>,
    neutral: bool,
}

impl QuotaTray {
    pub fn new(state: AccountState, config: Config, actions: mpsc::Sender<Action>) -> Self {
        Self {
            state,
            config,
            actions,
            targeted: None,
            neutral: false,
        }
    }

    pub fn for_provider(
        state: AccountState,
        mut config: Config,
        provider: ProviderId,
        actions: mpsc::Sender<Action>,
        targeted: mpsc::Sender<(ProviderId, Action)>,
    ) -> Self {
        config.selected_provider = provider;
        let mut tray = Self::new(state, config, actions);
        tray.targeted = Some(targeted);
        tray
    }

    pub fn neutral(config: Config, actions: mpsc::Sender<Action>) -> Self {
        let mut tray = Self::new(AccountState::default(), config, actions);
        tray.neutral = true;
        tray
    }

    pub fn set_config(&mut self, config: Config) {
        self.config = config;
    }

    fn send(&self, action: Action) {
        if let Some(targeted) = &self.targeted {
            if !matches!(
                action,
                Action::OpenPanel
                    | Action::Quit
                    | Action::RefreshAll
                    | Action::CheckAutostart
                    | Action::EnableAutostart
                    | Action::DisableAutostart
            ) {
                let _ = targeted.try_send((self.config.selected_provider, action));
                return;
            }
        }
        let _ = self.actions.try_send(action);
    }

    fn selected_quota(&self) -> Option<(&UsageLimit, bool)> {
        let limits = &self.state.usage.as_ref()?.limits;
        let find_period = |minutes| {
            let matches = limits
                .iter()
                .filter(|limit| limit.window_minutes == Some(minutes));
            if self.config.selected_provider == ProviderId::Antigravity {
                matches.min_by(|left, right| left.remaining().total_cmp(&right.remaining()))
            } else {
                matches.into_iter().next()
            }
        };
        let find = |minutes, id| {
            find_period(minutes).or_else(|| {
                limits
                    .iter()
                    .find(|limit| limit.window_minutes.is_none() && limit.id == id)
            })
        };
        let short = find(300, "primary");
        if let Some(limit) = short.filter(|limit| limit.remaining() > 0.0) {
            return Some((limit, false));
        }
        find(10080, "secondary")
            .or_else(|| find_period(43200))
            .map(|limit| (limit, true))
            .or_else(|| short.map(|limit| (limit, false)))
    }

    fn indicator(&self) -> String {
        match self.selected_quota() {
            Some((limit, _)) => format!("{:.0}%", limit.remaining().floor()),
            None if self.state.connecting || self.state.auth_busy => "...".into(),
            None => "?".into(),
        }
    }

    fn lines(&self) -> Vec<String> {
        let view = UiSnapshot::new(&self.state, &self.config);
        let lang = view.language;
        let mut lines = vec![view.provider];
        if let Some(email) = view.email {
            lines.push(email);
        }
        if let Some(plan) = view.plan {
            lines.push(format!("{}: {plan}", tr(lang, "Paket")));
        }
        if let Some(message) = view.quota_message {
            lines.push(message);
        }
        for limit in view.limits {
            lines.push(format!(
                "{}: {:.0}% {}",
                limit.label,
                limit.remaining.floor(),
                tr(lang, "tersisa")
            ));
            lines.push(countdown(lang, limit.resets_at, Utc::now()));
        }
        if let Some(count) = view.resets_available {
            lines.push(format!("{}: {count}", tr(lang, "Reset tersedia")));
        }
        if let Some(balance) = view.credits {
            lines.push(format!("{}: {balance}", tr(lang, "Kredit")));
        }
        if let Some(at) = view.updated_at {
            lines.push(format!(
                "{}: {}",
                tr(lang, "Diperbarui"),
                at.with_timezone(&Local).format("%d/%m %H:%M:%S")
            ));
        }
        lines.push(view.status);
        lines
    }

    fn action_item(&self, label: &str, action: Action, enabled: bool) -> MenuItem<Self> {
        StandardItem {
            label: label.into(),
            enabled,
            activate: Box::new(move |tray: &mut Self| tray.send(action)),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for QuotaTray {
    const MENU_ON_ACTIVATE: bool = true;
    fn id(&self) -> String {
        if self.neutral {
            "quota-pulse".into()
        } else {
            format!(
                "quota-pulse-{}",
                match self.config.selected_provider {
                    ProviderId::OpenAi => "openai",
                    ProviderId::Anthropic => "anthropic",
                    ProviderId::Antigravity => "antigravity",
                }
            )
        }
    }
    fn title(&self) -> String {
        if self.neutral {
            return "Quota Pulse".into();
        }
        let provider = match self.config.selected_provider {
            ProviderId::OpenAi => "Codex",
            ProviderId::Anthropic => "Claude Code",
            ProviderId::Antigravity => "Antigravity",
        };
        match self.selected_quota() {
            Some((limit, long_period)) => format!(
                "Quota Pulse · {provider} · {}: {}",
                crate::i18n::period(
                    self.config.language,
                    &limit.id,
                    limit
                        .window_minutes
                        .or(Some(if long_period { 10080 } else { 300 })),
                ),
                self.indicator(),
            ),
            None => format!("Quota Pulse · {provider} · {}", self.indicator()),
        }
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::SystemServices
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let selected = self.selected_quota();
        let color = selected
            .map(|(limit, _)| {
                self.config
                    .tray_for(self.config.selected_provider)
                    .palette
                    .color(limit.remaining())
            })
            .unwrap_or([255, 160, 180, 205]);
        let text_color = if selected.is_some_and(|(_, long_period)| long_period) {
            LONG_PERIOD_TEXT_COLOR
        } else {
            DEFAULT_TEXT_COLOR
        };
        let indicator = if self.neutral {
            String::new()
        } else {
            self.indicator()
        };
        [16, 22, 24, 32, 48, 64]
            .into_iter()
            .map(|size| render_icon_with_text_color(&indicator, color, text_color, size))
            .collect()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        if self.neutral {
            return ksni::ToolTip {
                title: self.title(),
                description: tr(self.config.language, "Buka Quota Pulse").into(),
                ..Default::default()
            };
        }
        ksni::ToolTip {
            title: self.title(),
            description: self
                .lines()
                .iter()
                .map(|line| escape_html(line))
                .collect::<Vec<_>>()
                .join("\n"),
            ..Default::default()
        }
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        if self.neutral {
            return vec![
                self.action_item(
                    tr(self.config.language, "Buka Quota Pulse"),
                    Action::OpenPanel,
                    true,
                ),
                self.action_item(
                    tr(self.config.language, "Tutup Quota Pulse"),
                    Action::Quit,
                    true,
                ),
            ];
        }
        let view = UiSnapshot::new(&self.state, &self.config);
        let info = |label: &str| {
            StandardItem {
                label: safe_label(label),
                enabled: false,
                ..Default::default()
            }
            .into()
        };
        let mut menu = vec![
            self.action_item(
                tr(view.language, "Buka Quota Pulse"),
                Action::OpenPanel,
                true,
            ),
            MenuItem::Separator,
            info(&view.provider),
        ];
        if let Some(email) = &view.email {
            menu.push(info(email));
        }
        for limit in &view.limits {
            menu.push(self.action_item(
                &safe_label(&format!(
                    "{}: {:.0}% {}",
                    limit.label,
                    limit.remaining.floor(),
                    tr(view.language, "tersisa")
                )),
                Action::OpenPanel,
                true,
            ));
        }
        menu.push(info(&view.status));
        menu.push(MenuItem::Separator);
        for control in &view.controls {
            if control.action == Action::Quit {
                menu.push(MenuItem::Separator);
            }
            menu.push(self.action_item(&control.label, control.action, control.enabled));
        }
        menu
    }
    fn menu_about_to_show(&mut self) {
        self.send(Action::MenuOpened);
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        tracing::warn!(
            "Tray host belum tersedia; aktifkan ekstensi AppIndicator GNOME. Menunggu host kembali."
        );
        true
    }
    fn watcher_online(&self) {
        tracing::info!("Tray host terhubung");
    }
}

pub fn safe_label(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect::<String>()
        .replace('_', "__")
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn tray_color(remaining: f64) -> [u8; 4] {
    if remaining > 70.0 {
        [255, 90, 215, 150]
    } else if remaining >= 30.0 {
        [255, 245, 205, 65]
    } else if remaining >= 5.0 {
        [255, 250, 145, 45]
    } else {
        [255, 250, 90, 100]
    }
}

pub fn render_icon(text: &str, color: [u8; 4], size: i32) -> ksni::Icon {
    render_icon_with_text_color(text, color, DEFAULT_TEXT_COLOR, size)
}

pub fn render_icon_with_text_color(
    text: &str,
    color: [u8; 4],
    text_color: [u8; 3],
    size: i32,
) -> ksni::Icon {
    use gtk::cairo::{Context, FontSlant, FontWeight, Format, ImageSurface, LineCap};
    use std::f64::consts::{FRAC_PI_2, TAU};

    let mut icon = ksni::Icon {
        width: size,
        height: size,
        data: vec![0; (size * size * 4) as usize],
    };
    let draw = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let surface = ImageSurface::create(Format::ARgb32, size, size)?;
        let ctx = Context::new(&surface)?;
        let center = f64::from(size) / 2.0;
        let thickness = f64::from(size) * 0.11;
        let radius = center - 1.0 - thickness / 2.0;

        ctx.set_source_rgb(1.0, 1.0, 1.0);
        ctx.arc(center, center, radius, 0.0, TAU);
        ctx.fill()?;
        ctx.set_line_width(thickness);
        ctx.set_source_rgb(0.91, 0.92, 0.93);
        ctx.arc(center, center, radius, 0.0, TAU);
        ctx.stroke()?;

        // Match the displayed percentage; color still uses the original quota value.
        let label: String = text.trim_end_matches('%').chars().take(3).collect();
        if let Ok(remaining) = label.parse::<f64>() {
            let progress = remaining.clamp(0.0, 100.0) / 100.0;
            if progress > 0.0 {
                ctx.set_source_rgba(
                    f64::from(color[1]) / 255.0,
                    f64::from(color[2]) / 255.0,
                    f64::from(color[3]) / 255.0,
                    f64::from(color[0]) / 255.0,
                );
                ctx.set_line_cap(LineCap::Round);
                ctx.arc(
                    center,
                    center,
                    radius,
                    -FRAC_PI_2,
                    TAU * progress - FRAC_PI_2,
                );
                ctx.stroke()?;
            }
        }

        // Fontconfig resolves Sans to the installed system font, without a display.
        ctx.select_font_face("sans-serif", FontSlant::Normal, FontWeight::Bold);
        ctx.set_font_size(f64::from(size) * 0.42);
        let extents = ctx.text_extents(&label)?;
        let available = (radius - thickness / 2.0) * 1.5;
        let scale = (available / extents.width().max(1.0))
            .min(available / extents.height().max(1.0))
            .min(1.0);
        ctx.set_font_size(f64::from(size) * 0.42 * scale);
        let extents = ctx.text_extents(&label)?;
        ctx.move_to(
            center - extents.width() / 2.0 - extents.x_bearing(),
            center - extents.height() / 2.0 - extents.y_bearing(),
        );
        ctx.set_source_rgb(
            f64::from(text_color[0]) / 255.0,
            f64::from(text_color[1]) / 255.0,
            f64::from(text_color[2]) / 255.0,
        );
        ctx.show_text(&label)?;

        let mut data = Vec::with_capacity((size * size * 4) as usize);
        surface.with_data(|bytes| {
            for row in bytes.chunks_exact(surface.stride() as usize) {
                for pixel in row[..size as usize * 4].chunks_exact(4) {
                    // Cairo stores native-endian, premultiplied ARGB; SNI needs
                    // straight-alpha ARGB in network byte order.
                    let [alpha, red, green, blue] =
                        u32::from_ne_bytes(pixel.try_into().unwrap()).to_be_bytes();
                    let straight = |channel: u8| {
                        if alpha == 0 {
                            0
                        } else {
                            ((u32::from(channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha))
                                .min(255) as u8
                        }
                    };
                    data.extend_from_slice(&[
                        alpha,
                        straight(red),
                        straight(green),
                        straight(blue),
                    ]);
                }
            }
        })?;
        Ok(data)
    };
    match draw() {
        Ok(data) => icon.data = data,
        Err(error) => tracing::warn!("Tidak dapat menggambar ikon tray: {error}"),
    }
    icon
}

#[cfg(test)]
mod multi_provider_tests {
    use super::*;
    use ksni::Tray;

    #[tokio::test]
    async fn menu_routes_to_its_provider_and_global_actions_stay_global() {
        let (actions, mut global) = mpsc::channel(8);
        let (targeted, mut targets) = mpsc::channel(8);
        let codex = QuotaTray::for_provider(
            AccountState::default(),
            Config::default(),
            ProviderId::OpenAi,
            actions.clone(),
            targeted.clone(),
        );
        let claude = QuotaTray::for_provider(
            AccountState::default(),
            Config::default(),
            ProviderId::Anthropic,
            actions.clone(),
            targeted,
        );
        assert_ne!(codex.id(), claude.id());
        codex.send(Action::Refresh);
        claude.send(Action::Logout);
        assert_eq!(
            targets.recv().await,
            Some((ProviderId::OpenAi, Action::Refresh))
        );
        assert_eq!(
            targets.recv().await,
            Some((ProviderId::Anthropic, Action::Logout))
        );
        claude.send(Action::OpenPanel);
        claude.send(Action::Quit);
        assert_eq!(global.recv().await, Some(Action::OpenPanel));
        assert_eq!(global.recv().await, Some(Action::Quit));
        let neutral = QuotaTray::neutral(Config::default(), actions);
        assert_eq!(neutral.title(), "Quota Pulse");
        assert_eq!(neutral.menu().len(), 2);
        assert_ne!(neutral.id(), codex.id());
    }

    #[tokio::test]
    #[ignore = "requires an isolated D-Bus session"]
    async fn manager_reconciles_icons_and_shuts_down_every_service() {
        let (actions, _) = mpsc::channel(8);
        let (targeted, _) = mpsc::channel(8);
        let mut manager = TrayManager::new(actions, targeted);
        let mut config = Config::default();
        let mut state = AccountState::default();
        manager.sync(&config, &[]).await.unwrap();
        assert_eq!(manager.handles.len(), 1);
        assert_eq!(manager.handles[0].0, None);
        state.auth = crate::model::AuthState::SignedIn;
        let states = [
            (ProviderId::OpenAi, &state),
            (ProviderId::Anthropic, &state),
        ];
        manager.sync(&config, &states).await.unwrap();
        assert_eq!(manager.handles.len(), 2);
        let handles: Vec<_> = manager
            .handles
            .iter()
            .map(|(_, handle)| handle.clone())
            .collect();
        config.tray.push(crate::config::ProviderTrayConfig {
            provider: ProviderId::Anthropic,
            enabled: true,
            palette: crate::config::TrayPalette::Blue,
        });
        manager.sync(&config, &states).await.unwrap();
        for handle in &handles {
            assert!(handle.update(|_| ()).await.is_some());
        }
        config.tray[0].enabled = false;
        manager.sync(&config, &states).await.unwrap();
        assert_eq!(manager.handles.len(), 1);
        assert_eq!(manager.handles[0].0, Some(ProviderId::OpenAi));
        assert!(handles[1].update(|_| ()).await.is_none());
        manager.sync(&config, &[]).await.unwrap();
        assert_eq!(manager.handles[0].0, None);
        let neutral = manager.handles[0].1.clone();
        manager.shutdown().await;
        assert!(manager.handles.is_empty());
        assert!(neutral.update(|_| ()).await.is_none());
    }
}
