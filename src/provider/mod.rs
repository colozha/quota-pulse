pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod rpc;

use crate::model::{AccountInfo, LoginChallenge, UsageSnapshot};
use std::future::Future;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("Sesi Claude tidak tersedia atau berakhir; jalankan claude auth login lalu segarkan")]
    ClaudeAuth,
    #[error("Layanan Claude tidak tersedia; coba segarkan kembali")]
    ClaudeUnavailable,
    #[error("Respons kuota Claude tidak valid")]
    ClaudeProtocol,
    #[error("Data kuota Claude belum tersedia")]
    ClaudeNoQuota,
    #[error("Batas request Claude tercapai; tunggu sebelum menyegarkan")]
    ClaudeRateLimited,
    #[error("Antigravity CLI tidak ditemukan; instal agy lalu segarkan")]
    AntigravityMissingCli,
    #[error("Kuota Antigravity tidak tersedia; periksa sesi Antigravity CLI lalu coba segarkan")]
    AntigravityUnavailable,
    #[error("Respons kuota Antigravity tidak valid")]
    AntigravityProtocol,
    #[error("Data kuota Antigravity belum tersedia")]
    AntigravityNoQuota,
    #[error("Codex CLI tidak ditemukan; instal Codex CLI lalu segarkan")]
    MissingCli,
    #[error("Proses Codex tidak dapat dimulai")]
    Spawn,
    #[error("Koneksi Codex terputus; mencoba menyambung kembali")]
    Transport,
    #[error("Respons Codex tidak valid")]
    Protocol,
    #[error("Permintaan Codex melewati batas waktu")]
    Timeout,
    #[error("Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan")]
    AuthRequired,
    #[error("Kuota ini memerlukan akun ChatGPT, bukan API key")]
    UnsupportedAuth,
    #[error("Versi Codex belum mendukung fitur ini; perbarui Codex CLI")]
    Incompatible,
    #[error("Data kuota Codex belum tersedia untuk akun ini")]
    NoQuota,
    #[error("Jaringan atau layanan Codex tidak tersedia")]
    Unavailable,
    #[error("Penyimpanan sesi tidak aman atau tidak dapat diakses")]
    Credentials,
    #[error("Login browser gagal; coba masuk kembali")]
    Login,
    #[error("Browser tidak dapat dibuka; periksa instalasi xdg-open")]
    Browser,
    #[error("Permintaan Codex gagal (kode {0})")]
    Rpc(i64),
}

impl Error {
    pub fn terminal(&self) -> bool {
        matches!(self, Self::Transport | Self::Protocol)
    }
}

pub struct UsageUpdate {
    pub snapshot: UsageSnapshot,
    pub sequence: u64,
}

// Providers borrow their CLI sessions; the application does not manage login.
pub trait UsageProvider: Send + Sync {
    fn auth_status(&self) -> impl Future<Output = Result<Option<AccountInfo>>> + Send;
    fn begin_login(&self) -> impl Future<Output = Result<LoginChallenge>> + Send;
    fn cancel_login(&self, id: &str) -> impl Future<Output = Result<()>> + Send;
    fn logout(&self) -> impl Future<Output = Result<()>> + Send;
    fn get_usage(&self) -> impl Future<Output = Result<UsageUpdate>> + Send;
    fn stop(&self) -> impl Future<Output = ()> + Send;
}

pub enum Provider {
    Codex(Box<codex::CodexProvider>),
    Claude(claude::ClaudeProvider),
    Antigravity(antigravity::AntigravityProvider),
}
impl Provider {
    pub async fn auth_status(&self) -> Result<Option<AccountInfo>> {
        match self {
            Self::Codex(p) => p.auth_status().await,
            Self::Claude(p) => p.auth_status().await,
            Self::Antigravity(p) => p.auth_status().await,
        }
    }
    pub async fn get_usage(&self) -> Result<UsageUpdate> {
        match self {
            Self::Codex(p) => p.get_usage().await,
            Self::Claude(p) => p.get_usage().await,
            Self::Antigravity(p) => p.get_usage().await,
        }
    }
    pub async fn begin_login(&self) -> Result<LoginChallenge> {
        match self {
            Self::Codex(p) => p.begin_login().await,
            Self::Claude(_) => Err(Error::ClaudeAuth),
            Self::Antigravity(_) => Err(Error::AntigravityUnavailable),
        }
    }
    pub async fn cancel_login(&self, id: &str) -> Result<()> {
        match self {
            Self::Codex(p) => p.cancel_login(id).await,
            Self::Claude(_) => Ok(()),
            Self::Antigravity(_) => Ok(()),
        }
    }
    pub async fn logout(&self) -> Result<()> {
        match self {
            Self::Codex(p) => p.logout().await,
            Self::Claude(_) => Err(Error::ClaudeAuth),
            Self::Antigravity(_) => Err(Error::AntigravityUnavailable),
        }
    }
    pub async fn stop(&self) {
        if let Self::Codex(p) = self {
            p.stop().await;
        }
    }
    pub fn clear_cache(&self) {
        if let Self::Codex(p) = self {
            p.clear_cache();
        }
    }
    pub fn apply_update(
        &self,
        value: &serde_json::Value,
        sequence: u64,
    ) -> Result<Option<UsageUpdate>> {
        match self {
            Self::Codex(p) => p.apply_update(value, sequence),
            Self::Claude(_) | Self::Antigravity(_) => Ok(None),
        }
    }
}
