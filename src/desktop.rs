//! Desktop entry activation and one-time migration from our local installer.
use crate::config::{self, Config};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

async fn systemctl(args: &[&str]) -> Result<String, String> {
    let output = tokio::time::timeout(
        Duration::from_secs(20),
        tokio::process::Command::new("systemctl")
            .arg("--user")
            .args(args)
            .kill_on_drop(true)
            .stderr(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| "Systemd tidak merespons")?
    .map_err(|_| "Systemd tidak tersedia")?;
    if !output.status.success() {
        return Err(
            "Layanan Quota Pulse tidak dapat diperbarui; periksa journalctl --user -u quota-pulse"
                .into(),
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn unquote(text: &str) -> Result<String, String> {
    let mut output = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some(c @ ('\\' | '"')) => output.push(c),
                _ => return Err("Format unit lokal tidak dikenali".into()),
            },
            '%' => {
                if chars.next() == Some('%') {
                    output.push('%');
                } else {
                    return Err("Format unit lokal tidak dikenali".into());
                }
            }
            c => output.push(c),
        }
    }
    Ok(output)
}

/// Accept only the exact template written by packaging/install.sh.
fn local_settings(text: &str) -> Result<(Option<PathBuf>, String), String> {
    let mut normalized = String::new();
    let mut path = None;
    let mut runtime = None;
    for line in text.lines() {
        if let Some(args) = line.strip_prefix("ExecStart=\"%h/.local/bin/quota-pulse\"") {
            if !args.is_empty() {
                let value = args
                    .strip_prefix(" --config \"")
                    .and_then(|s| s.strip_suffix('"'))
                    .ok_or("Format unit lokal tidak dikenali")?;
                path = Some(PathBuf::from(unquote(value)?));
            }
            normalized.push_str("ExecStart=\"%h/.local/bin/quota-pulse\"\n");
        } else if let Some(value) = line
            .strip_prefix("Environment=\"PATH=")
            .and_then(|s| s.strip_suffix('"'))
        {
            runtime = Some(unquote(value)?);
            normalized.push_str("Environment=\"PATH=@RUNTIME_PATH@\"\n");
        } else {
            normalized.push_str(line);
            normalized.push('\n');
        }
    }
    if normalized.trim() != include_str!("../packaging/quota-pulse.service.in").trim() {
        return Err("Unit quota-pulse.service kustom ditemukan. Cadangkan dan pindahkan unit di ~/.config/systemd/user sebelum membuka paket RPM.".into());
    }
    Ok((path, runtime.ok_or("PATH unit lokal tidak tersedia")?))
}

async fn migrate() -> Result<(), String> {
    if !Path::new("/usr/lib/systemd/user/quota-pulse.service").exists() {
        return Ok(());
    }
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("HOME tidak tersedia")?);
    let unit_dir = home.join(".config/systemd/user");
    let unit = unit_dir.join("quota-pulse.service");
    if !unit.exists() && !unit.is_symlink() {
        return Ok(());
    }
    if unit.is_symlink() || unit_dir.join("quota-pulse.service.d").exists() {
        return Err("Unit Quota Pulse kustom ditemukan. Cadangkan dan pindahkan unit/override lokal sebelum memakai paket RPM.".into());
    }
    let text = fs::read_to_string(&unit).map_err(|_| "Unit lokal tidak dapat dibaca")?;
    let (old_config, runtime) = local_settings(&text)?;
    let config_path = old_config
        .unwrap_or(config::config_path().map_err(|_| "Lokasi konfigurasi tidak tersedia")?);
    let mut config = Config::load(&config_path)?;
    if config.codex_path == Path::new("codex") {
        if let Some(executable) = std::env::split_paths(&runtime)
            .map(|p| p.join("codex"))
            .find(|p| config::validate_executable(p).is_ok())
        {
            config.codex_path = executable;
            config.save(&config_path)?;
        }
    }
    let enabled = match systemctl(&[
        "show",
        "quota-pulse.service",
        "--property=UnitFileState",
        "--value",
    ])
    .await?
    .as_str()
    {
        "enabled" => true,
        "disabled" => false,
        _ => return Err("Status autostart lokal tidak dikenali; migrasi dibatalkan".into()),
    };
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Waktu sistem tidak valid")?
        .as_nanos();
    let backup = config::xdg_path("XDG_STATE_HOME", ".local/state")
        .map_err(|_| "Lokasi cadangan tidak tersedia")?
        .join(format!("migration-{timestamp}"));
    fs::create_dir_all(&backup).map_err(|_| "Cadangan migrasi tidak dapat dibuat")?;
    fs::write(
        backup.join("autostart.txt"),
        if enabled { "enabled\n" } else { "disabled\n" },
    )
    .map_err(|_| "Status migrasi tidak dapat dicadangkan")?;
    // Copy first; failed systemd operations leave a recoverable local installation.
    fs::copy(&unit, backup.join("quota-pulse.service"))
        .map_err(|_| "Unit tidak dapat dicadangkan")?;
    for name in ["quota-pulse", "quota-pulse-panel"] {
        let binary = home.join(".local/bin").join(name);
        if binary.exists() {
            fs::copy(&binary, backup.join(name))
                .map_err(|_| "Executable lokal tidak dapat dicadangkan")?;
        }
    }
    systemctl(&["stop", "quota-pulse.service"]).await?;
    if let Err(error) = systemctl(&["disable", "quota-pulse.service"]).await {
        let _ = systemctl(&["start", "quota-pulse.service"]).await;
        return Err(error);
    }
    if fs::remove_file(&unit).is_err() {
        if enabled {
            let _ = systemctl(&["enable", "quota-pulse.service"]).await;
        }
        let _ = systemctl(&["start", "quota-pulse.service"]).await;
        return Err("Unit lokal tidak dapat dipindahkan".into());
    }
    let migration = async {
        // Retain a custom --config without retaining the old executable or PATH.
        let default = config::config_path().map_err(|_| "Lokasi konfigurasi tidak tersedia")?;
        if config_path != default {
            let dir = unit_dir.join("quota-pulse.service.d");
            fs::create_dir_all(&dir).map_err(|_| "Override konfigurasi tidak dapat dibuat")?;
            let value = config_path
                .to_str()
                .ok_or("Lokasi konfigurasi tidak valid")?
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('%', "%%");
            fs::write(
                dir.join("10-config.conf"),
                format!(
                    "[Service]\nExecStart=\nExecStart=/usr/bin/quota-pulse --config \"{value}\"\n"
                ),
            )
            .map_err(|_| "Override konfigurasi tidak dapat disimpan")?;
        }
        systemctl(&["daemon-reload"]).await?;
        if enabled {
            systemctl(&["enable", "quota-pulse.service"]).await?;
        }
        systemctl(&["start", "quota-pulse.service"]).await?;
        Ok::<(), String>(())
    }
    .await;
    if migration.is_err() {
        let _ = fs::remove_file(unit_dir.join("quota-pulse.service.d/10-config.conf"));
        let _ = fs::remove_dir(unit_dir.join("quota-pulse.service.d"));
        let _ = fs::copy(backup.join("quota-pulse.service"), &unit);
        let _ = systemctl(&["daemon-reload"]).await;
        if enabled {
            let _ = systemctl(&["enable", "quota-pulse.service"]).await;
        }
        let _ = systemctl(&["start", "quota-pulse.service"]).await;
        return migration;
    }
    for name in ["quota-pulse", "quota-pulse-panel"] {
        let _ = fs::remove_file(home.join(".local/bin").join(name));
    }
    tracing::info!("Instalasi lokal dicadangkan ke {}", backup.display());
    Ok(())
}

pub async fn open() -> Result<(), String> {
    let setup = async {
        migrate().await?;
        systemctl(&["start", "quota-pulse.service"]).await?;
        let bus = zbus::Connection::session().await.map_err(|_| "D-Bus sesi tidak tersedia")?;
        let proxy = zbus::fdo::DBusProxy::new(&bus).await.map_err(|_| "D-Bus sesi tidak tersedia")?;
        for _ in 0..100 {
            if proxy.name_has_owner("org.quotapulse.App".try_into().unwrap()).await.unwrap_or(false) { return Ok(()); }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Err::<(), String>("Layanan belum siap. Periksa journalctl --user -u quota-pulse, lalu buka kembali aplikasi.".into())
    }.await;
    let panel = std::env::current_exe()
        .map_err(|_| "Lokasi aplikasi tidak tersedia")?
        .with_file_name("quota-pulse-panel");
    let panel = if Path::new("/usr/lib/systemd/user/quota-pulse.service").exists() {
        PathBuf::from("/usr/bin/quota-pulse-panel")
    } else {
        panel
    };
    let mut command = tokio::process::Command::new(panel);
    if let Err(error) = &setup {
        command.arg("--setup-error").arg(error);
    }
    let status = command
        .status()
        .await
        .map_err(|_| "Panel tidak dapat dibuka")?;
    setup?;
    if status.success() {
        Ok(())
    } else {
        Err("Panel Quota Pulse gagal dibuka".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognizes_only_our_installer_and_unescapes_paths() {
        let template = include_str!("../packaging/quota-pulse.service.in");
        let text = template.replace("@RUNTIME_PATH@", "/home/test/.nvm/bin:/usr/bin")
            .replace("ExecStart=\"%h/.local/bin/quota-pulse\"", "ExecStart=\"%h/.local/bin/quota-pulse\" --config \"/tmp/space %% name/config.toml\"");
        let (path, runtime) = local_settings(&text).unwrap();
        assert_eq!(path.unwrap(), Path::new("/tmp/space % name/config.toml"));
        assert!(runtime.contains(".nvm"));
        assert!(local_settings(&text.replace("RestartSec=3", "RestartSec=9")).is_err());
        assert!(
            local_settings(&text.replace("/quota-pulse\" --config", "/other\" --config")).is_err()
        );
    }
}
