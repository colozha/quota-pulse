//! Run in an isolated session bus: dbus-run-session -- cargo test --test desktop -- --ignored
use serde_json::json;
use std::{
    collections::HashMap, fs, os::unix::fs::PermissionsExt, path::PathBuf, process::Stdio,
    time::Duration,
};
use tokio::process::Command;
use zbus::{Proxy, proxy::CacheProperties, zvariant::OwnedValue};

struct ChildGuard(tokio::process::Child);
impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0.id() {
            // SAFETY: sends SIGTERM to the child application owned by this test.
            unsafe {
                libc::kill(pid as i32, libc::SIGTERM);
            }
        }
    }
}

type Items = Vec<(i32, HashMap<String, OwnedValue>)>;
async fn items(menu: &Proxy<'_>) -> Items {
    type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);
    let (_, (_, _, children)): (u32, Layout) = menu
        .call("GetLayout", &(0i32, 1i32, vec!["label", "enabled"]))
        .await
        .unwrap();
    children
        .into_iter()
        .map(|child| {
            let mut fields = zbus::zvariant::Structure::try_from(child)
                .unwrap()
                .into_fields();
            let id = fields.remove(0).downcast::<i32>().unwrap();
            let props = fields
                .remove(0)
                .downcast::<HashMap<String, OwnedValue>>()
                .unwrap();
            (id, props)
        })
        .collect()
}
fn item_id(items: &Items, label: &str) -> Option<i32> {
    items.iter().find_map(|(id, props)| {
        props
            .get("label")
            .and_then(|v| <&str>::try_from(v).ok())
            .filter(|v| *v == label)
            .map(|_| *id)
    })
}
async fn wait_label(menu: &Proxy<'_>, label: &str) -> i32 {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if let Some(id) = item_id(&items(menu).await, label) {
                return id;
            };
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("tray state should update")
}
async fn click(menu: &Proxy<'_>, label: &str) {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let current = items(menu).await;
            if let Some(id) = item_id(&current, label) {
                let enabled = current
                    .iter()
                    .find(|(item, _)| *item == id)
                    .and_then(|(_, props)| props.get("enabled"))
                    .and_then(|v| bool::try_from(v).ok())
                    .unwrap_or(true);
                if enabled
                    && menu
                        .call::<_, _, ()>("Event", &(id, "clicked", OwnedValue::from(0i32), 0u32))
                        .await
                        .is_ok()
                {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .expect("action should be available");
}

async fn tray_name(bus: &zbus::Connection, pid: u32, id: &str) -> String {
    tokio::time::timeout(Duration::from_secs(6), async {
        let dbus = zbus::fdo::DBusProxy::new(bus).await.unwrap();
        loop {
            for name in dbus.list_names().await.unwrap() {
                if name.starts_with(&format!("org.kde.StatusNotifierItem-{pid}-")) {
                    if let Ok(proxy) = Proxy::new(
                        bus,
                        name.as_str(),
                        "/StatusNotifierItem",
                        "org.kde.StatusNotifierItem",
                    )
                    .await
                    {
                        if proxy.get_property::<String>("Id").await.ok().as_deref() == Some(id) {
                            return name.to_string();
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("expected tray service {id} for {pid}"))
}

async fn refresh(desktop: &Proxy<'_>) {
    desktop
        .call::<_, _, ()>("RefreshProviders", &())
        .await
        .unwrap();
}

async fn wait_view(desktop: &Proxy<'_>, predicate: impl Fn(&quota_pulse::ui::UiSnapshot) -> bool) {
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            let snapshot: String = desktop.get_property("Snapshot").await.unwrap();
            let view = serde_json::from_str(&snapshot).unwrap();
            if predicate(&view) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires an isolated D-Bus session; never run on the user's live application bus"]
async fn tray_cli_session_refresh_quit_and_single_instance() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("cli-session");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("_scenario.json"),
        json!({"mode": "login_success", "signed_in": false}).to_string(),
    )
    .unwrap();
    let cli = home.clone();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let config = temp.path().join("config.toml");
    fs::write(
        &config,
        "language = \"id\"\nrefresh_interval_seconds = 90\n",
    )
    .unwrap();
    let discovered = temp.path().join(".nvm/versions/node/v22.23.3/bin/codex");
    fs::create_dir_all(discovered.parent().unwrap()).unwrap();
    fs::copy(root.join("tests/fixtures/fake_codex.py"), &discovered).unwrap();
    fs::copy(
        root.join("tests/fixtures/rate_limits.json"),
        discovered.with_file_name("rate_limits.json"),
    )
    .unwrap();
    fs::set_permissions(&discovered, fs::Permissions::from_mode(0o755)).unwrap();
    let fake_bin = temp.path().join("bin");
    fs::create_dir(&fake_bin).unwrap();
    fs::write(fake_bin.join("xdg-open"), "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(fake_bin.join("xdg-open"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::copy(
        root.join("tests/fixtures/fake_systemctl.py"),
        fake_bin.join("systemctl"),
    )
    .unwrap();
    fs::set_permissions(
        fake_bin.join("systemctl"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    fs::write(temp.path().join("unit.state"), "enabled").unwrap();
    let mut child = ChildGuard(
        Command::new(env!("CARGO_BIN_EXE_quota-pulse"))
            .args(["--config", config.to_str().unwrap()])
            .env_remove("NVM_DIR")
            .env("HOME", temp.path())
            .env("CLAUDE_CONFIG_DIR", temp.path().join("claude"))
            .env("XDG_DATA_HOME", temp.path().join("data"))
            .env("QUOTA_PULSE_TEST_UNIT_DIR", temp.path())
            .env("CODEX_HOME", &cli)
            .env("CODEX_ACCESS_TOKEN", "synthetic-inherited-secret")
            .env("OPENAI_API_KEY", "synthetic-inherited-secret")
            .env("PATH", format!("{}:/usr/bin:/bin", fake_bin.display()))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let name = format!("org.kde.StatusNotifierItem-{}-1", child.0.id().unwrap());
    let bus = zbus::Connection::session().await.unwrap();
    let dbus = zbus::fdo::DBusProxy::new(&bus).await.unwrap();
    tokio::time::timeout(Duration::from_secs(6), async {
        while !dbus
            .name_has_owner(name.as_str().try_into().unwrap())
            .await
            .unwrap()
        {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    let desktop = zbus::proxy::Builder::<Proxy>::new(&bus)
        .destination("org.quotapulse.App")
        .unwrap()
        .path("/org/quotapulse/App")
        .unwrap()
        .interface("org.quotapulse.App")
        .unwrap()
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .unwrap();
    let neutral = Proxy::new(&bus, name.as_str(), "/MenuBar", "com.canonical.dbusmenu")
        .await
        .unwrap();
    wait_label(&neutral, "Buka Quota Pulse").await;
    assert_eq!(items(&neutral).await.len(), 2);
    assert!(
        desktop
            .call::<_, _, ()>("SetProviderTray", &("openai", true, "blue"))
            .await
            .is_err()
    );
    fs::write(home.join("auth.json"), "unchanged synthetic CLI session").unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.authenticated && view.limits.len() == 2 && !view.stale
    })
    .await;
    let name = tray_name(&bus, child.0.id().unwrap(), "quota-pulse-openai").await;
    let menu = Proxy::new(&bus, name.as_str(), "/MenuBar", "com.canonical.dbusmenu")
        .await
        .unwrap();
    let sni = zbus::proxy::Builder::<Proxy>::new(&bus)
        .destination(name.as_str())
        .unwrap()
        .path("/StatusNotifierItem")
        .unwrap()
        .interface("org.kde.StatusNotifierItem")
        .unwrap()
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .unwrap();
    wait_label(&menu, "5 jam: 83% tersisa").await;
    let title: String = sni.get_property("Title").await.unwrap();
    assert_eq!(title, "Quota Pulse · Codex · 5 jam: 83%");
    let pixmaps: Vec<(i32, i32, Vec<u8>)> = sni.get_property("IconPixmap").await.unwrap();
    assert_eq!(pixmaps.len(), 6);
    for ((width, height, data), size) in pixmaps.iter().zip([16, 22, 24, 32, 48, 64]) {
        assert_eq!((*width, *height), (size, size));
        assert_eq!(data.len(), (size * size * 4) as usize);
        assert_eq!(&data[..4], &[0, 0, 0, 0]);
        assert!(
            data.chunks_exact(4)
                .any(|pixel| pixel == [255, 255, 255, 255])
        );
    }
    let detected: String = desktop.get_property("CodexPath").await.unwrap();
    assert_eq!(detected, discovered.to_str().unwrap());
    let snapshot: String = desktop.get_property("Snapshot").await.unwrap();
    let view: quota_pulse::ui::UiSnapshot = serde_json::from_str(&snapshot).unwrap();
    assert_eq!(view.limits[0].remaining, 83.0);
    assert_eq!(view.resets_available, Some(3));
    let requests_before = fs::read(home.join("_requests.jsonl")).unwrap();
    let session_before = fs::read(home.join("auth.json")).unwrap();
    desktop
        .call::<_, _, ()>("SetAppearance", &("en", "dark"))
        .await
        .unwrap();
    wait_label(&menu, "5 hours: 83% remaining").await;
    assert!(item_id(&items(&menu).await, "Sign out").is_none());
    let english: String = desktop.get_property("Snapshot").await.unwrap();
    let english: quota_pulse::ui::UiSnapshot = serde_json::from_str(&english).unwrap();
    assert_eq!(english.language, quota_pulse::i18n::Language::En);
    assert_eq!(english.theme, quota_pulse::i18n::Theme::Dark);
    assert_eq!(english.limits[1].label, "Weekly");
    assert_eq!(english.limits[0].remaining, 83.0);
    assert_eq!(
        fs::read(home.join("_requests.jsonl")).unwrap(),
        requests_before
    );
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), session_before);
    let saved = fs::read(&config).unwrap();
    assert!(
        desktop
            .call::<_, _, ()>("SetAppearance", &("fr", "dark"))
            .await
            .is_err()
    );
    assert!(
        desktop
            .call::<_, _, ()>("SetAppearance", &("en", "system"))
            .await
            .is_err()
    );
    assert_eq!(fs::read(&config).unwrap(), saved);
    // An existing atomic-save temporary file forces a deterministic save failure.
    let blocked_save = temp
        .path()
        .join(format!(".quota-pulse-{}.tmp", child.0.id().unwrap()));
    fs::write(&blocked_save, "occupied").unwrap();
    assert!(
        desktop
            .call::<_, _, ()>("SetAppearance", &("id", "light"))
            .await
            .is_err()
    );
    assert_eq!(fs::read(&config).unwrap(), saved);
    let failed: String = desktop.get_property("Snapshot").await.unwrap();
    assert_eq!(
        serde_json::from_str::<quota_pulse::ui::UiSnapshot>(&failed)
            .unwrap()
            .language,
        quota_pulse::i18n::Language::En
    );
    let tray_before: String = desktop.get_property("TraySettings").await.unwrap();
    assert!(
        desktop
            .call::<_, _, ()>("SetProviderTray", &("openai", false, "blue"))
            .await
            .is_err()
    );
    assert_eq!(
        desktop
            .get_property::<String>("TraySettings")
            .await
            .unwrap(),
        tray_before
    );
    assert_eq!(fs::read(&config).unwrap(), saved);
    fs::remove_file(blocked_save).unwrap();
    desktop
        .call::<_, _, ()>("SetAppearance", &("id", "light"))
        .await
        .unwrap();
    wait_label(&menu, "5 jam: 83% tersisa").await;

    assert!(!snapshot.contains("synthetic-inherited-secret"));
    assert!(!snapshot.contains("auth.openai.com"));
    assert!(
        desktop
            .call::<_, _, ()>("Perform", &("unknown",))
            .await
            .is_err()
    );
    assert!(
        desktop
            .call::<_, _, ()>("Perform", &("login",))
            .await
            .is_err()
    );
    assert_eq!(
        fs::read_to_string(cli.join("auth.json")).unwrap(),
        "unchanged synthetic CLI session"
    );
    let menu_start = std::time::Instant::now();
    let _: bool = menu.call("AboutToShow", &(0i32,)).await.unwrap();
    assert!(menu_start.elapsed() < Duration::from_secs(1));

    for enabled in [false, true] {
        // Wait for the independent settings read; account requests may still be active.
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let state: String = desktop.get_property("Autostart").await.unwrap();
                let state: quota_pulse::autostart::Autostart =
                    serde_json::from_str(&state).unwrap();
                if state.enabled.is_some() && !state.busy {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        desktop
            .call::<_, _, ()>("SetAutostart", &(enabled,))
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let state: String = desktop.get_property("Autostart").await.unwrap();
                let state: quota_pulse::autostart::Autostart =
                    serde_json::from_str(&state).unwrap();
                if state.enabled == Some(enabled) && !state.busy {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap();
        assert!(child.0.try_wait().unwrap().is_none());
        assert!(home.join("auth.json").exists());
    }
    assert!(
        !fs::read_to_string(temp.path().join("unit.calls"))
            .unwrap()
            .contains("--now")
    );
    let green: Vec<(i32, i32, Vec<u8>)> = sni.get_property("IconPixmap").await.unwrap();
    desktop
        .call::<_, _, ()>("SetProviderTray", &("openai", true, "blue"))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if sni
                .get_property::<Vec<(i32, i32, Vec<u8>)>>("IconPixmap")
                .await
                .unwrap()
                != green
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap();
    let saved_palette = quota_pulse::config::Config::load(&config).unwrap();
    assert_eq!(
        saved_palette
            .tray_for(quota_pulse::model::ProviderId::OpenAi)
            .palette,
        quota_pulse::config::TrayPalette::Blue
    );
    for (provider, palette) in [("unknown", "blue"), ("openai", "pink")] {
        assert!(
            desktop
                .call::<_, _, ()>("SetProviderTray", &(provider, true, palette))
                .await
                .is_err()
        );
    }
    desktop
        .call::<_, _, ()>("SetProviderTray", &("openai", false, "blue"))
        .await
        .unwrap();
    let neutral_name = tray_name(&bus, child.0.id().unwrap(), "quota-pulse").await;
    assert_ne!(neutral_name, name);
    desktop
        .call::<_, _, ()>("SetProviderTray", &("openai", true, "blue"))
        .await
        .unwrap();
    tray_name(&bus, child.0.id().unwrap(), "quota-pulse-openai").await;
    let session_before = fs::read(home.join("auth.json")).unwrap();
    let previous_config = fs::read(&config).unwrap();
    assert!(
        desktop
            .call::<_, _, ()>("SetCodexPath", &("/missing/codex",))
            .await
            .is_err()
    );
    assert_eq!(fs::read(&config).unwrap(), previous_config);
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), session_before);
    assert_eq!(fs::read(&config).unwrap(), previous_config);
    let name = tray_name(&bus, child.0.id().unwrap(), "quota-pulse-openai").await;
    let menu = Proxy::new(&bus, name.as_str(), "/MenuBar", "com.canonical.dbusmenu")
        .await
        .unwrap();
    let session = fs::read(home.join("auth.json")).unwrap();
    desktop
        .call::<_, _, ()>("SetAppearance", &("en", "dark"))
        .await
        .unwrap();
    wait_label(&menu, "Quit Quota Pulse").await;
    click(&menu, "Quit Quota Pulse").await;
    assert!(
        tokio::time::timeout(Duration::from_secs(6), child.0.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), session);
    fs::write(
        home.join("_scenario.json"),
        json!({"signed_in": false}).to_string(),
    )
    .unwrap();
    let default_home = temp.path().join(".codex");
    fs::rename(&home, &default_home).unwrap();
    let home = default_home;
    child.0 = Command::new(env!("CARGO_BIN_EXE_quota-pulse"))
        .args(["--config", config.to_str().unwrap()])
        .env("HOME", temp.path())
        .env_remove("CODEX_HOME")
        .env("CLAUDE_CONFIG_DIR", temp.path().join("claude"))
        .env("XDG_DATA_HOME", temp.path().join("data"))
        .env("QUOTA_PULSE_TEST_UNIT_DIR", temp.path())
        .env("PATH", format!("{}:/usr/bin:/bin", fake_bin.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let name = tray_name(&bus, child.0.id().unwrap(), "quota-pulse-openai").await;
    tokio::time::timeout(Duration::from_secs(6), async {
        while !dbus
            .name_has_owner(name.as_str().try_into().unwrap())
            .await
            .unwrap()
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    let menu = Proxy::new(&bus, name.as_str(), "/MenuBar", "com.canonical.dbusmenu")
        .await
        .unwrap();
    wait_label(&menu, "5 hours: 83% remaining").await;
    let restarted: String = desktop.get_property("Snapshot").await.unwrap();
    let restarted: quota_pulse::ui::UiSnapshot = serde_json::from_str(&restarted).unwrap();
    assert_eq!(restarted.theme, quota_pulse::i18n::Theme::Dark);
    desktop
        .call::<_, _, ()>("SetAppearance", &("id", "light"))
        .await
        .unwrap();
    wait_label(&menu, "5 jam: 83% tersisa").await;
    assert_eq!(
        fs::read_to_string(home.join("_requests.jsonl"))
            .unwrap()
            .lines()
            .filter(
                |line| serde_json::from_str::<serde_json::Value>(line).unwrap()["method"]
                    == "account/login/start"
            )
            .count(),
        0
    );

    let second = tokio::time::timeout(
        Duration::from_secs(5),
        Command::new(env!("CARGO_BIN_EXE_quota-pulse"))
            .args(["--config", config.to_str().unwrap()])
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("second instance must fail promptly")
    .unwrap();
    assert!(!second.status.success());
    assert!(!String::from_utf8_lossy(&second.stdout).contains("synthetic-inherited-secret"));

    // Replace the CLI account while a request from the previous connection is in flight.
    let count: u64 = fs::read_to_string(home.join("_quota_count"))
        .unwrap()
        .parse()
        .unwrap();
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"delayed"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    tokio::time::timeout(Duration::from_secs(6), async {
        loop {
            if fs::read_to_string(home.join("_quota_count"))
                .unwrap()
                .parse::<u64>()
                .unwrap()
                > count
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    fs::write(
        home.join("_scenario.json"),
        json!({"email":"other@example.com"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.email.as_deref() == Some("other@example.com") && view.limits.len() == 2
    })
    .await;
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"network"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.status == "Jaringan atau layanan Codex tidak tersedia"
    })
    .await;
    assert_eq!(fs::read(home.join("auth.json")).unwrap(), session);
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"expired"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.has_error && !view.authenticated && view.status.contains("codex login")
    })
    .await;
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"normal"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.authenticated && view.limits.len() == 2
    })
    .await;
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"crash"}).to_string(),
    )
    .unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        view.status == "Koneksi Codex terputus; mencoba menyambung kembali"
    })
    .await;
    fs::write(
        home.join("_scenario.json"),
        json!({"mode":"normal"}).to_string(),
    )
    .unwrap();
    wait_view(&desktop, |view| {
        view.authenticated && view.limits.len() == 2
    })
    .await;
    for action in ["login", "logout", "cancel_login", "reopen_login"] {
        assert!(
            desktop
                .call::<_, _, ()>("PerformProvider", &("openai", action))
                .await
                .is_err()
        );
    }
    // An external CLI logout is reflected after refresh; no app action removes credentials.
    fs::remove_file(home.join("auth.json")).unwrap();
    refresh(&desktop).await;
    wait_view(&desktop, |view| {
        !view.authenticated
            && view.email.is_none()
            && view.limits.is_empty()
            && view.status.contains("codex login")
    })
    .await;
    let requests = fs::read_to_string(home.join("_requests.jsonl")).unwrap();
    assert!(!requests.contains("account/login/") && !requests.contains("account/logout"));
    let name = tray_name(&bus, child.0.id().unwrap(), "quota-pulse").await;
    let menu = Proxy::new(&bus, name.as_str(), "/MenuBar", "com.canonical.dbusmenu")
        .await
        .unwrap();
    wait_label(&menu, "Buka Quota Pulse").await;
    click(&menu, "Tutup Quota Pulse").await;
    assert!(
        tokio::time::timeout(Duration::from_secs(6), child.0.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert!(home.join("_stopped").exists());
}
