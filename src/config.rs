use crate::model::ProviderId;
use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub selected_provider: ProviderId,
    pub tray: Vec<ProviderTrayConfig>,
    pub language: crate::i18n::Language,
    pub theme: crate::i18n::Theme,
    pub refresh_interval_seconds: u64,
    pub warning_threshold: f64,
    pub critical_threshold: f64,
    pub codex_path: PathBuf,
    pub accounts: Vec<AccountConfig>,
}

pub const MAX_TRAY_PROVIDERS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TrayPalette {
    Green,
    Blue,
    Purple,
}

impl TrayPalette {
    pub fn colors(self) -> [[u8; 3]; 4] {
        match self {
            Self::Green => [
                [90, 215, 150],
                [245, 205, 65],
                [250, 145, 45],
                [250, 90, 100],
            ],
            Self::Blue => [
                [96, 165, 250],
                [167, 139, 250],
                [245, 158, 11],
                [239, 68, 68],
            ],
            Self::Purple => [
                [192, 132, 252],
                [232, 121, 249],
                [251, 146, 60],
                [244, 63, 94],
            ],
        }
    }
    pub fn color(self, remaining: f64) -> [u8; 4] {
        let index = if remaining > 70.0 {
            0
        } else if remaining >= 30.0 {
            1
        } else if remaining >= 5.0 {
            2
        } else {
            3
        };
        let [r, g, b] = self.colors()[index];
        [255, r, g, b]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderTrayConfig {
    pub provider: ProviderId,
    pub enabled: bool,
    pub palette: TrayPalette,
}

impl ProviderTrayConfig {
    pub fn default_for(provider: ProviderId) -> Self {
        Self {
            provider,
            enabled: true,
            palette: match provider {
                ProviderId::OpenAi => TrayPalette::Green,
                ProviderId::Anthropic => TrayPalette::Purple,
                ProviderId::Antigravity => TrayPalette::Blue,
            },
        }
    }
}

pub fn validate_tray(settings: &[ProviderTrayConfig]) -> Result<(), String> {
    if settings.iter().filter(|s| s.enabled).count() > MAX_TRAY_PROVIDERS {
        return Err("Maksimal 3 provider dapat ditampilkan di tray".into());
    }
    for (index, setting) in settings.iter().enumerate() {
        if settings[..index]
            .iter()
            .any(|s| s.provider == setting.provider)
        {
            return Err("Pengaturan tray provider harus unik".into());
        }
    }
    Ok(())
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AccountConfig {
    pub id: String,
    pub provider: ProviderId,
    #[serde(default = "default_name")]
    pub display_name: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
}

fn default_name() -> String {
    "OpenAI · Codex".into()
}
fn enabled() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            selected_provider: ProviderId::OpenAi,
            tray: vec![],
            language: Default::default(),
            theme: Default::default(),
            refresh_interval_seconds: 90,
            warning_threshold: 50.0,
            critical_threshold: 20.0,
            codex_path: "codex".into(),
            accounts: vec![
                AccountConfig {
                    id: "openai-default".into(),
                    provider: ProviderId::OpenAi,
                    display_name: default_name(),
                    enabled: true,
                },
                AccountConfig {
                    id: "anthropic-default".into(),
                    provider: ProviderId::Anthropic,
                    display_name: "Anthropic · Claude Code".into(),
                    enabled: true,
                },
                AccountConfig {
                    id: "antigravity-default".into(),
                    provider: ProviderId::Antigravity,
                    display_name: "Google · Antigravity".into(),
                    enabled: true,
                },
            ],
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Self, String> {
        // TOML errors may include arbitrary config values. Never echo them into logs/UI.
        let mut value: Self = toml::from_str(text)
            .map_err(|_| "Konfigurasi TOML tidak valid atau provider belum didukung".to_string())?;
        if !value
            .accounts
            .iter()
            .any(|a| a.provider == ProviderId::Anthropic)
        {
            value.accounts.push(AccountConfig {
                id: "anthropic-default".into(),
                provider: ProviderId::Anthropic,
                display_name: "Anthropic · Claude Code".into(),
                enabled: true,
            });
        }
        if !value
            .accounts
            .iter()
            .any(|a| a.provider == ProviderId::Antigravity)
        {
            value.accounts.push(AccountConfig {
                id: "antigravity-default".into(),
                provider: ProviderId::Antigravity,
                display_name: "Google · Antigravity".into(),
                enabled: true,
            });
        }
        value.validate()?;
        Ok(value)
    }

    pub fn tray_for(&self, provider: ProviderId) -> ProviderTrayConfig {
        self.tray
            .iter()
            .find(|s| s.provider == provider)
            .cloned()
            .unwrap_or_else(|| ProviderTrayConfig::default_for(provider))
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_tray(&self.tray)?;
        if !(10..=86400).contains(&self.refresh_interval_seconds) {
            return Err("Interval refresh harus antara 10 dan 86400 detik".into());
        }
        if !self.warning_threshold.is_finite()
            || !self.critical_threshold.is_finite()
            || !(0.0..=100.0).contains(&self.warning_threshold)
            || self.critical_threshold < 0.0
            || self.critical_threshold > self.warning_threshold
        {
            return Err("Ambang harus memenuhi 0 ≤ kritis ≤ peringatan ≤ 100".into());
        }
        if [
            ProviderId::OpenAi,
            ProviderId::Anthropic,
            ProviderId::Antigravity,
        ]
        .iter()
        .any(|provider| {
            self.accounts
                .iter()
                .filter(|a| a.enabled && a.provider == *provider)
                .count()
                > 1
        }) {
            return Err("Mendukung satu akun aktif per provider".into());
        }
        if self.codex_path.as_os_str().is_empty()
            || self.accounts.iter().any(|a| a.id.trim().is_empty())
        {
            return Err("Identitas akun dan lokasi Codex tidak boleh kosong".into());
        }
        let mut ids = std::collections::HashSet::new();
        if self.accounts.iter().any(|a| !ids.insert(&a.id)) {
            return Err("Identitas akun harus unik".into());
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(_) => Err("Konfigurasi tidak dapat dibaca".into()),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        self.validate()?;
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(|_| "Direktori konfigurasi tidak dapat dibuat")?;
        let temporary = parent.join(format!(".quota-pulse-{}.tmp", std::process::id()));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)
            .map_err(|_| "Konfigurasi tidak dapat disimpan")?;
        let result = (|| {
            let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&temporary, path)?;
            fs::File::open(parent)?.sync_all()
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map_err(|_| "Konfigurasi tidak dapat disimpan".into())
    }

    pub fn active_account(&self) -> Option<&AccountConfig> {
        self.accounts
            .iter()
            .find(|account| account.enabled && account.provider == self.selected_provider)
    }
}

pub fn xdg_path(variable: &str, fallback: &str) -> io::Result<PathBuf> {
    if let Some(path) = env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(path.join("quota-pulse"));
    }
    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME tidak tersedia"))?;
    Ok(PathBuf::from(home).join(fallback).join("quota-pulse"))
}

pub fn config_path() -> io::Result<PathBuf> {
    Ok(xdg_path("XDG_CONFIG_HOME", ".config")?.join("config.toml"))
}

pub fn codex_home() -> io::Result<PathBuf> {
    if let Some(home) = env::var_os("CODEX_HOME").filter(|home| !home.is_empty()) {
        return Ok(PathBuf::from(home));
    }
    let home = env::var_os("HOME").ok_or_else(|| io::Error::other("HOME tidak tersedia"))?;
    Ok(PathBuf::from(home).join(".codex"))
}

pub fn secure_home(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(io::Error::other("Direktori sesi tidak aman"));
    }
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    secure_credentials(path)
}

pub fn secure_credentials(home: &Path) -> io::Result<()> {
    let path = home.join("auth.json");
    match fs::symlink_metadata(&path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() => {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        }
        Ok(_) => Err(io::Error::other("File sesi tidak aman")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Keep the selected symlink path: npm's Codex wrapper needs the sibling Node binary.
pub fn validate_executable(path: &Path) -> Result<(), String> {
    let valid = path.is_absolute()
        && fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if valid {
        Ok(())
    } else {
        Err("Pilih executable Codex yang dapat dijalankan".into())
    }
}

/// Resolve the CLI without loading shell profiles.
pub fn find_codex(configured: &Path) -> Option<PathBuf> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let nvm = env::var_os("NVM_DIR")
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".nvm")));
    let mut paths = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect::<Vec<_>>();
    paths.extend(["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
    find_codex_in(configured, home.as_deref(), &paths, nvm.as_deref())
}

pub fn find_agy() -> Option<PathBuf> {
    find_cli("agy")
}

pub fn find_claude() -> Option<PathBuf> {
    find_cli("claude")
}

fn find_cli(name: &str) -> Option<PathBuf> {
    let paths = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .chain(["/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from))
        .collect::<Vec<_>>();
    let home = env::var_os("HOME").map(PathBuf::from);
    find_cli_in(name, &paths, home.as_deref())
}

fn find_cli_in(name: &str, paths: &[PathBuf], home: Option<&Path>) -> Option<PathBuf> {
    paths
        .iter()
        .filter(|path| path.is_absolute())
        .map(|path| path.join(name))
        .chain(home.map(|path| path.join(".local/bin").join(name)))
        .find(|path| validate_executable(path).is_ok())
}

fn find_codex_in(
    configured: &Path,
    home: Option<&Path>,
    paths: &[PathBuf],
    nvm: Option<&Path>,
) -> Option<PathBuf> {
    let usable = |path: &Path| validate_executable(path).is_ok();
    if configured.is_absolute() && usable(configured) {
        return Some(configured.to_path_buf());
    }
    if configured.is_relative() && configured.components().count() > 1 {
        if let Ok(cwd) = env::current_dir() {
            let path = cwd.join(configured);
            if usable(&path) {
                return Some(path);
            }
        }
    }
    for directory in paths.iter().filter(|p| p.is_absolute()) {
        let path = directory.join(if configured.components().count() == 1 {
            configured
        } else {
            Path::new("codex")
        });
        if usable(&path) {
            return Some(path);
        }
    }
    if let Some(home) = home {
        for directory in [
            ".local/bin",
            ".npm-global/bin",
            ".npm/bin",
            ".local/share/pnpm",
            ".volta/bin",
        ] {
            let path = home.join(directory).join("codex");
            if usable(&path) {
                return Some(path);
            }
        }
    }
    // Only inspect NVM's version directories, never recursively scan the user's home.
    let mut versions = nvm
        .and_then(|root| fs::read_dir(root.join("versions/node")).ok())?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let parts = name
                .to_str()?
                .strip_prefix('v')?
                .split('.')
                .map(str::parse::<u64>)
                .collect::<Result<Vec<_>, _>>()
                .ok()?;
            let version: [u64; 3] = parts.try_into().ok()?;
            Some((version, entry.path().join("bin/codex")))
        })
        .collect::<Vec<_>>();
    versions.sort_by_key(|a| std::cmp::Reverse(a.0));
    versions
        .into_iter()
        .map(|(_, path)| path)
        .find(|path| usable(path))
}

#[cfg(test)]
mod discovery_tests {
    use super::*;
    #[test]
    fn detects_path_user_installs_and_latest_nvm_without_resolving_symlinks() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let nvm = home.join("custom-nvm");
        let executable = |path: &Path| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "#!/bin/sh\nexit 0\n").unwrap();
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        };
        let old = nvm.join("versions/node/v9.11.0/bin/codex");
        let latest = nvm.join("versions/node/v22.23.3/bin/codex");
        let invalid = nvm.join("versions/node/v24.0.0/bin/codex");
        executable(&old);
        executable(&latest);
        executable(&invalid);
        fs::set_permissions(&invalid, fs::Permissions::from_mode(0o644)).unwrap();
        let target = home.join("codex-wrapper.js");
        fs::rename(&latest, &target).unwrap();
        symlink(&target, &latest).unwrap();
        let search = |configured: &Path, paths: &[PathBuf]| {
            find_codex_in(configured, Some(home), paths, Some(&nvm))
        };
        // An isolated PATH represents systemd's environment, without Node/NVM entries.
        assert_eq!(search(Path::new("codex"), &[]), Some(latest.clone()));
        assert_eq!(
            search(&home.join("removed/bin/codex"), &[]),
            Some(latest.clone())
        );
        assert_eq!(search(&old, &[]), Some(old.clone()));
        assert_eq!(
            search(Path::new("codex"), &[old.parent().unwrap().into()]),
            Some(old)
        );
        let local = home.join(".local/bin/codex");
        executable(&local);
        assert_eq!(search(Path::new("codex"), &[]), Some(local.clone()));
        fs::remove_file(local).unwrap();
        fs::remove_dir_all(&nvm).unwrap();
        assert_eq!(search(Path::new("codex"), &[]), None);
    }

    #[test]
    fn detects_agy_in_path_or_the_user_local_bin() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path();
        let agy = home.join(".local/bin/agy");
        fs::create_dir_all(agy.parent().unwrap()).unwrap();
        fs::write(&agy, "#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&agy, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_cli_in("agy", &[], Some(home)), Some(agy));
    }
}
