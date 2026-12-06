//! Shared display strings. Indonesian literals are stable message keys, never provider data.
use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Id,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

pub fn tr(language: Language, key: &str) -> &str {
    let (id, en) = match key {
        "Tampilkan di tray" => ("Tampilkan di tray", "Show in tray"),
        "Skema warna" => ("Skema warna", "Color scheme"),
        "Hijau" => ("Hijau", "Green"),
        "Biru" => ("Biru", "Blue"),
        "Ungu" => ("Ungu", "Purple"),
        "Warna kuota: tinggi, sedang, rendah, hampir habis" => (
            "Warna kuota: tinggi, sedang, rendah, hampir habis",
            "Quota colors: high, medium, low, nearly depleted",
        ),
        "Menyimpan pengaturan tray…" => ("Menyimpan pengaturan tray…", "Saving tray settings…"),
        "Maksimal 3 provider dapat ditampilkan di tray" => (
            "Maksimal 3 provider dapat ditampilkan di tray",
            "A maximum of 3 providers can be shown in the tray",
        ),
        "Provider tray" => ("Provider tray", "Tray provider"),
        "Belum ada provider yang terhubung. Login lewat CLI lalu segarkan." => (
            "Belum ada provider yang terhubung. Login lewat CLI lalu segarkan.",
            "No connected providers. Sign in through the CLI, then refresh.",
        ),
        "Claude Code memakai sesi CLI. Jalankan claude auth login lalu segarkan." => (
            "Claude Code memakai sesi CLI. Jalankan claude auth login lalu segarkan.",
            "Claude Code uses the CLI session. Run claude auth login, then refresh.",
        ),
        "Antigravity memakai sesi CLI. Masuk melalui Antigravity CLI lalu segarkan." => (
            "Antigravity memakai sesi CLI. Masuk melalui Antigravity CLI lalu segarkan.",
            "Antigravity uses the CLI session. Sign in through the CLI, then refresh.",
        ),
        "Masuk melalui Antigravity CLI, lalu segarkan" => (
            "Masuk melalui Antigravity CLI, lalu segarkan",
            "Sign in through the Antigravity CLI, then refresh",
        ),
        "Antigravity CLI tidak ditemukan; instal agy lalu segarkan" => (
            "Antigravity CLI tidak ditemukan; instal agy lalu segarkan",
            "Antigravity CLI not found; install agy, then refresh",
        ),
        "Kuota Antigravity tidak tersedia; periksa sesi Antigravity CLI lalu coba segarkan" => (
            "Kuota Antigravity tidak tersedia; periksa sesi Antigravity CLI lalu coba segarkan",
            "Antigravity quota unavailable; check your CLI session and try refreshing",
        ),
        "Respons kuota Antigravity tidak valid" => (
            "Respons kuota Antigravity tidak valid",
            "Invalid Antigravity quota response",
        ),
        "Data kuota Antigravity belum tersedia" => (
            "Data kuota Antigravity belum tersedia",
            "Antigravity quota data is not available",
        ),
        "Menyambungkan ke Antigravity…" => (
            "Menyambungkan ke Antigravity…",
            "Connecting to Antigravity…",
        ),
        "Menyambungkan ke Claude…" => ("Menyambungkan ke Claude…", "Connecting to Claude…"),
        "Sesi Claude tidak tersedia atau berakhir; jalankan claude auth login lalu segarkan" => (
            "Sesi Claude tidak tersedia atau berakhir; jalankan claude auth login lalu segarkan",
            "Claude session missing or expired; run claude auth login, then refresh",
        ),
        "Layanan Claude tidak tersedia; coba segarkan kembali" => (
            "Layanan Claude tidak tersedia; coba segarkan kembali",
            "Claude service unavailable; try refreshing again",
        ),
        "Respons kuota Claude tidak valid" => (
            "Respons kuota Claude tidak valid",
            "Invalid Claude quota response",
        ),
        "Data kuota Claude belum tersedia" => (
            "Data kuota Claude belum tersedia",
            "Claude quota data is not available",
        ),
        "Batas request Claude tercapai; tunggu sebelum menyegarkan" => (
            "Batas request Claude tercapai; tunggu sebelum menyegarkan",
            "Claude request limit reached; wait before refreshing",
        ),
        "Menyimpan provider…" => ("Menyimpan provider…", "Saving provider…"),
        "Provider tray tidak dapat disimpan. Coba kembali." => (
            "Provider tray tidak dapat disimpan. Coba kembali.",
            "Could not save tray provider. Try again.",
        ),
        "Bahasa" | "Language" => ("Bahasa", "Language"),
        "Tema" | "Theme" => ("Tema", "Theme"),
        "Terang" | "Light" => ("Terang", "Light"),
        "Gelap" | "Dark" => ("Gelap", "Dark"),
        "Menyambungkan ke Codex…" | "Connecting to Codex…" => {
            ("Menyambungkan ke Codex…", "Connecting to Codex…")
        }
        "Belum masuk dengan ChatGPT" | "Not signed in with ChatGPT" => {
            ("Belum masuk dengan ChatGPT", "Not signed in with ChatGPT")
        }
        "Selesaikan login di browser" | "Complete sign-in in your browser" => (
            "Selesaikan login di browser",
            "Complete sign-in in your browser",
        ),
        "Sesi berakhir; masuk kembali" | "Session expired; sign in again" => (
            "Sesi berakhir; masuk kembali",
            "Session expired; sign in again",
        ),
        "Data kuota sudah kedaluwarsa" | "Quota data is out of date" => {
            ("Data kuota sudah kedaluwarsa", "Quota data is out of date")
        }
        "Memperbarui kuota…" | "Updating quota…" => ("Memperbarui kuota…", "Updating quota…"),
        "Terhubung" | "Connected" => ("Terhubung", "Connected"),
        "Tidak terhubung" | "Disconnected" => ("Tidak terhubung", "Disconnected"),
        "Buka kembali browser" | "Reopen browser" => ("Buka kembali browser", "Reopen browser"),
        "Batalkan login" | "Cancel sign-in" => ("Batalkan login", "Cancel sign-in"),
        "Keluar dari akun" | "Sign out" => ("Keluar dari akun", "Sign out"),
        "Masuk dengan ChatGPT" | "Sign in with ChatGPT" => {
            ("Masuk dengan ChatGPT", "Sign in with ChatGPT")
        }
        "Segarkan" | "Refresh" => ("Segarkan", "Refresh"),
        "Tutup Quota Pulse" | "Quit Quota Pulse" => ("Tutup Quota Pulse", "Quit Quota Pulse"),
        "Buka Quota Pulse" | "Open Quota Pulse" => ("Buka Quota Pulse", "Open Quota Pulse"),
        "Masuk dengan ChatGPT untuk melihat sisa kuota Codex."
        | "Sign in with ChatGPT to view your remaining Codex quota." => (
            "Masuk dengan ChatGPT untuk melihat sisa kuota Codex.",
            "Sign in with ChatGPT to view your remaining Codex quota.",
        ),
        "Selesaikan login di browser. Kuota akan muncul setelah akun terhubung."
        | "Complete sign-in in your browser. Quota will appear once connected." => (
            "Selesaikan login di browser. Kuota akan muncul setelah akun terhubung.",
            "Complete sign-in in your browser. Quota will appear once connected.",
        ),
        "Mengambil data kuota…" | "Fetching quota…" => {
            ("Mengambil data kuota…", "Fetching quota…")
        }
        "Batas kuota belum tersedia." | "Quota limits are not available yet." => (
            "Batas kuota belum tersedia.",
            "Quota limits are not available yet.",
        ),
        "Batas kuota belum tersedia" | "Quota limits are not available yet" => (
            "Batas kuota belum tersedia",
            "Quota limits are not available yet",
        ),
        "Tanpa batas" | "Unlimited" => ("Tanpa batas", "Unlimited"),
        "Saldo belum tersedia" | "Balance is not available yet" => {
            ("Saldo belum tersedia", "Balance is not available yet")
        }
        "Paket" | "Plan" => ("Paket", "Plan"),
        "tersisa" | "remaining" => ("tersisa", "remaining"),
        "Reset tersedia" | "Resets available" => ("Reset tersedia", "Resets available"),
        "Kredit" | "Credits" => ("Kredit", "Credits"),
        "Diperbarui" | "Updated" => ("Diperbarui", "Updated"),
        "Data sudah kedaluwarsa" | "Data is out of date" => {
            ("Data sudah kedaluwarsa", "Data is out of date")
        }
        "5 jam" | "5 hours" => ("5 jam", "5 hours"),
        "Bulanan" | "Monthly" => ("Bulanan", "Monthly"),
        "Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan"
        | "Codex session unavailable or expired; run codex login, then refresh" => (
            "Sesi Codex tidak tersedia atau berakhir; jalankan codex login lalu segarkan",
            "Codex session unavailable or expired; run codex login, then refresh",
        ),
        "Codex CLI tidak ditemukan; instal Codex CLI lalu segarkan"
        | "Codex CLI not found; install Codex CLI, then refresh" => (
            "Codex CLI tidak ditemukan; instal Codex CLI lalu segarkan",
            "Codex CLI not found; install Codex CLI, then refresh",
        ),
        "Mingguan" | "Weekly" => ("Mingguan", "Weekly"),
        "hari" | "days" => ("hari", "days"),
        "jam" | "hours" => ("jam", "hours"),
        "menit" | "minutes" => ("menit", "minutes"),
        "Batas utama" | "Primary limit" => ("Batas utama", "Primary limit"),
        "Batas tambahan" | "Secondary limit" => ("Batas tambahan", "Secondary limit"),
        "Waktu reset belum tersedia" | "Reset time is not available yet" => (
            "Waktu reset belum tersedia",
            "Reset time is not available yet",
        ),
        "Menunggu pembaruan reset" | "Waiting for reset update" => {
            ("Menunggu pembaruan reset", "Waiting for reset update")
        }
        "Reset dalam" | "Resets in" => ("Reset dalam", "Resets in"),
        "Terdekat kedaluwarsa" | "Next expiration" => ("Terdekat kedaluwarsa", "Next expiration"),
        "Waktu kedaluwarsa belum tersedia" | "Expiration time is not available yet" => (
            "Waktu kedaluwarsa belum tersedia",
            "Expiration time is not available yet",
        ),
        "Segarkan kuota" | "Refresh quota" => ("Segarkan kuota", "Refresh quota"),
        "Menghubungkan panel…" | "Connecting panel…" => {
            ("Menghubungkan panel…", "Connecting panel…")
        }
        "Sisa kuota" | "Remaining quota" => ("Sisa kuota", "Remaining quota"),
        "Pengaturan" | "Settings" => ("Pengaturan", "Settings"),
        "Buka pengaturan" | "Expand settings" => ("Buka pengaturan", "Expand settings"),
        "Tutup pengaturan" | "Collapse settings" => ("Tutup pengaturan", "Collapse settings"),
        "Jalankan saat masuk desktop" | "Start when signing in to desktop" => (
            "Jalankan saat masuk desktop",
            "Start when signing in to desktop",
        ),
        "Quota Pulse berjalan otomatis setelah Anda masuk ke desktop."
        | "Quota Pulse starts automatically when you sign in to your desktop." => (
            "Quota Pulse berjalan otomatis setelah Anda masuk ke desktop.",
            "Quota Pulse starts automatically when you sign in to your desktop.",
        ),
        "Memeriksa autostart…" | "Checking autostart…" => {
            ("Memeriksa autostart…", "Checking autostart…")
        }
        "Menyimpan autostart…" | "Saving autostart…" => {
            ("Menyimpan autostart…", "Saving autostart…")
        }
        "Pilih lokasi…" | "Choose location…" => ("Pilih lokasi…", "Choose location…"),
        "Pilih executable Codex yang sudah terpasang. Sesi login tetap tersimpan saat lokasi diubah."
        | "Choose an installed Codex executable. Changing its location preserves your sign-in session." => {
            (
                "Pilih executable Codex yang sudah terpasang. Sesi login tetap tersimpan saat lokasi diubah.",
                "Choose an installed Codex executable. Changing its location preserves your sign-in session.",
            )
        }
        "Tindakan gagal. Periksa koneksi lalu coba kembali."
        | "Action failed. Check your connection and try again." => (
            "Tindakan gagal. Periksa koneksi lalu coba kembali.",
            "Action failed. Check your connection and try again.",
        ),
        "Data panel belum tersedia. Coba buka kembali Quota Pulse."
        | "Panel data is not available yet. Reopen Quota Pulse." => (
            "Data panel belum tersedia. Coba buka kembali Quota Pulse.",
            "Panel data is not available yet. Reopen Quota Pulse.",
        ),
        "Status autostart tidak dapat dibaca. Buka kembali panel."
        | "Could not read autostart status. Reopen the panel." => (
            "Status autostart tidak dapat dibaca. Buka kembali panel.",
            "Could not read autostart status. Reopen the panel.",
        ),
        "Autostart belum tersimpan. Coba kembali." | "Autostart was not saved. Try again." => (
            "Autostart belum tersimpan. Coba kembali.",
            "Autostart was not saved. Try again.",
        ),
        "Pilih executable Codex" | "Choose Codex executable" => {
            ("Pilih executable Codex", "Choose Codex executable")
        }
        "Gunakan Codex" | "Use Codex" => ("Gunakan Codex", "Use Codex"),
        "Batal" | "Cancel" => ("Batal", "Cancel"),
        "Pilih executable Codex yang dapat dijalankan" | "Choose a runnable Codex executable" => (
            "Pilih executable Codex yang dapat dijalankan",
            "Choose a runnable Codex executable",
        ),
        "Menyimpan lokasi Codex…" | "Saving Codex location…" => {
            ("Menyimpan lokasi Codex…", "Saving Codex location…")
        }
        "Lokasi tersimpan. Menyambungkan kembali…" | "Location saved. Reconnecting…" => (
            "Lokasi tersimpan. Menyambungkan kembali…",
            "Location saved. Reconnecting…",
        ),
        "Lokasi belum tersimpan. Pastikan Codex dapat dijalankan dan proses login selesai, lalu coba lagi."
        | "Location was not saved. Ensure Codex is executable and sign-in has finished, then try again." => {
            (
                "Lokasi belum tersimpan. Pastikan Codex dapat dijalankan dan proses login selesai, lalu coba lagi.",
                "Location was not saved. Ensure Codex is executable and sign-in has finished, then try again.",
            )
        }
        "Layanan Quota Pulse tidak dapat dihubungi."
        | "Could not contact the Quota Pulse service." => (
            "Layanan Quota Pulse tidak dapat dihubungi.",
            "Could not contact the Quota Pulse service.",
        ),
        "Layanan Quota Pulse belum berjalan. Jalankan layanan lalu buka panel kembali."
        | "The Quota Pulse service is not running. Start it and reopen the panel." => (
            "Layanan Quota Pulse belum berjalan. Jalankan layanan lalu buka panel kembali.",
            "The Quota Pulse service is not running. Start it and reopen the panel.",
        ),
        "Autostart tidak tersedia. Periksa instalasi layanan Quota Pulse."
        | "Autostart is unavailable. Check the Quota Pulse service installation." => (
            "Autostart tidak tersedia. Periksa instalasi layanan Quota Pulse.",
            "Autostart is unavailable. Check the Quota Pulse service installation.",
        ),
        "Perubahan autostart gagal. Periksa layanan lalu coba kembali."
        | "Autostart change failed. Check the service and try again." => (
            "Perubahan autostart gagal. Periksa layanan lalu coba kembali.",
            "Autostart change failed. Check the service and try again.",
        ),
        "Codex CLI tidak ditemukan; periksa codex_path dan PATH"
        | "Codex CLI not found; check codex_path and PATH" => (
            "Codex CLI tidak ditemukan; periksa codex_path dan PATH",
            "Codex CLI not found; check codex_path and PATH",
        ),
        "Proses Codex tidak dapat dimulai" | "Could not start Codex" => {
            ("Proses Codex tidak dapat dimulai", "Could not start Codex")
        }
        "Koneksi Codex terputus; mencoba menyambung kembali"
        | "Codex disconnected; reconnecting" => (
            "Koneksi Codex terputus; mencoba menyambung kembali",
            "Codex disconnected; reconnecting",
        ),
        "Respons Codex tidak valid" | "Invalid Codex response" => {
            ("Respons Codex tidak valid", "Invalid Codex response")
        }
        "Permintaan Codex melewati batas waktu" | "Codex request timed out" => (
            "Permintaan Codex melewati batas waktu",
            "Codex request timed out",
        ),
        "Sesi berakhir atau belum login; masuk dengan ChatGPT"
        | "Session expired or signed out; sign in with ChatGPT" => (
            "Sesi berakhir atau belum login; masuk dengan ChatGPT",
            "Session expired or signed out; sign in with ChatGPT",
        ),
        "Kuota ini memerlukan akun ChatGPT, bukan API key"
        | "This quota requires a ChatGPT account, not an API key" => (
            "Kuota ini memerlukan akun ChatGPT, bukan API key",
            "This quota requires a ChatGPT account, not an API key",
        ),
        "Versi Codex belum mendukung fitur ini; perbarui Codex CLI"
        | "This Codex version does not support this feature; update Codex CLI" => (
            "Versi Codex belum mendukung fitur ini; perbarui Codex CLI",
            "This Codex version does not support this feature; update Codex CLI",
        ),
        "Data kuota Codex belum tersedia untuk akun ini"
        | "Codex quota data is not available for this account" => (
            "Data kuota Codex belum tersedia untuk akun ini",
            "Codex quota data is not available for this account",
        ),
        "Jaringan atau layanan Codex tidak tersedia" | "Network or Codex service unavailable" => (
            "Jaringan atau layanan Codex tidak tersedia",
            "Network or Codex service unavailable",
        ),
        "Penyimpanan sesi tidak aman atau tidak dapat diakses"
        | "Session storage is unsafe or inaccessible" => (
            "Penyimpanan sesi tidak aman atau tidak dapat diakses",
            "Session storage is unsafe or inaccessible",
        ),
        "Login browser gagal; coba masuk kembali"
        | "Browser sign-in failed; try signing in again" => (
            "Login browser gagal; coba masuk kembali",
            "Browser sign-in failed; try signing in again",
        ),
        "Browser tidak dapat dibuka; periksa instalasi xdg-open"
        | "Could not open browser; check xdg-open installation" => (
            "Browser tidak dapat dibuka; periksa instalasi xdg-open",
            "Could not open browser; check xdg-open installation",
        ),
        "Login melewati batas waktu; silakan masuk kembali"
        | "Sign-in timed out; please sign in again" => (
            "Login melewati batas waktu; silakan masuk kembali",
            "Sign-in timed out; please sign in again",
        ),
        "Tidak ada akun aktif dalam konfigurasi" | "No active account in configuration" => (
            "Tidak ada akun aktif dalam konfigurasi",
            "No active account in configuration",
        ),
        "Pengaturan belum tersimpan. Coba kembali." | "Settings were not saved. Try again." => (
            "Pengaturan belum tersimpan. Coba kembali.",
            "Settings were not saved. Try again.",
        ),
        "Pengaturan tidak tersedia" | "Settings are unavailable" => {
            ("Pengaturan tidak tersedia", "Settings are unavailable")
        }
        "Aplikasi sedang sibuk" | "Application is busy" => {
            ("Aplikasi sedang sibuk", "Application is busy")
        }
        "Aplikasi ditutup" | "Application closed" => ("Aplikasi ditutup", "Application closed"),
        "Konfigurasi tidak dapat disimpan" | "Could not save configuration" => (
            "Konfigurasi tidak dapat disimpan",
            "Could not save configuration",
        ),
        "Direktori konfigurasi tidak dapat dibuat" | "Could not create configuration directory" => {
            (
                "Direktori konfigurasi tidak dapat dibuat",
                "Could not create configuration directory",
            )
        }
        "Systemd tidak merespons" | "Systemd did not respond" => {
            ("Systemd tidak merespons", "Systemd did not respond")
        }
        "Systemd tidak tersedia" | "Systemd is unavailable" => {
            ("Systemd tidak tersedia", "Systemd is unavailable")
        }
        "Format unit lokal tidak dikenali" | "Unrecognized local service unit format" => (
            "Format unit lokal tidak dikenali",
            "Unrecognized local service unit format",
        ),
        "Unit quota-pulse.service kustom ditemukan. Cadangkan dan pindahkan unit di ~/.config/systemd/user sebelum membuka paket RPM."
        | "A custom quota-pulse.service unit was found. Back up and move the unit in ~/.config/systemd/user before opening the RPM package." => {
            (
                "Unit quota-pulse.service kustom ditemukan. Cadangkan dan pindahkan unit di ~/.config/systemd/user sebelum membuka paket RPM.",
                "A custom quota-pulse.service unit was found. Back up and move the unit in ~/.config/systemd/user before opening the RPM package.",
            )
        }
        "Unit lokal tidak dapat dibaca" | "Could not read local service unit" => (
            "Unit lokal tidak dapat dibaca",
            "Could not read local service unit",
        ),
        "Lokasi konfigurasi tidak tersedia" | "Configuration location is unavailable" => (
            "Lokasi konfigurasi tidak tersedia",
            "Configuration location is unavailable",
        ),
        "Status autostart lokal tidak dikenali; migrasi dibatalkan"
        | "Unrecognized local autostart status; migration cancelled" => (
            "Status autostart lokal tidak dikenali; migrasi dibatalkan",
            "Unrecognized local autostart status; migration cancelled",
        ),
        "Waktu sistem tidak valid" | "Invalid system time" => {
            ("Waktu sistem tidak valid", "Invalid system time")
        }
        "Lokasi cadangan tidak tersedia" | "Backup location is unavailable" => (
            "Lokasi cadangan tidak tersedia",
            "Backup location is unavailable",
        ),
        "Cadangan migrasi tidak dapat dibuat" | "Could not create migration backup" => (
            "Cadangan migrasi tidak dapat dibuat",
            "Could not create migration backup",
        ),
        "Status migrasi tidak dapat dicadangkan" | "Could not back up migration status" => (
            "Status migrasi tidak dapat dicadangkan",
            "Could not back up migration status",
        ),
        "Unit tidak dapat dicadangkan" | "Could not back up service unit" => (
            "Unit tidak dapat dicadangkan",
            "Could not back up service unit",
        ),
        "Executable lokal tidak dapat dicadangkan" | "Could not back up local executable" => (
            "Executable lokal tidak dapat dicadangkan",
            "Could not back up local executable",
        ),
        "Unit lokal tidak dapat dipindahkan" | "Could not move local service unit" => (
            "Unit lokal tidak dapat dipindahkan",
            "Could not move local service unit",
        ),
        "Override konfigurasi tidak dapat dibuat" | "Could not create configuration override" => (
            "Override konfigurasi tidak dapat dibuat",
            "Could not create configuration override",
        ),
        "Lokasi konfigurasi tidak valid" | "Invalid configuration location" => (
            "Lokasi konfigurasi tidak valid",
            "Invalid configuration location",
        ),
        "Override konfigurasi tidak dapat disimpan" | "Could not save configuration override" => (
            "Override konfigurasi tidak dapat disimpan",
            "Could not save configuration override",
        ),
        "Layanan belum siap. Periksa journalctl --user -u quota-pulse, lalu buka kembali aplikasi."
        | "Service is not ready. Check journalctl --user -u quota-pulse, then reopen the app." => (
            "Layanan belum siap. Periksa journalctl --user -u quota-pulse, lalu buka kembali aplikasi.",
            "Service is not ready. Check journalctl --user -u quota-pulse, then reopen the app.",
        ),
        _ => return key,
    };
    if language == Language::Id { id } else { en }
}

pub fn message(language: Language, key: &str) -> String {
    if language == Language::En {
        if let Some(code) = key
            .strip_prefix("Permintaan Codex gagal (kode ")
            .and_then(|s| s.strip_suffix(')'))
        {
            return format!("Codex request failed (code {code})");
        }
    }
    tr(language, key).into()
}

pub fn period(language: Language, id: &str, minutes: Option<i64>) -> String {
    match minutes {
        Some(300) => tr(language, "5 jam").into(),
        Some(10080) => tr(language, "Mingguan").into(),
        Some(43200) => tr(language, "Bulanan").into(),
        Some(n) if n % 1440 == 0 => format!("{} {}", n / 1440, tr(language, "hari")),
        Some(n) if n % 60 == 0 => format!("{} {}", n / 60, tr(language, "jam")),
        Some(n) => format!("{n} {}", tr(language, "menit")),
        None => tr(
            language,
            if id == "primary" {
                "Batas utama"
            } else {
                "Batas tambahan"
            },
        )
        .into(),
    }
}

pub fn countdown(language: Language, reset: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let Some(reset) = reset else {
        return tr(language, "Waktu reset belum tersedia").into();
    };
    let seconds = (reset - now).num_seconds();
    if seconds <= 0 {
        return tr(language, "Menunggu pembaruan reset").into();
    }
    let (days, hours, minutes) = (seconds / 86400, seconds % 86400 / 3600, seconds % 3600 / 60);
    let (d, h, s) = if language == Language::Id {
        ("h", "j", "d")
    } else {
        ("d", "h", "s")
    };
    let duration = if days > 0 {
        format!("{days}{d} {hours}{h}")
    } else if hours > 0 {
        format!("{hours}{h} {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}{s}")
    };
    format!("{} {duration}", tr(language, "Reset dalam"))
}

pub fn reset_time(
    language: Language,
    reset: Option<DateTime<Utc>>,
    minutes: Option<i64>,
    now: DateTime<Utc>,
) -> String {
    let text = countdown(language, reset, now);
    match reset {
        Some(at) if at > now && minutes == Some(10080) => {
            let date = at
                .with_timezone(&Local)
                .format(if language == Language::Id {
                    "%d/%m/%Y %H.%M"
                } else {
                    "%d/%m/%Y %H:%M"
                });
            format!("{text} ({date})")
        }
        Some(at) if at > now && (minutes == Some(300) || (at - now).num_seconds() < 86400) => {
            let clock = at
                .with_timezone(&Local)
                .format(if language == Language::Id {
                    "%H.%M"
                } else {
                    "%H:%M"
                });
            if language == Language::Id {
                format!("{text} (jam {clock})")
            } else {
                format!("{text} (at {clock})")
            }
        }
        _ => text,
    }
}

pub fn reset_expiration(
    language: Language,
    expirations: &[DateTime<Utc>],
    now: DateTime<Utc>,
) -> String {
    expirations
        .iter()
        .filter(|at| **at > now)
        .min()
        .map(|at| {
            format!(
                "{}: {}",
                tr(language, "Terdekat kedaluwarsa"),
                at.with_timezone(&Local)
                    .format(if language == Language::Id {
                        "%d/%m/%Y %H.%M"
                    } else {
                        "%d/%m/%Y %H:%M"
                    })
            )
        })
        .unwrap_or_else(|| tr(language, "Waktu kedaluwarsa belum tersedia").into())
}
