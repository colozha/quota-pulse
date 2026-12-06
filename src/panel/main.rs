use chrono::{Local, Utc};
use gtk::{gio, glib, prelude::*};
use quota_pulse::{
    app::Action,
    autostart::Autostart,
    config::{ProviderTrayConfig, TrayPalette},
    i18n::{self, Language, Theme, reset_expiration, reset_time},
    model::ProviderId,
    ui::UiSnapshot,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const STYLE: &str = include_str!("panel.css");

struct Panel {
    window: gtk::ApplicationWindow,
    tray_controls: Vec<TrayControls>,
    tray_settings: RefCell<Vec<ProviderTrayConfig>>,
    syncing_tray: Cell<bool>,
    saving_tray: Cell<bool>,
    tray_message: gtk::Label,
    language: Cell<Language>,
    theme: Cell<Theme>,
    codex_section: ProviderSection,
    claude_section: ProviderSection,
    antigravity_section: ProviderSection,
    provider_views: RefCell<Vec<UiSnapshot>>,
    account_controls: RefCell<Vec<quota_pulse::ui::Control>>,
    language_dropdown: gtk::DropDown,
    theme_dropdown: gtk::DropDown,
    appearance_message: gtk::Label,
    syncing_appearance: Cell<bool>,
    saving_appearance: Cell<bool>,
    static_labels: Vec<(gtk::Label, String)>,
    status: gtk::Label,
    settings_revealer: gtk::Revealer,
    settings_toggle: gtk::ToggleButton,
    account_status: gtk::Label,
    actions: gtk::Box,
    refresh: gtk::Button,
    autostart_switch: gtk::Switch,
    autostart_message: gtk::Label,
    autostart: RefCell<Autostart>,
    syncing_autostart: Cell<bool>,
    saving_autostart: Cell<bool>,
    view: RefCell<Option<UiSnapshot>>,
    proxy: RefCell<Option<gio::DBusProxy>>,
}

fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.add_css_class(class);
    label
}

fn clear(container: &gtk::Box) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

struct TrayControls {
    provider: ProviderId,
    root: gtk::Box,
    toggle: gtk::Switch,
    toggle_label: gtk::Label,
    palette: gtk::DropDown,
    palette_label: gtk::Label,
    preview: gtk::DrawingArea,
}

impl TrayControls {
    fn new(provider: ProviderId) -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_margin_top(12);
        root.append(&label(
            match provider {
                ProviderId::OpenAi => "Codex",
                ProviderId::Anthropic => "Claude Code",
                ProviderId::Antigravity => "Antigravity",
            },
            "section-title",
        ));
        let toggle = gtk::Switch::new();
        toggle.set_valign(gtk::Align::Center);
        let toggle_label = label("", "setting-label");
        toggle_label.set_hexpand(true);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        row.append(&toggle_label);
        row.append(&toggle);
        root.append(&row);
        let palette = gtk::DropDown::from_strings(&["Green", "Blue", "Purple"]);
        let palette_label = label("", "setting-label");
        palette_label.set_hexpand(true);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        row.append(&palette_label);
        row.append(&palette);
        root.append(&row);
        let preview = gtk::DrawingArea::new();
        preview.set_content_height(12);
        preview.set_content_width(120);
        root.append(&preview);
        root.set_visible(false);
        Self {
            provider,
            root,
            toggle,
            toggle_label,
            palette,
            palette_label,
            preview,
        }
    }
}

struct ProviderSection {
    root: gtk::Box,
    static_labels: Vec<(gtk::Label, String)>,
    view: RefCell<Option<UiSnapshot>>,
    provider: gtk::Label,
    email: gtk::Label,
    plan: gtk::Label,
    status: gtk::Label,
    connection: gtk::Box,
    expiration: gtk::Label,
    quota: gtk::Box,
    extras: gtk::Box,
    updated: gtk::Label,
    resets: RefCell<Vec<gtk::Label>>,
    bars: RefCell<Vec<gtk::ProgressBar>>,
}
impl ProviderSection {
    fn new() -> Self {
        let static_labels = RefCell::new(Vec::new());
        let label = |text: &str, class: &str| {
            let widget = label(i18n::tr(Language::En, text), class);
            if !text.is_empty() {
                static_labels
                    .borrow_mut()
                    .push((widget.clone(), text.to_owned()));
            }
            widget
        };
        let body = gtk::Box::new(gtk::Orientation::Vertical, 20);
        let identity = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let provider = label("OpenAI · Codex", "provider-title");
        let email = label("", "account-email");
        email.set_selectable(true);
        email.set_hexpand(true);
        let plan = label("", "secondary");
        plan.set_wrap(false);
        plan.set_valign(gtk::Align::Start);
        let provider_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        provider.set_hexpand(true);
        let connection = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        connection.add_css_class("connection-dot");
        connection.add_css_class("disconnected");
        connection.set_size_request(10, 10);
        connection.set_valign(gtk::Align::Center);
        provider_row.append(&provider);
        provider_row.append(&connection);
        let account_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        account_row.append(&email);
        account_row.append(&plan);
        let status = label("Menghubungkan panel…", "secondary");
        identity.append(&provider_row);
        identity.append(&account_row);
        identity.append(&status);
        body.append(&identity);
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let quota_heading = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        quota_heading.set_baseline_position(gtk::BaselinePosition::Center);
        let quota_title = label("Sisa kuota", "section-title");
        quota_title.set_wrap(false);
        quota_title.set_valign(gtk::Align::Baseline);
        let updated = label("", "secondary");
        updated.set_valign(gtk::Align::Baseline);
        updated.set_hexpand(true);
        quota_heading.append(&quota_title);
        quota_heading.append(&updated);
        body.append(&quota_heading);
        let quota = gtk::Box::new(gtk::Orientation::Vertical, 20);
        body.append(&quota);
        let extras = gtk::Box::new(gtk::Orientation::Vertical, 8);
        body.append(&extras);
        let expiration = label("", "secondary");
        body.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        Self {
            root: body,
            static_labels: static_labels.into_inner(),
            view: RefCell::new(None),
            provider,
            email,
            plan,
            status,
            connection,
            expiration,
            quota,
            extras,
            updated,
            resets: RefCell::new(Vec::new()),
            bars: RefCell::new(Vec::new()),
        }
    }
    fn tr<'a>(&self, key: &'a str) -> &'a str {
        i18n::tr(
            self.view
                .borrow()
                .as_ref()
                .map(|v| v.language)
                .unwrap_or(Language::En),
            key,
        )
    }
    fn render(&self, view: UiSnapshot) {
        let language_changed = self
            .view
            .borrow()
            .as_ref()
            .is_none_or(|old| old.language != view.language);
        for (widget, key) in &self.static_labels {
            widget.set_text(i18n::tr(view.language, key));
        }
        self.provider.set_text(&view.provider);
        self.email.set_text(view.email.as_deref().unwrap_or(""));
        self.email.set_visible(view.email.is_some());
        self.plan.set_text(
            &view
                .plan
                .as_ref()
                .map(|v| format!("{}: {v}", i18n::tr(view.language, "Paket")))
                .unwrap_or_default(),
        );
        self.plan.set_visible(view.plan.is_some());
        self.status.set_text(&view.status);
        self.status
            .set_visible(view.status != i18n::tr(view.language, "Terhubung"));
        self.connection.remove_css_class(if view.connected {
            "disconnected"
        } else {
            "connected"
        });
        self.connection.add_css_class(if view.connected {
            "connected"
        } else {
            "disconnected"
        });
        self.connection.set_tooltip_text(Some(&view.status));
        self.connection
            .update_property(&[gtk::accessible::Property::Label(i18n::tr(
                view.language,
                if view.connected {
                    "Terhubung"
                } else {
                    "Tidak terhubung"
                },
            ))]);
        if view.has_error || view.stale {
            self.status.add_css_class("problem");
        } else {
            self.status.remove_css_class("problem");
        }

        let old = self.view.borrow();
        if old.as_ref().is_none_or(|old| {
            language_changed || old.limits != view.limits || old.quota_message != view.quota_message
        }) {
            clear(&self.quota);
            self.resets.borrow_mut().clear();
            self.bars.borrow_mut().clear();
            if let Some(message) = &view.quota_message {
                self.quota.append(&label(message, "secondary"));
            }
            for limit in &view.limits {
                let group = gtk::Box::new(gtk::Orientation::Vertical, 8);
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let period = label(&limit.label, "limit-title");
                period.set_hexpand(true);
                let percent = label(
                    &format!(
                        "{:.0}% {}",
                        limit.remaining.floor(),
                        i18n::tr(view.language, "tersisa")
                    ),
                    "percentage",
                );
                percent.set_xalign(1.0);
                row.append(&period);
                row.append(&percent);
                let bar = gtk::ProgressBar::new();
                bar.set_fraction((limit.remaining / 100.0).clamp(0.0, 1.0));
                bar.add_css_class("quota-bar");
                // Only the known semantic tones are accepted as CSS classes.
                let tone = match limit.tone.as_str() {
                    "warning" => "warning",
                    "critical" => "critical",
                    _ => "normal",
                };
                bar.add_css_class(tone);
                bar.update_property(&[gtk::accessible::Property::Label(&format!(
                    "{} {}",
                    i18n::tr(view.language, "Sisa kuota"),
                    limit.label
                ))]);
                let reset = label(
                    &reset_time(
                        view.language,
                        limit.resets_at,
                        limit.window_minutes,
                        Utc::now(),
                    ),
                    "secondary",
                );
                group.append(&row);
                group.append(&bar);
                group.append(&reset);
                self.quota.append(&group);
                self.bars.borrow_mut().push(bar);
                self.resets.borrow_mut().push(reset);
            }
        }
        if old.as_ref().is_none_or(|old| {
            language_changed
                || old.resets_available != view.resets_available
                || old.credits != view.credits
                || old.reset_credit_expirations != view.reset_credit_expirations
        }) {
            clear(&self.extras);
            for (name, value) in [
                (
                    "Reset tersedia",
                    view.resets_available.map(|n| n.to_string()),
                ),
                ("Kredit", view.credits.clone()),
            ] {
                if let Some(value) = value {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                    let is_resets = name == "Reset tersedia";
                    let name = label(i18n::tr(view.language, name), "secondary");
                    name.set_hexpand(true);
                    let value = label(&value, "detail-value");
                    value.set_xalign(1.0);
                    row.append(&name);
                    row.append(&value);
                    self.extras.append(&row);
                    if is_resets && view.resets_available.is_some_and(|n| n > 0) {
                        self.expiration.set_text(&reset_expiration(
                            view.language,
                            &view.reset_credit_expirations,
                            Utc::now(),
                        ));
                        self.extras.append(&self.expiration);
                    }
                }
            }
            self.extras
                .set_visible(view.resets_available.is_some() || view.credits.is_some());
        }
        self.updated.set_text(
            &view
                .updated_at
                .map(|at| {
                    format!(
                        "({} {})",
                        i18n::tr(view.language, "Diperbarui"),
                        at.with_timezone(&Local).format("%d/%m %H:%M")
                    )
                })
                .unwrap_or_default(),
        );
        self.updated.set_visible(view.updated_at.is_some());
        drop(old);
        self.view.replace(Some(view));
        self.update_times();
    }
    fn update_times(&self) {
        if let Some(view) = self.view.borrow().as_ref() {
            let now = Utc::now();
            for (label, limit) in self.resets.borrow().iter().zip(&view.limits) {
                label.set_text(&reset_time(
                    view.language,
                    limit.resets_at,
                    limit.window_minutes,
                    now,
                ));
            }
            self.expiration.set_text(&reset_expiration(
                view.language,
                &view.reset_credit_expirations,
                now,
            ));
            let stale = view.stale
                || view
                    .updated_at
                    .is_some_and(|at| (Utc::now() - at).num_seconds() >= 900);
            if stale && !view.has_error {
                self.status
                    .set_text(self.tr("Data kuota sudah kedaluwarsa"));
                self.status.set_visible(true);
            }
        }
    }
}

impl Panel {
    fn new(app: &gtk::Application) -> Rc<Self> {
        let static_labels = RefCell::new(Vec::new());
        let label = |text: &str, class: &str| {
            let widget = label(i18n::tr(Language::En, text), class);
            if !text.is_empty() {
                static_labels
                    .borrow_mut()
                    .push((widget.clone(), text.to_owned()));
            }
            widget
        };
        apply_theme(Theme::Light);
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Quota Pulse")
            .default_width(380)
            .default_height(600)
            .build();
        window.set_icon_name(Some("org.quotapulse.Panel"));
        let header = gtk::HeaderBar::new();
        header.set_decoration_layout(Some(":close"));
        let title = label("Quota Pulse", "app-title");
        title.set_wrap(false);
        header.set_title_widget(Some(&title));
        let refresh = gtk::Button::from_icon_name("view-refresh-symbolic");
        refresh.set_tooltip_text(Some("Segarkan kuota"));
        refresh.set_sensitive(false);
        header.pack_end(&refresh);
        window.set_titlebar(Some(&header));

        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .build();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 20);
        body.set_margin_top(24);
        body.set_margin_bottom(24);
        body.set_margin_start(24);
        body.set_margin_end(24);
        let codex_section = ProviderSection::new();
        let claude_section = ProviderSection::new();
        let antigravity_section = ProviderSection::new();
        codex_section.root.set_visible(false);
        body.append(&codex_section.root);
        body.append(&claude_section.root);
        claude_section.root.set_visible(false);
        body.append(&antigravity_section.root);
        antigravity_section.root.set_visible(false);
        let status = label("Menghubungkan panel…", "secondary");
        body.append(&status);
        let settings = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let settings_header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let settings_title = label("Pengaturan", "section-title");
        settings_title.set_hexpand(true);
        let settings_toggle = gtk::ToggleButton::new();
        settings_toggle.set_icon_name("pan-down-symbolic");
        settings_toggle.add_css_class("flat");
        settings_toggle.set_tooltip_text(Some("Buka pengaturan"));
        settings_toggle.update_property(&[gtk::accessible::Property::Label("Buka pengaturan")]);
        settings_toggle.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
        settings_header.append(&settings_title);
        settings_header.append(&settings_toggle);
        body.append(&settings_header);
        let settings_revealer = gtk::Revealer::new();
        settings_revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
        settings_revealer.set_transition_duration(150);
        settings_revealer.set_reveal_child(false);
        settings_revealer.set_child(Some(&settings));
        let language_dropdown = gtk::DropDown::from_strings(&["EN / English", "ID / Indonesian"]);
        let theme_dropdown = gtk::DropDown::from_strings(&["Light", "Dark"]);
        for (name, dropdown) in [("Bahasa", &language_dropdown), ("Tema", &theme_dropdown)] {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
            let title = label(name, "setting-label");
            title.set_hexpand(true);
            dropdown.set_valign(gtk::Align::Center);
            dropdown.set_sensitive(false);
            dropdown.update_property(&[gtk::accessible::Property::Label(i18n::tr(
                Language::En,
                name,
            ))]);
            row.append(&title);
            row.append(dropdown);
            settings.append(&row);
        }
        let tray_controls = vec![
            TrayControls::new(ProviderId::OpenAi),
            TrayControls::new(ProviderId::Anthropic),
            TrayControls::new(ProviderId::Antigravity),
        ];
        for controls in &tray_controls {
            settings.append(&controls.root);
        }
        let tray_message = label("", "secondary");
        tray_message.set_visible(false);
        settings.append(&tray_message);
        settings.append(&label(
            "Claude Code memakai sesi CLI. Jalankan claude auth login lalu segarkan.",
            "secondary",
        ));
        settings.append(&label(
            "Antigravity memakai sesi CLI. Masuk melalui Antigravity CLI lalu segarkan.",
            "secondary",
        ));
        let appearance_message = label("", "secondary");
        appearance_message.set_visible(false);
        settings.append(&appearance_message);
        let setting_row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let setting_label = label("Jalankan saat masuk desktop", "setting-label");
        setting_label.set_hexpand(true);
        let autostart_switch = gtk::Switch::new();
        autostart_switch.set_valign(gtk::Align::Center);
        autostart_switch.set_sensitive(false);
        autostart_switch.update_property(&[gtk::accessible::Property::Label(
            "Jalankan saat masuk desktop",
        )]);
        setting_row.append(&setting_label);
        setting_row.append(&autostart_switch);
        settings.append(&setting_row);
        settings.append(&label(
            "Quota Pulse berjalan otomatis setelah Anda masuk ke desktop.",
            "secondary",
        ));
        let autostart_message = label("Memeriksa autostart…", "secondary");
        settings.append(&autostart_message);
        body.append(&settings_revealer);
        settings.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        let account_status = label("", "secondary");
        settings.append(&account_status);
        let actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
        settings.append(&actions);
        scroll.set_child(Some(&body));
        window.set_child(Some(&scroll));
        let panel = Rc::new(Self {
            window,
            tray_controls,
            tray_settings: RefCell::new(vec![]),
            syncing_tray: Cell::new(false),
            saving_tray: Cell::new(false),
            tray_message,
            codex_section,
            claude_section,
            antigravity_section,
            provider_views: RefCell::new(Vec::new()),
            account_controls: RefCell::new(Vec::new()),
            language: Cell::new(Language::En),
            theme: Cell::new(Theme::Light),
            language_dropdown,
            theme_dropdown,
            appearance_message,
            syncing_appearance: Cell::new(false),
            saving_appearance: Cell::new(false),
            static_labels: static_labels.into_inner(),
            status,
            settings_revealer,
            settings_toggle,
            account_status,
            actions,
            refresh,
            autostart_switch,
            autostart_message,
            autostart: RefCell::new(Autostart::default()),
            syncing_autostart: Cell::new(false),
            saving_autostart: Cell::new(false),
            view: RefCell::new(None),
            proxy: RefCell::new(None),
        });
        for controls in &panel.tray_controls {
            let provider = controls.provider;
            let weak = Rc::downgrade(&panel);
            controls.toggle.connect_active_notify(move |_| {
                if let Some(panel) = weak.upgrade() {
                    panel.save_tray(provider);
                }
            });
            let weak = Rc::downgrade(&panel);
            controls.palette.connect_selected_notify(move |_| {
                if let Some(panel) = weak.upgrade() {
                    panel.save_tray(provider);
                }
            });
        }
        for dropdown in [&panel.language_dropdown, &panel.theme_dropdown] {
            let weak = Rc::downgrade(&panel);
            dropdown.connect_selected_notify(move |_| {
                if let Some(panel) = weak.upgrade() {
                    panel.save_appearance();
                }
            });
        }
        panel.render_appearance(Language::En, Theme::Light);
        let weak = Rc::downgrade(&panel);
        panel.settings_toggle.connect_toggled(move |button| {
            if let Some(panel) = weak.upgrade() {
                let expanded = button.is_active();
                panel.settings_revealer.set_reveal_child(expanded);
                button.set_icon_name(if expanded {
                    "pan-up-symbolic"
                } else {
                    "pan-down-symbolic"
                });
                let text = if expanded {
                    "Tutup pengaturan"
                } else {
                    "Buka pengaturan"
                };
                button.set_tooltip_text(Some(panel.tr(text)));
                button.update_property(&[gtk::accessible::Property::Label(panel.tr(text))]);
                button.update_state(&[gtk::accessible::State::Expanded(Some(expanded))]);
            }
        });
        let weak = Rc::downgrade(&panel);
        panel.refresh.connect_clicked(move |_| {
            if let Some(panel) = weak.upgrade() {
                panel.perform(Action::Refresh);
            }
        });
        let weak = Rc::downgrade(&panel);
        panel.autostart_switch.connect_state_set(move |_, enabled| {
            if let Some(panel) = weak.upgrade() {
                if panel.syncing_autostart.get() {
                    return glib::Propagation::Proceed;
                }
                panel.set_autostart(enabled);
            }
            glib::Propagation::Stop
        });
        let weak = Rc::downgrade(&panel);
        let timer = glib::timeout_add_seconds_local(30, move || {
            if let Some(panel) = weak.upgrade() {
                panel.update_times();
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            }
        });
        let timer = RefCell::new(Some(timer));
        panel.window.connect_close_request(move |_| {
            if let Some(timer) = timer.borrow_mut().take() {
                timer.remove();
            }
            glib::Propagation::Proceed
        });
        panel
    }

    fn tr<'a>(&self, key: &'a str) -> &'a str {
        i18n::tr(self.language.get(), key)
    }

    fn render_appearance(&self, language: Language, theme: Theme) {
        let changed = self.language.replace(language) != language;
        self.theme.set(theme);
        apply_theme(theme);
        if theme == Theme::Dark {
            self.window.add_css_class("dark");
        } else {
            self.window.remove_css_class("dark");
        }
        self.syncing_appearance.set(true);
        self.language_dropdown
            .set_selected(if language == Language::En { 0 } else { 1 });
        if changed {
            self.theme_dropdown.set_model(Some(&gtk::StringList::new(&[
                self.tr("Terang"),
                self.tr("Gelap"),
            ])));
        }
        self.theme_dropdown
            .set_selected(if theme == Theme::Light { 0 } else { 1 });
        self.syncing_appearance.set(false);
        let enabled = self.proxy.borrow().is_some() && !self.saving_appearance.get();
        self.language_dropdown.set_sensitive(enabled);
        self.theme_dropdown.set_sensitive(enabled);
        if changed {
            for (widget, key) in &self.static_labels {
                widget.set_text(self.tr(key));
            }
        }
        self.refresh
            .set_tooltip_text(Some(self.tr("Segarkan kuota")));
        for (widget, key) in [
            (&self.language_dropdown, "Bahasa"),
            (&self.theme_dropdown, "Tema"),
        ] {
            widget.update_property(&[gtk::accessible::Property::Label(self.tr(key))]);
        }
        self.autostart_switch
            .update_property(&[gtk::accessible::Property::Label(
                self.tr("Jalankan saat masuk desktop"),
            )]);
        let toggle = self.tr(if self.settings_toggle.is_active() {
            "Tutup pengaturan"
        } else {
            "Buka pengaturan"
        });
        self.settings_toggle.set_tooltip_text(Some(toggle));
        self.settings_toggle
            .update_property(&[gtk::accessible::Property::Label(toggle)]);
        for widget in [&self.appearance_message, &self.tray_message] {
            widget.set_text(self.tr(widget.text().as_str()));
        }
        if changed {
            let state = self.autostart.borrow().clone();
            self.render_autostart(state);
        }
    }

    fn render_tray(&self) {
        self.syncing_tray.set(true);
        for controls in &self.tray_controls {
            let active = self
                .provider_views
                .borrow()
                .iter()
                .any(|v| v.selected_provider == controls.provider && v.authenticated);
            controls.root.set_visible(active);
            let setting = self
                .tray_settings
                .borrow()
                .iter()
                .find(|s| s.provider == controls.provider)
                .cloned()
                .unwrap_or_else(|| ProviderTrayConfig::default_for(controls.provider));
            controls.toggle_label.set_text(self.tr("Tampilkan di tray"));
            controls
                .toggle
                .update_property(&[gtk::accessible::Property::Label(
                    self.tr("Tampilkan di tray"),
                )]);
            controls.palette_label.set_text(self.tr("Skema warna"));
            controls
                .palette
                .update_property(&[gtk::accessible::Property::Label(self.tr("Skema warna"))]);
            controls.palette.set_model(Some(&gtk::StringList::new(&[
                self.tr("Hijau"),
                self.tr("Biru"),
                self.tr("Ungu"),
            ])));
            controls.toggle.set_active(setting.enabled);
            controls.palette.set_selected(match setting.palette {
                TrayPalette::Green => 0,
                TrayPalette::Blue => 1,
                TrayPalette::Purple => 2,
            });
            controls.root.set_sensitive(!self.saving_tray.get());
            controls.preview.set_tooltip_text(Some(
                self.tr("Warna kuota: tinggi, sedang, rendah, hampir habis"),
            ));
            controls
                .preview
                .set_draw_func(move |_, ctx, width, height| {
                    let segment = f64::from(width) / 4.0;
                    for (index, [r, g, b]) in setting.palette.colors().into_iter().enumerate() {
                        ctx.set_source_rgb(
                            f64::from(r) / 255.0,
                            f64::from(g) / 255.0,
                            f64::from(b) / 255.0,
                        );
                        ctx.rectangle(
                            index as f64 * segment,
                            0.0,
                            (segment - 4.0).max(1.0),
                            f64::from(height),
                        );
                        let _ = ctx.fill();
                    }
                });
            controls.preview.queue_draw();
        }
        self.syncing_tray.set(false);
    }

    fn save_tray(self: &Rc<Self>, provider: ProviderId) {
        if self.syncing_tray.get() || self.saving_tray.get() {
            return;
        }
        let Some(proxy) = self.proxy.borrow().clone() else {
            return;
        };
        let controls = self
            .tray_controls
            .iter()
            .find(|c| c.provider == provider)
            .unwrap();
        let enabled = controls.toggle.is_active();
        let palette = match controls.palette.selected() {
            0 => "green",
            1 => "blue",
            _ => "purple",
        };
        let provider = match provider {
            ProviderId::OpenAi => "openai",
            ProviderId::Anthropic => "anthropic",
            ProviderId::Antigravity => "antigravity",
        };
        self.saving_tray.set(true);
        for controls in &self.tray_controls {
            controls.root.set_sensitive(false);
        }
        self.tray_message
            .set_text(self.tr("Menyimpan pengaturan tray…"));
        self.tray_message.remove_css_class("problem");
        self.tray_message.set_visible(true);
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = proxy
                .call_future(
                    "SetProviderTray",
                    Some(&(provider, enabled, palette).to_variant()),
                    gio::DBusCallFlags::NONE,
                    10000,
                )
                .await;
            if let Some(panel) = weak.upgrade() {
                panel.saving_tray.set(false);
                panel.read_snapshot(&proxy);
                panel.render_tray();
                panel.tray_message.set_visible(result.is_err());
                if let Err(error) = result {
                    let key = if error.to_string().contains("Maksimal 3") {
                        "Maksimal 3 provider dapat ditampilkan di tray"
                    } else {
                        "Pengaturan belum tersimpan. Coba kembali."
                    };
                    panel.tray_message.set_text(panel.tr(key));
                    panel.tray_message.add_css_class("problem");
                }
            }
        });
    }

    fn save_appearance(self: &Rc<Self>) {
        if self.syncing_appearance.get() || self.saving_appearance.get() {
            return;
        }
        let Some(proxy) = self.proxy.borrow().clone() else {
            return;
        };
        let language = if self.language_dropdown.selected() == 0 {
            "en"
        } else {
            "id"
        };
        let theme = if self.theme_dropdown.selected() == 0 {
            "light"
        } else {
            "dark"
        };
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        self.saving_appearance.set(true);
        self.language_dropdown.set_sensitive(false);
        self.theme_dropdown.set_sensitive(false);
        self.appearance_message.set_visible(false);
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = proxy
                .call_future(
                    "SetAppearance",
                    Some(&(language, theme).to_variant()),
                    gio::DBusCallFlags::NONE,
                    10000,
                )
                .await;
            if let Some(panel) = weak.upgrade() {
                panel.saving_appearance.set(false);
                panel.read_snapshot(&proxy);
                if gtk::prelude::GtkWindowExt::focus(&panel.window).is_none() {
                    if let Some(focus) = focus {
                        focus.grab_focus();
                    }
                }
                if result.is_err() {
                    panel
                        .appearance_message
                        .set_text(panel.tr("Pengaturan belum tersimpan. Coba kembali."));
                    panel.appearance_message.add_css_class("problem");
                    panel.appearance_message.set_visible(true);
                }
            }
        });
    }

    fn update_times(&self) {
        self.codex_section.update_times();
        self.claude_section.update_times();
        self.antigravity_section.update_times();
    }

    fn render(self: &Rc<Self>, view: UiSnapshot) {
        self.render_appearance(view.language, view.theme);
        let section = match view.selected_provider {
            quota_pulse::model::ProviderId::OpenAi => &self.codex_section,
            quota_pulse::model::ProviderId::Anthropic => &self.claude_section,
            quota_pulse::model::ProviderId::Antigravity => &self.antigravity_section,
        };
        section.render(view.clone());
        section.root.set_visible(view.authenticated);
        self.status.set_visible(false);
        self.view.replace(Some(view.clone()));
        if self.provider_views.borrow().is_empty() {
            self.render_controls(&view);
            self.refresh.set_sensitive(
                view.controls
                    .iter()
                    .any(|c| c.action == Action::Refresh && c.enabled),
            );
        }
        self.update_times();
    }

    fn render_controls(self: &Rc<Self>, view: &UiSnapshot) {
        let controls = view
            .controls
            .iter()
            .filter(|c| !matches!(c.action, Action::Refresh | Action::Quit))
            .cloned()
            .collect::<Vec<_>>();
        self.account_status
            .set_text(&format!("Codex: {}", view.status));
        self.account_status.set_visible(!view.authenticated);
        if *self.account_controls.borrow() == controls {
            return;
        }
        clear(&self.actions);
        for control in &controls {
            let button = gtk::Button::with_label(&control.label);
            button.set_sensitive(control.enabled);
            if control.action == Action::Login {
                button.add_css_class("suggested-action");
            }
            let weak = Rc::downgrade(self);
            let action = control.action;
            button.connect_clicked(move |_| {
                if let Some(panel) = weak.upgrade() {
                    panel.perform_provider(quota_pulse::model::ProviderId::OpenAi, action);
                }
            });
            self.actions.append(&button);
        }
        self.account_controls.replace(controls);
    }

    fn render_provider_views(self: &Rc<Self>, views: Vec<UiSnapshot>) {
        let mut visible = false;
        let mut refreshable = false;
        self.codex_section.root.set_visible(false);
        self.claude_section.root.set_visible(false);
        self.antigravity_section.root.set_visible(false);
        if !views
            .iter()
            .any(|v| v.selected_provider == quota_pulse::model::ProviderId::OpenAi)
        {
            clear(&self.actions);
            self.account_controls.borrow_mut().clear();
            self.account_status.set_visible(false);
        }
        for view in &views {
            let section = match view.selected_provider {
                quota_pulse::model::ProviderId::OpenAi => {
                    self.render_controls(view);
                    &self.codex_section
                }
                quota_pulse::model::ProviderId::Anthropic => &self.claude_section,
                quota_pulse::model::ProviderId::Antigravity => &self.antigravity_section,
            };
            section.render(view.clone());
            section.root.set_visible(view.authenticated);
            visible |= view.authenticated;
            refreshable |= view
                .controls
                .iter()
                .any(|c| c.action == Action::Refresh && c.enabled);
        }
        let status = views
            .iter()
            .find(|view| {
                view.selected_provider == quota_pulse::model::ProviderId::Antigravity
                    && view.has_error
            })
            .map(|view| view.status.as_str())
            .unwrap_or(
                self.tr("Belum ada provider yang terhubung. Login lewat CLI lalu segarkan."),
            );
        self.status.set_text(status);
        let antigravity_error = views.iter().any(|view| {
            view.selected_provider == quota_pulse::model::ProviderId::Antigravity && view.has_error
        });
        self.status.set_visible(!visible || antigravity_error);
        self.refresh.set_sensitive(refreshable);
        self.provider_views.replace(views);
        self.render_tray();
    }

    fn perform_provider(self: &Rc<Self>, provider: quota_pulse::model::ProviderId, action: Action) {
        let Some(proxy) = self.proxy.borrow().clone() else {
            return;
        };
        let provider = match provider {
            quota_pulse::model::ProviderId::OpenAi => "openai",
            quota_pulse::model::ProviderId::Anthropic => "anthropic",
            quota_pulse::model::ProviderId::Antigravity => "antigravity",
        };
        let action = serde_json::to_value(action).expect("action serializes");
        let parameters = (provider, action.as_str().unwrap()).to_variant();
        let weak = Rc::downgrade(self);
        self.actions.set_sensitive(false);
        glib::spawn_future_local(async move {
            let result = proxy
                .call_future(
                    "PerformProvider",
                    Some(&parameters),
                    gio::DBusCallFlags::NONE,
                    10000,
                )
                .await;
            if let Some(panel) = weak.upgrade() {
                panel.actions.set_sensitive(true);
                panel.read_snapshot(&proxy);
                if result.is_err() {
                    panel
                        .status
                        .set_text(panel.tr("Tindakan gagal. Periksa koneksi lalu coba kembali."));
                    panel.status.set_visible(true);
                }
            }
        });
    }

    fn perform(self: &Rc<Self>, action: Action) {
        if action == Action::Refresh {
            let Some(proxy) = self.proxy.borrow().clone() else {
                return;
            };
            let weak = Rc::downgrade(self);
            glib::spawn_future_local(async move {
                let result = proxy
                    .call_future("RefreshProviders", None, gio::DBusCallFlags::NONE, 10000)
                    .await;
                if let Some(panel) = weak.upgrade() {
                    panel.read_snapshot(&proxy);
                    if result.is_err() {
                        panel.status.set_text(
                            panel.tr("Tindakan gagal. Periksa koneksi lalu coba kembali."),
                        );
                        panel.status.set_visible(true);
                    }
                }
            });
            return;
        }
        let Some(proxy) = self.proxy.borrow().clone() else {
            return;
        };
        let Some(view) = self.view.borrow().clone() else {
            return;
        };
        if !view
            .controls
            .iter()
            .any(|c| c.action == action && c.enabled)
        {
            return;
        }
        let name = serde_json::to_value(action).expect("action serializes");
        let parameters = (name.as_str().expect("action is a string"),).to_variant();
        let weak = Rc::downgrade(self);
        self.refresh.set_sensitive(false);
        self.actions.set_sensitive(false);
        glib::MainContext::default().spawn_local(async move {
            let result = proxy
                .call_future(
                    "Perform",
                    Some(&parameters),
                    gio::DBusCallFlags::NONE,
                    10000,
                )
                .await;
            if let Some(panel) = weak.upgrade() {
                panel.actions.set_sensitive(true);
                let view = panel.view.borrow().clone();
                if let Some(view) = view {
                    panel.render(view);
                }
                if result.is_err() {
                    panel
                        .status
                        .set_text(panel.tr("Tindakan gagal. Periksa koneksi lalu coba kembali."));
                    panel.status.add_css_class("problem");
                }
            }
        });
    }

    fn read_snapshot(self: &Rc<Self>, proxy: &gio::DBusProxy) {
        if let Some(settings) = proxy
            .cached_property("TraySettings")
            .and_then(|v| v.get::<String>())
            .and_then(|json| serde_json::from_str::<Vec<ProviderTrayConfig>>(&json).ok())
        {
            self.tray_settings.replace(settings);
        }
        let view = proxy
            .cached_property("Snapshot")
            .and_then(|v| v.get::<String>())
            .and_then(|json| serde_json::from_str::<UiSnapshot>(&json).ok());
        if let Some(view) = view {
            self.render(view);
            if let Some(views) = proxy
                .cached_property("ProviderSnapshots")
                .and_then(|v| v.get::<String>())
                .and_then(|json| serde_json::from_str::<Vec<UiSnapshot>>(&json).ok())
            {
                self.render_provider_views(views);
            }
        } else {
            self.status
                .set_text(self.tr("Data panel belum tersedia. Coba buka kembali Quota Pulse."));
            self.refresh.set_sensitive(false);
            self.actions.set_sensitive(false);
        }
    }

    fn render_autostart(&self, state: Autostart) {
        self.syncing_autostart.set(true);
        self.autostart_switch
            .set_active(state.enabled.unwrap_or(false));
        self.syncing_autostart.set(false);
        self.autostart_switch
            .set_sensitive(state.enabled.is_some() && !state.busy && !self.saving_autostart.get());
        self.autostart_message
            .set_text(if state.busy || self.saving_autostart.get() {
                if self.saving_autostart.get() {
                    self.tr("Menyimpan autostart…")
                } else {
                    self.tr("Memeriksa autostart…")
                }
            } else {
                self.tr(state.message.as_deref().unwrap_or(""))
            });
        self.autostart_message
            .set_visible(state.busy || self.saving_autostart.get() || state.message.is_some());
        if state.message.is_some() {
            self.autostart_message.add_css_class("problem");
        } else {
            self.autostart_message.remove_css_class("problem");
        }
        self.autostart.replace(state);
    }

    fn read_autostart(&self, proxy: &gio::DBusProxy) {
        let state = proxy
            .cached_property("Autostart")
            .and_then(|v| v.get::<String>())
            .and_then(|text| serde_json::from_str::<Autostart>(&text).ok())
            .unwrap_or(Autostart {
                enabled: None,
                busy: false,
                message: Some("Status autostart tidak dapat dibaca. Buka kembali panel.".into()),
            });
        if !state.busy {
            self.saving_autostart.set(false);
        }
        self.render_autostart(state);
    }

    fn set_autostart(self: &Rc<Self>, enabled: bool) {
        let state = self.autostart.borrow().clone();
        if state.busy || state.enabled.is_none() || self.saving_autostart.get() {
            return;
        }
        let Some(proxy) = self.proxy.borrow().clone() else {
            return;
        };
        self.saving_autostart.set(true);
        self.render_autostart(state);
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = proxy
                .call_future(
                    "SetAutostart",
                    Some(&(enabled,).to_variant()),
                    gio::DBusCallFlags::NONE,
                    10000,
                )
                .await;
            if result.is_err() {
                if let Some(panel) = weak.upgrade() {
                    panel.saving_autostart.set(false);
                    let mut state = panel.autostart.borrow().clone();
                    state.message = Some("Autostart belum tersimpan. Coba kembali.".into());
                    panel.render_autostart(state);
                }
            }
        });
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let result = gio::DBusProxy::for_bus_future(
                gio::BusType::Session,
                gio::DBusProxyFlags::DO_NOT_AUTO_START,
                None,
                "org.quotapulse.App",
                "/org/quotapulse/App",
                "org.quotapulse.App",
            )
            .await;
            let Some(panel) = weak.upgrade() else {
                return;
            };
            let Ok(proxy) = result else {
                panel
                    .status
                    .set_text(panel.tr("Layanan Quota Pulse tidak dapat dihubungi."));
                return;
            };
            if proxy.name_owner().is_none() {
                panel.status.set_text(panel.tr(
                    "Layanan Quota Pulse belum berjalan. Jalankan layanan lalu buka panel kembali.",
                ));
                return;
            }
            let weak = Rc::downgrade(&panel);
            proxy.connect_local("g-properties-changed", false, move |values| {
                if let Some(panel) = weak.upgrade() {
                    if let Ok(proxy) = values[0].get::<gio::DBusProxy>() {
                        if let Ok(changed) = values[1].get::<glib::Variant>() {
                            let changed = glib::VariantDict::new(Some(&changed));
                            if changed.contains("Snapshot")
                                || changed.contains("ProviderSnapshots")
                                || changed.contains("TraySettings")
                            {
                                panel.read_snapshot(&proxy);
                            }
                            if changed.contains("Autostart") {
                                panel.read_autostart(&proxy);
                            }
                        }
                    }
                }
                None
            });
            let weak = Rc::downgrade(&panel);
            proxy.connect_notify_local(Some("g-name-owner"), move |proxy, _| {
                if proxy.name_owner().is_none() {
                    if let Some(panel) = weak.upgrade() {
                        panel.window.close();
                    }
                }
            });
            panel.proxy.replace(Some(proxy.clone()));
            panel.read_snapshot(&proxy);
            panel.read_autostart(&proxy);
            let _ = proxy
                .call_future("RefreshAutostart", None, gio::DBusCallFlags::NONE, 10000)
                .await;
        });
    }
}

fn apply_theme(theme: Theme) {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_theme_name(Some("Adwaita"));
        settings.set_gtk_application_prefer_dark_theme(theme == Theme::Dark);
    }
}

fn install_style() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(STYLE);
    gtk::style_context_add_provider_for_display(
        &gtk::gdk::Display::default().expect("GTK display"),
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let setup_error = args
        .windows(2)
        .find(|args| args[0] == "--setup-error")
        .map(|args| args[1].clone());
    let app = gtk::Application::builder()
        .application_id(if setup_error.is_some() {
            "org.quotapulse.Panel.Setup"
        } else {
            "org.quotapulse.Panel"
        })
        .build();
    let current: Rc<RefCell<Option<Rc<Panel>>>> = Rc::new(RefCell::new(None));
    app.connect_startup(|_| install_style());
    app.connect_activate(move |app| {
        if let Some(panel) = current.borrow().as_ref() {
            panel.window.present();
            return;
        }
        let panel = Panel::new(app);
        panel.window.present();
        if let Some(message) = &setup_error {
            panel.status.set_text(panel.tr(message));
            panel.status.add_css_class("problem");
        } else {
            panel.connect();
        }
        current.replace(Some(panel));
    });
    app.run_with_args(&["quota-pulse-panel"])
}

#[cfg(test)]
mod tests {
    use super::*;
    use quota_pulse::{
        config::Config,
        model::{AccountInfo, AccountState, AuthState},
        provider::codex::map_usage,
    };
    use std::time::{Duration, Instant};

    fn settle() {
        let until = Instant::now() + Duration::from_millis(250);
        while Instant::now() < until {
            while glib::MainContext::default().pending() {
                glib::MainContext::default().iteration(false);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn capture(panel: &Panel, name: &str) {
        if std::env::var("QUOTA_PULSE_SKIP_CAPTURE").as_deref() == Ok("1") {
            return;
        }
        settle();
        let snapshot = gtk::Snapshot::new();
        let scale = panel.window.scale_factor() as f32;
        snapshot.scale(scale, scale);
        gtk::WidgetPaintable::new(Some(&panel.window)).snapshot(
            &snapshot,
            panel.window.width() as f64,
            panel.window.height() as f64,
        );
        let node = snapshot.to_node().expect("rendered panel node");
        let renderer = panel.window.renderer().expect("native GTK renderer");
        let texture = renderer.render_texture(&node, None);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("target/panel-preview/scale{}", scale as i32));
        std::fs::create_dir_all(&dir).unwrap();
        texture
            .save_to_png(dir.join(format!("{name}.png")))
            .unwrap();
    }

    fn wait_for(mut condition: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(6);
        while !condition() {
            assert!(
                Instant::now() < deadline,
                "panel must receive service updates"
            );
            settle();
        }
    }

    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if self.0.try_wait().ok().flatten().is_none() {
                // SAFETY: this is a child process owned by the synthetic test.
                unsafe {
                    libc::kill(self.0.id() as i32, libc::SIGTERM);
                }
                let _ = self.0.wait();
            }
        }
    }

    #[test]
    #[ignore = "requires a graphical display and an isolated D-Bus session"]
    fn panel_states_progress_and_native_rendering() {
        gtk::init().unwrap();
        install_style();
        let app = gtk::Application::builder()
            .application_id("org.quotapulse.PanelTest")
            .flags(gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(None::<&gio::Cancellable>).unwrap();
        let panel = Panel::new(&app);
        let mut config = Config {
            language: Language::Id,
            ..Default::default()
        };
        let mut state = AccountState {
            connected: true,
            auth: AuthState::SignedIn,
            info: Some(AccountInfo {
                email: Some("account@example.com".into()),
                plan: Some("plus".into()),
            }),
            usage: Some(
                map_usage(
                    serde_json::from_str(include_str!("../../tests/fixtures/rate_limits.json"))
                        .unwrap(),
                    "a",
                )
                .unwrap(),
            ),
            ..Default::default()
        };
        let usage = state.usage.as_mut().unwrap();
        usage.limits[0].used_percent = 69.0;
        usage.limits[1].used_percent = 17.0;
        usage.limits[0].resets_at = Some(Utc::now() + chrono::Duration::minutes(126));
        usage.limits[1].resets_at = Some(Utc::now() + chrono::Duration::hours(158));
        usage.reset_credit_expirations = vec![Utc::now() + chrono::Duration::days(2)];
        let weekly_date = usage.limits[1]
            .resets_at
            .unwrap()
            .with_timezone(&Local)
            .format("%d/%m/%Y %H.%M")
            .to_string();
        panel.render(UiSnapshot::new(&state, &config));
        assert!(!panel.settings_revealer.reveals_child());
        assert!(panel.codex_section.connection.has_css_class("connected"));
        assert!(!panel.codex_section.status.is_visible());
        assert!(
            panel
                .codex_section
                .updated
                .text()
                .starts_with("(Diperbarui ")
        );
        assert!(
            panel.codex_section.resets.borrow()[0]
                .text()
                .contains("(jam ")
        );
        assert!(
            panel.codex_section.resets.borrow()[1]
                .text()
                .ends_with(&format!("({weekly_date})"))
        );
        assert!(
            panel
                .codex_section
                .expiration
                .text()
                .starts_with("Terdekat kedaluwarsa:")
        );
        panel.window.present();
        capture(&panel, "quota-collapsed-light");
        gtk::Settings::default()
            .unwrap()
            .set_gtk_application_prefer_dark_theme(true);
        capture(&panel, "quota-collapsed-dark");
        panel.settings_toggle.set_active(true);
        assert!(panel.settings_revealer.reveals_child());
        panel.render(UiSnapshot::new(&state, &config));
        assert!(panel.settings_revealer.reveals_child());
        panel.settings_toggle.set_active(false);
        assert!(!panel.settings_revealer.reveals_child());
        panel.settings_toggle.set_active(true);
        panel.render_autostart(Autostart {
            enabled: Some(true),
            busy: false,
            message: None,
        });
        assert!(panel.autostart_switch.is_active() && panel.autostart_switch.is_sensitive());
        panel.window.present();
        assert_eq!(panel.codex_section.bars.borrow()[0].fraction(), 0.31);
        assert_eq!(panel.codex_section.bars.borrow()[1].fraction(), 0.83);
        assert!(panel.codex_section.bars.borrow()[0].has_css_class("warning"));
        assert!(panel.codex_section.bars.borrow()[1].has_css_class("normal"));
        let settings = gtk::Settings::default().unwrap();
        settings.set_gtk_application_prefer_dark_theme(false);
        capture(&panel, "signed-in-light");
        settings.set_gtk_application_prefer_dark_theme(true);
        capture(&panel, "signed-in-dark");
        for language in [Language::En, Language::Id] {
            for theme in [Theme::Light, Theme::Dark] {
                config.language = language;
                config.theme = theme;
                panel.render(UiSnapshot::new(&state, &config));
                assert!(panel.settings_revealer.reveals_child());
                assert_eq!(
                    panel.language_dropdown.selected(),
                    if language == Language::En { 0 } else { 1 }
                );
                assert_eq!(
                    panel.theme_dropdown.selected(),
                    if theme == Theme::Light { 0 } else { 1 }
                );
                assert_eq!(
                    panel.refresh.tooltip_text().as_deref(),
                    Some(i18n::tr(language, "Segarkan kuota"))
                );
                assert!(!panel.codex_section.status.is_visible());
                capture(&panel, &format!("appearance-{language:?}-{theme:?}"));
            }
        }
        config.language = Language::Id;
        config.theme = Theme::Dark;
        panel.render(UiSnapshot::new(&state, &config));
        panel.autostart_switch.grab_focus();
        settle();
        let scroll = panel
            .window
            .child()
            .unwrap()
            .downcast::<gtk::ScrolledWindow>()
            .unwrap();
        let adjustment = scroll.vadjustment();
        adjustment.set_value((adjustment.upper() - adjustment.page_size()).max(0.0));
        capture(&panel, "autostart-settings-dark");
        adjustment.set_value(0.0);
        panel.render_autostart(Autostart {
            enabled: Some(false),
            busy: true,
            message: None,
        });
        assert!(!panel.autostart_switch.is_active() && !panel.autostart_switch.is_sensitive());
        panel.render_autostart(Autostart {
            enabled: Some(true),
            busy: false,
            message: Some("Perubahan autostart gagal. Periksa layanan lalu coba kembali.".into()),
        });
        capture(&panel, "autostart-error");
        assert!(panel.autostart_switch.is_active() && panel.autostart_switch.is_sensitive());
        panel.render_autostart(Autostart {
            enabled: None,
            busy: false,
            message: Some(
                "Autostart tidak tersedia. Periksa instalasi layanan Quota Pulse.".into(),
            ),
        });
        assert!(!panel.autostart_switch.is_sensitive());
        for remaining in [0.0, 100.0] {
            state.usage.as_mut().unwrap().limits[0].used_percent = 100.0 - remaining;
            panel.render(UiSnapshot::new(&state, &config));
            assert_eq!(
                panel.codex_section.bars.borrow()[0].fraction(),
                remaining / 100.0
            );
        }
        state.info.as_mut().unwrap().email =
            Some(format!("{}@example.com", "long-account-name-".repeat(5)));
        state.error = Some("Jaringan atau layanan Codex tidak tersedia".into());
        state.usage.as_mut().unwrap().updated_at = Utc::now() - chrono::Duration::minutes(16);
        panel.render(UiSnapshot::new(&state, &config));
        capture(&panel, "long-account-offline");
        assert!(panel.codex_section.connection.has_css_class("disconnected"));
        assert_eq!(
            panel.codex_section.status.text(),
            "Jaringan atau layanan Codex tidak tersedia"
        );
        assert_eq!(panel.codex_section.bars.borrow().len(), 2);
        state.clear_session(AuthState::SignedOut);
        state.error = None;
        panel.render(UiSnapshot::new(&state, &config));
        capture(&panel, "signed-out");
        assert!(panel.codex_section.bars.borrow().is_empty());
        assert!(panel.actions.first_child().is_none());
        assert!(panel.account_status.text().contains("codex login"));
        state.auth = AuthState::SigningIn;
        panel.render(UiSnapshot::new(&state, &config));
        assert!(panel.codex_section.bars.borrow().is_empty());
        assert!(panel.actions.first_child().is_none());
        state.auth = AuthState::SignedIn;
        state.refreshing = true;
        panel.render(UiSnapshot::new(&state, &config));
        assert!(!panel.refresh.is_sensitive());
        let mut claude_config = Config::parse("selected_provider='anthropic'").unwrap();
        let claude_state = AccountState::default();
        for language in [Language::En, Language::Id] {
            for theme in [Theme::Light, Theme::Dark] {
                claude_config.language = language;
                claude_config.theme = theme;
                panel.render(UiSnapshot::new(&claude_state, &claude_config));
                capture(&panel, &format!("claude-{language:?}-{theme:?}"));
            }
        }
        let both_state = AccountState {
            auth: AuthState::SignedIn,
            connected: true,
            usage: Some(
                map_usage(
                    serde_json::from_str(include_str!("../../tests/fixtures/rate_limits.json"))
                        .unwrap(),
                    "openai-default",
                )
                .unwrap(),
            ),
            ..Default::default()
        };
        for language in [Language::En, Language::Id] {
            for theme in [Theme::Light, Theme::Dark] {
                let codex_config = Config {
                    language,
                    theme,
                    ..Default::default()
                };
                let claude_config = Config {
                    selected_provider: quota_pulse::model::ProviderId::Anthropic,
                    ..codex_config.clone()
                };
                let codex_view = UiSnapshot::new(&both_state, &codex_config);
                let mut claude_state = both_state.clone();
                let reset_expiry = Utc::now() + chrono::Duration::days(2);
                claude_state.usage = Some(quota_pulse::provider::claude::map_usage(
                    serde_json::json!({"five_hour":{"utilization":13},"seven_day":{"utilization":2},
                        "cedar_ember":{"eligible":true,"grants":[
                            {"resets_left":1,"paused":false,"ends_at":reset_expiry},
                            {"resets_left":1,"paused":false,"ends_at":reset_expiry + chrono::Duration::days(3)}
                        ]}}), "anthropic-default"
                ).unwrap());
                let claude_view = UiSnapshot::new(&claude_state, &claude_config);
                panel.render(codex_view.clone());
                panel.render_provider_views(vec![codex_view.clone(), claude_view.clone()]);
                assert!(
                    panel.codex_section.root.is_visible() && panel.claude_section.root.is_visible()
                );
                assert_eq!(panel.claude_section.bars.borrow()[0].fraction(), 0.87);
                assert!(panel.claude_section.extras.is_visible());
                let reset_row = panel.claude_section.extras.first_child().unwrap();
                assert_eq!(
                    reset_row
                        .first_child()
                        .unwrap()
                        .downcast::<gtk::Label>()
                        .unwrap()
                        .text(),
                    i18n::tr(language, "Reset tersedia")
                );
                assert_eq!(
                    reset_row
                        .last_child()
                        .unwrap()
                        .downcast::<gtk::Label>()
                        .unwrap()
                        .text(),
                    "2"
                );
                assert_eq!(
                    panel.claude_section.expiration.text(),
                    reset_expiration(language, &[reset_expiry], Utc::now())
                );
                assert!(
                    panel
                        .tray_controls
                        .iter()
                        .all(|c| c.root.is_visible() && c.toggle.is_active())
                );
                assert_eq!(panel.tray_controls[0].palette.selected(), 0);
                assert_eq!(panel.tray_controls[1].palette.selected(), 2);
                panel.settings_toggle.set_active(true);
                let scroll = panel
                    .window
                    .child()
                    .unwrap()
                    .downcast::<gtk::ScrolledWindow>()
                    .unwrap();
                settle();
                if let Some(bounds) = panel.tray_controls[0].root.compute_bounds(&panel.window) {
                    let adjustment = scroll.vadjustment();
                    adjustment.set_value(adjustment.value() + f64::from(bounds.y()) - 60.0);
                }
                capture(&panel, &format!("tray-settings-{language:?}-{theme:?}"));
                scroll.vadjustment().set_value(0.0);

                panel.render(claude_view.clone());
                panel.render_provider_views(vec![codex_view.clone(), claude_view.clone()]);
                assert!(panel.codex_section.root.is_visible());
                capture(&panel, &format!("all-providers-{language:?}-{theme:?}"));
                if let Some(bounds) = panel.claude_section.extras.compute_bounds(&panel.window) {
                    let adjustment = scroll.vadjustment();
                    adjustment.set_value(adjustment.value() + f64::from(bounds.y()) - 180.0);
                }
                capture(&panel, &format!("claude-resets-{language:?}-{theme:?}"));
                scroll.vadjustment().set_value(0.0);
                let mut failed = claude_view.clone();
                failed.has_error = true;
                failed.connected = false;
                failed.status = "Synthetic network error".into();
                panel.render_provider_views(vec![codex_view.clone(), failed]);
                assert!(panel.claude_section.root.is_visible());
                assert_eq!(panel.codex_section.bars.borrow().len(), 2);
                let mut no_resets = claude_view.clone();
                no_resets.resets_available = Some(0);
                no_resets.reset_credit_expirations.clear();
                panel.render_provider_views(vec![codex_view.clone(), no_resets.clone()]);
                assert!(panel.claude_section.extras.is_visible());
                assert_eq!(
                    panel
                        .claude_section
                        .extras
                        .first_child()
                        .unwrap()
                        .last_child()
                        .unwrap()
                        .downcast::<gtk::Label>()
                        .unwrap()
                        .text(),
                    "0"
                );
                assert_eq!(
                    panel.claude_section.extras.first_child(),
                    panel.claude_section.extras.last_child()
                );
                no_resets.resets_available = None;
                panel.render_provider_views(vec![codex_view.clone(), no_resets]);
                assert!(!panel.claude_section.extras.is_visible());
                let mut signed_out = claude_view;
                signed_out.authenticated = false;
                signed_out.limits.clear();
                panel.render_provider_views(vec![codex_view, signed_out]);
                assert!(!panel.claude_section.root.is_visible());
            }
        }
        panel.render_provider_views(vec![]);
        assert!(panel.status.is_visible());
        assert!(!panel.codex_section.root.is_visible() && !panel.claude_section.root.is_visible());
        assert!(panel.tray_controls.iter().all(|c| !c.root.is_visible()));
        panel.window.close();

        // Exercise the real Gio/zbus bridge with a private fake provider, never the live bus.
        let temp = tempfile::tempdir().unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let home = temp
            .path()
            .join("data/quota-pulse/providers/openai/codex-home");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("_scenario.json"), r#"{"signed_in":true}"#).unwrap();
        let fake_bin = temp.path().join("bin");
        std::fs::create_dir(&fake_bin).unwrap();
        std::fs::copy(
            root.join("tests/fixtures/fake_systemctl.py"),
            fake_bin.join("systemctl"),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            fake_bin.join("systemctl"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        std::fs::write(temp.path().join("unit.state"), "enabled").unwrap();
        let config_path = temp.path().join("config.toml");
        std::fs::write(
            &config_path,
            format!(
                "language = \"id\"\ncodex_path = {:?}\n",
                root.join("tests/fixtures/fake_codex.py")
            ),
        )
        .unwrap();
        let mut child = ChildGuard(
            std::process::Command::new(root.join("target/debug/quota-pulse"))
                .arg("--config")
                .arg(&config_path)
                .env("XDG_DATA_HOME", temp.path().join("data"))
                .env("CODEX_HOME", &home)
                .env("CLAUDE_CONFIG_DIR", temp.path().join("claude"))
                .env("QUOTA_PULSE_TEST_UNIT_DIR", temp.path())
                .env(
                    "PATH",
                    format!("{}:{}", fake_bin.display(), std::env::var("PATH").unwrap()),
                )
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        let desktop = gio::DBusProxy::for_bus_sync(
            gio::BusType::Session,
            gio::DBusProxyFlags::DO_NOT_AUTO_START,
            None,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            None::<&gio::Cancellable>,
        )
        .unwrap();
        wait_for(|| {
            desktop
                .call_sync(
                    "NameHasOwner",
                    Some(&("org.quotapulse.App",).to_variant()),
                    gio::DBusCallFlags::NONE,
                    1000,
                    None::<&gio::Cancellable>,
                )
                .unwrap()
                .get::<(bool,)>()
                .unwrap()
                .0
        });
        let live_panel = Panel::new(&app);
        live_panel.window.present();
        live_panel.connect();
        wait_for(|| live_panel.codex_section.bars.borrow().len() == 2);
        assert_eq!(
            live_panel.codex_section.email.text(),
            "synthetic@example.com"
        );
        assert_eq!(live_panel.codex_section.bars.borrow()[0].fraction(), 0.83);
        wait_for(|| live_panel.language_dropdown.is_sensitive());
        live_panel.settings_toggle.set_active(true);
        live_panel.language_dropdown.set_selected(0);
        wait_for(|| {
            live_panel.language.get() == Language::En && live_panel.language_dropdown.is_sensitive()
        });
        assert!(live_panel.settings_revealer.reveals_child());
        assert_eq!(live_panel.codex_section.plan.text(), "Plan: plus");
        live_panel.theme_dropdown.set_selected(1);
        wait_for(|| {
            live_panel.theme.get() == Theme::Dark && live_panel.theme_dropdown.is_sensitive()
        });
        live_panel.language_dropdown.set_selected(1);
        wait_for(|| {
            live_panel.language.get() == Language::Id && live_panel.language_dropdown.is_sensitive()
        });

        assert!(live_panel.language_dropdown.grab_focus());
        let focus = gtk::prelude::GtkWindowExt::focus(&live_panel.window);
        let blocker = temp
            .path()
            .join(format!(".quota-pulse-{}.tmp", child.0.id()));
        std::fs::write(&blocker, "occupied").unwrap();
        live_panel.language_dropdown.set_selected(0);
        wait_for(|| {
            live_panel.appearance_message.is_visible()
                && live_panel.language_dropdown.is_sensitive()
        });
        assert_eq!(live_panel.language.get(), Language::Id);
        assert_eq!(live_panel.language_dropdown.selected(), 1);
        assert_eq!(live_panel.theme.get(), Theme::Dark);
        assert_eq!(gtk::prelude::GtkWindowExt::focus(&live_panel.window), focus);
        live_panel.tray_controls[0].palette.set_selected(1);
        wait_for(|| !live_panel.saving_tray.get() && live_panel.tray_message.is_visible());
        assert_eq!(live_panel.tray_controls[0].palette.selected(), 0);
        assert!(live_panel.tray_message.has_css_class("problem"));
        std::fs::remove_file(blocker).unwrap();
        wait_for(|| live_panel.tray_controls[0].root.is_visible());
        live_panel.tray_controls[0].palette.set_selected(1);
        wait_for(|| {
            !live_panel.saving_tray.get()
                && Config::load(&config_path)
                    .unwrap()
                    .tray_for(ProviderId::OpenAi)
                    .palette
                    == TrayPalette::Blue
        });
        live_panel.tray_controls[0].toggle.set_active(false);
        wait_for(|| {
            !live_panel.saving_tray.get()
                && !Config::load(&config_path)
                    .unwrap()
                    .tray_for(ProviderId::OpenAi)
                    .enabled
        });
        live_panel.tray_controls[0].toggle.set_active(true);
        wait_for(|| {
            !live_panel.saving_tray.get()
                && Config::load(&config_path)
                    .unwrap()
                    .tray_for(ProviderId::OpenAi)
                    .enabled
        });
        wait_for(|| live_panel.autostart_switch.is_sensitive());
        live_panel.autostart_switch.set_active(false);
        wait_for(|| {
            live_panel.autostart.borrow().enabled == Some(false)
                && live_panel.autostart_switch.is_sensitive()
        });
        assert!(child.0.try_wait().unwrap().is_none());
        assert_eq!(live_panel.codex_section.bars.borrow().len(), 2);
        live_panel.autostart_switch.set_active(true);
        wait_for(|| {
            live_panel.autostart.borrow().enabled == Some(true)
                && live_panel.autostart_switch.is_sensitive()
        });
        std::fs::write(temp.path().join("unit.mode"), "fail").unwrap();
        live_panel.autostart_switch.set_active(false);
        wait_for(|| {
            live_panel.autostart.borrow().message.is_some()
                && live_panel.autostart_switch.is_sensitive()
        });
        assert!(live_panel.autostart_switch.is_active());
        assert_eq!(live_panel.codex_section.bars.borrow().len(), 2);
        let mut primary = ChildGuard(
            std::process::Command::new(root.join("target/debug/quota-pulse-panel"))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for(|| {
            desktop
                .call_sync(
                    "NameHasOwner",
                    Some(&("org.quotapulse.Panel",).to_variant()),
                    gio::DBusCallFlags::NONE,
                    1000,
                    None::<&gio::Cancellable>,
                )
                .unwrap()
                .get::<(bool,)>()
                .unwrap()
                .0
        });
        let mut repeated = ChildGuard(
            std::process::Command::new(root.join("target/debug/quota-pulse-panel"))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_for(|| repeated.0.try_wait().unwrap().is_some());
        assert!(repeated.0.wait().unwrap().success());
        assert!(primary.0.try_wait().unwrap().is_none());
        let owner_pid = desktop
            .call_sync(
                "GetConnectionUnixProcessID",
                Some(&("org.quotapulse.Panel",).to_variant()),
                gio::DBusCallFlags::NONE,
                1000,
                None::<&gio::Cancellable>,
            )
            .unwrap()
            .get::<(u32,)>()
            .unwrap()
            .0;
        assert_eq!(owner_pid, primary.0.id());
        let requests = std::fs::read_to_string(home.join("_requests.jsonl")).unwrap();
        assert_eq!(
            requests
                .lines()
                .filter(
                    |line| serde_json::from_str::<serde_json::Value>(line).unwrap()["method"]
                        == "initialize"
                )
                .count(),
            1
        );
        live_panel
            .proxy
            .borrow()
            .as_ref()
            .unwrap()
            .call_sync(
                "SetSelectedProvider",
                Some(&("anthropic",).to_variant()),
                gio::DBusCallFlags::NONE,
                10000,
                None::<&gio::Cancellable>,
            )
            .unwrap();
        wait_for(|| {
            live_panel.view.borrow().as_ref().is_some_and(|v| {
                v.selected_provider == quota_pulse::model::ProviderId::Anthropic
                    && v.limits.is_empty()
                    && v.has_error
            })
        });
        assert_eq!(live_panel.codex_section.bars.borrow().len(), 2);
        assert!(live_panel.codex_section.root.is_visible());
        assert!(!live_panel.claude_section.root.is_visible());
        assert!(live_panel.actions.first_child().is_none());
        assert_eq!(
            Config::load(&config_path).unwrap().selected_provider,
            quota_pulse::model::ProviderId::Anthropic
        );
        live_panel
            .proxy
            .borrow()
            .as_ref()
            .unwrap()
            .call_sync(
                "SetSelectedProvider",
                Some(&("openai",).to_variant()),
                gio::DBusCallFlags::NONE,
                10000,
                None::<&gio::Cancellable>,
            )
            .unwrap();
        wait_for(|| {
            live_panel.view.borrow().as_ref().is_some_and(|v| {
                v.selected_provider == quota_pulse::model::ProviderId::OpenAi && v.limits.len() == 2
            })
        });
        assert!(live_panel.actions.first_child().is_none());
        std::fs::write(home.join("_scenario.json"), r#"{"signed_in":false}"#).unwrap();
        live_panel.perform(Action::Refresh);
        wait_for(|| {
            live_panel
                .view
                .borrow()
                .as_ref()
                .is_some_and(|v| v.email.is_none() && v.limits.is_empty())
        });
        assert!(live_panel.codex_section.bars.borrow().is_empty());
        // Closing a panel leaves the service and provider running.
        live_panel.window.close();
        assert!(child.0.try_wait().unwrap().is_none());
        let closing_panel = Panel::new(&app);
        closing_panel.window.present();
        closing_panel.connect();
        wait_for(|| closing_panel.proxy.borrow().is_some());
        closing_panel.perform(Action::Quit);
        wait_for(|| child.0.try_wait().unwrap().is_some());
        wait_for(|| primary.0.try_wait().unwrap().is_some());
        assert!(primary.0.wait().unwrap().success());
        wait_for(|| !closing_panel.window.is_visible());
        assert!(home.join("_stopped").exists());
    }
}
