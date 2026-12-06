use quota_pulse::{
    app,
    config::{self, Config},
};
use std::process::ExitCode;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    // Keep third-party logs off by default; raw Codex stderr is never forwarded.
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "quota_pulse=info".into()),
        )
        .with_target(false)
        .init();
    match start().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn start() -> Result<(), String> {
    let mut open = false;
    let mut args = std::env::args().skip(1);
    let mut path = config::config_path().map_err(|_| "Lokasi konfigurasi tidak tersedia")?;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("Quota Pulse {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "Quota Pulse — monitor kuota Codex, Claude Code, dan Antigravity\n\nPenggunaan: quota-pulse [--config FILE]\n\nLogin provider melalui CLI masing-masing, lalu segarkan aplikasi.\n--config FILE  Gunakan konfigurasi TOML\n--open         Buka panel dan mulai layanan tanpa mengubah autostart\n--version      Tampilkan versi"
                );
                return Ok(());
            }
            "--open" => open = true,
            "--config" => path = args.next().ok_or("--config memerlukan lokasi file")?.into(),
            _ => return Err("Argumen tidak dikenal; gunakan --help".into()),
        }
    }
    if open {
        return quota_pulse::desktop::open().await;
    }
    let config = Config::load(&path)?;
    let home = config::codex_home().map_err(|_| "Lokasi data aplikasi tidak tersedia")?;
    tracing::info!("Memulai Quota Pulse");
    app::run_with_config(config, home, path).await
}
