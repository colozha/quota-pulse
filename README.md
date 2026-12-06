# Quota Pulse

Monitor kuota Codex, Claude Code, dan Antigravity dari tray Linux. Persentase di panel
menunjukkan sisa kuota terendah. Panel GTK menampilkan identitas provider/akun,
progress bar sisa kuota tiap periode, waktu reset, kredit jika tersedia, dan status
koneksi. UI menyediakan pilihan English dan Indonesian.

Implementasi berada langsung di root repository ini. Desain awal tersedia di
[quotapulse-technical-design.md](quotapulse-technical-design.md). Aplikasi memakai sesi login CLI provider yang sudah tersedia.

## Persiapan

- Linux dengan D-Bus sesi dan host StatusNotifierItem; target utama Fedora/GNOME.
- Codex CLI `0.160.0` atau versi kompatibel yang mendukung endpoint account.
- Opsional: Antigravity CLI (`agy`) dengan sesi yang sudah masuk untuk menampilkan kuota Antigravity.
- Rust stable, Cargo, rustfmt, clippy, dan linker C untuk pengembangan.
- GTK4 runtime untuk panel; `gtk4-devel` dan `pkgconf-pkg-config` untuk build di Fedora.
- `xdg-open` dan browser untuk login. Python 3 digunakan oleh skrip instalasi/tests.

Pada Fedora, pasang ekstensi **AppIndicator and KStatusNotifierItem Support** dan
aktifkan melalui aplikasi Extensions. Aplikasi menunggu jika host tray belum
tersedia. Panel memakai GTK4; tidak memerlukan WebView atau server web Quota Pulse.

Jika Rust belum tersedia, pasang toolchain dari [rustup.rs](https://rustup.rs/),
lalu muat `~/.cargo/env`. Untuk paket Fedora yang menyediakan linker, gunakan
`sudo dnf install gcc gtk4-devel pkgconf-pkg-config` jika diperlukan.

## Menjalankan dan login

```bash
cargo build --locked
cargo run --locked
```

1. Login dengan akun ChatGPT melalui `codex login`.
2. Jalankan Quota Pulse; sesi Codex dan Antigravity CLI yang sudah ada digunakan untuk membaca kuota.
3. Setelah login, logout, atau mengganti akun di CLI, pilih **Segarkan** di aplikasi.

Pilih **Buka Quota Pulse** pada tray untuk membuka panel. Provider, email, paket,
dan status dikelompokkan di atas; bagian **Sisa kuota** menampilkan progress bar
5 jam/mingguan/bulanan sesuai periode yang diberikan server. Bar menunjukkan **sisa**,
dengan hijau untuk normal, amber untuk peringatan, dan merah untuk kritis.
Persentase selalu ditulis di samping label. Tema panel dapat dipilih Light atau Dark. Warna menu tray native mengikuti tema desktop.

Panel berjalan sebagai executable pendamping `quota-pulse-panel`, hanya saat dibuka.
Pembukaan berulang menghadirkan satu jendela. Menutup jendela mempertahankan layanan
tray; **Tutup Quota Pulse** di menu menghentikan layanan serta panel. Panel memakai
snapshot dan tindakan layanan lewat D-Bus sesi, tanpa proses Codex atau sesi login
tambahan. Untuk pengembangan, jalankan `cargo build --locked` sebelum `cargo run`
agar executable panel ikut dibangun.

Login/logout Codex dikelola lewat CLI (`codex login` / `codex logout`), tanpa
kontrol login/logout atau pemilih lokasi executable di aplikasi. **Segarkan**
menyambungkan ulang App Server dan membersihkan snapshot lama untuk membaca sesi
CLI terbaru. **Tutup Quota Pulse** menghentikan aplikasi tanpa menghapus login.

Direktori sesi mengikuti `CODEX_HOME`, dengan default `~/.codex`. App Server
mengikuti konfigurasi penyimpanan kredensial Codex CLI, termasuk file atau keyring.
Quota Pulse tidak menyalin kredensial atau mengubah permission file/direktori CLI
secara langsung; refresh token dikelola Codex. Sesi khusus Quota Pulse versi lama
dibiarkan tersimpan tetapi tidak lagi digunakan. Token dan URL OAuth tidak dicatat
ke log. Raw stderr Codex juga tidak diteruskan.

MVP memakai login ChatGPT untuk kuota Codex, bukan kuota pesan ChatGPT umum atau
billing API OpenAI. Tidak ada pemakaian model/inference saat mengambil kuota.
Provider baru wajib mengimplementasikan lifecycle autentikasi `UsageProvider`
sebelum didaftarkan di aplikasi. Implementasi mendukung OpenAI/Codex, Anthropic/Claude Code,
dan Google Antigravity.

## Instalasi lokal dan autostart

```bash
cargo build --release --locked
./packaging/install.sh
```

Installer menyalin kedua executable ke `~/.local/bin`, membuat konfigurasi jika belum ada,
dan memasang layanan systemd pengguna pada sesi grafis. PATH Codex dan Node
direkam pada unit agar instalasi melalui NVM tetap bekerja. Jika lokasi/versi NVM
berubah, jalankan installer ulang. Gunakan `--no-start` untuk memasang serta
memasang tanpa langsung menjalankan layanan; autostart aktif pada instalasi
pertama dan pilihan sebelumnya dipertahankan saat pembaruan.

```bash
systemctl --user status quota-pulse
journalctl --user -u quota-pulse
systemctl --user restart quota-pulse
./packaging/uninstall.sh
```

Uninstall mempertahankan konfigurasi dan kredensial. Gunakan **Keluar dari akun**
sebelum uninstall jika ingin menghapus sesi. Jalankan satu instance: hentikan
layanan dahulu sebelum memakai `cargo run`. Nama D-Bus aplikasi menolak instance kedua.

## Konfigurasi

### Autostart

Di panel, buka bagian **Pengaturan** dan ubah switch **Jalankan saat masuk desktop**.
Pilihan langsung disimpan untuk sesi desktop berikutnya; mematikan autostart tidak
menghentikan aplikasi yang sedang berjalan. Switch menampilkan status aktual layanan
systemd pengguna, tanpa preferensi tambahan di TOML. Jika layanan belum terpasang
atau perubahan gagal, panel menampilkan pesan di bagian Pengaturan.

Autostart aktif pada instalasi pertama. Pembaruan mempertahankan pilihan pengguna.
Jika autostart dimatikan, jalankan aplikasi secara manual dengan:

```bash
systemctl --user start quota-pulse.service
```

Menutup panel, memilih **Tutup Quota Pulse**, restart layanan, atau mematikan
autostart mempertahankan sesi login. Setelah dijalankan kembali, aplikasi memakai
sesi yang tersimpan. **Keluar dari akun** adalah tindakan untuk menghapus sesi.

### Bahasa dan tema

Di **Settings / Pengaturan**, pilih **EN / English** atau **ID / Indonesian**,
dan **Light / Terang** atau **Dark / Gelap**. Perubahan langsung berlaku dan tersimpan
di konfigurasi; default konfigurasi lama dan instalasi baru adalah English + Light.
Bahasa berlaku pada panel, menu tray, dan tooltip. Tema berlaku pada panel dan dialog
GTK; menu tray native serta dialog portal mengikuti tema desktop. Perubahan ini
mempertahankan sesi login dan data kuota.

### File konfigurasi

Lokasi default: `$XDG_CONFIG_HOME/quota-pulse/config.toml`, dengan fallback
`~/.config/quota-pulse/config.toml`. File tidak wajib untuk menjalankan aplikasi.
Contoh tersedia di [packaging/config.example.toml](packaging/config.example.toml).

```toml
language = "en"
theme = "light"
refresh_interval_seconds = 90
warning_threshold = 50
critical_threshold = 20

[[accounts]]
id = "openai-default"
provider = "openai"
display_name = "OpenAI · Codex"
enabled = true
```

Gunakan `quota-pulse --config /lokasi/config.toml` untuk lokasi lain. Restart setelah
mengedit konfigurasi. Interval valid 10–86400 detik; ambang harus memenuhi
`0 ≤ critical_threshold ≤ warning_threshold ≤ 100`. Satu akun aktif per provider didukung; semua provider enabled dipantau.
Provider konfigurasi adalah `openai`, `anthropic`, dan `antigravity`.
Konfigurasi hanya berisi metadata, bukan password/API key/token. `codex_path` pada
konfigurasi lama tetap diterima untuk kompatibilitas; aplikasi menemukan CLI otomatis.

Refresh berjalan setiap 90 detik, segera setelah sesi CLI terbaca, dan saat membuka menu jika
snapshot lebih tua dari 30 detik. Permintaan bersamaan digabung. RPC timeout 10
detik. Kegagalan jaringan pada refresh berkala mempertahankan kuota terakhir; refresh
manual Codex memuat ulang sesi dan membersihkan snapshot lama. Data diberi penanda
kedaluwarsa setelah 15 menit. Waktu reset yang lewat tidak dianggap otomatis
mengembalikan kuota. Restart otomatis hanya untuk transport/proses rusak, dengan backoff
1/2/5/10/30 detik. Protokol dan field optional mengikuti data server; periode tidak
dipaksakan menjadi 5 jam atau mingguan.

## Pengujian

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
python3 tests/packaging.py
```

Test provider memakai subprocess tiruan dan data sintetis; tidak membaca kredensial
CLI atau memakai kuota nyata. Test tray D-Bus dapat dijalankan dengan:

```bash
dbus-run-session -- cargo test --locked --test desktop -- --ignored
```

Pemeriksaan widget GTK dan render sintetis (memerlukan sesi grafis):

```bash
dbus-run-session -- cargo test --locked --bin quota-pulse-panel -- --ignored
GDK_BACKEND=x11 GDK_SCALE=2 dbus-run-session -- cargo test --locked --bin quota-pulse-panel -- --ignored
```

Hasil render terang/gelap disimpan di `target/panel-preview/`, memakai akun sintetis.

Untuk pengujian lama dengan monitor resource dan server tiruan:

```bash
dbus-run-session -- python3 tests/soak.py --seconds 28800
```

Jika uji lama dijalankan sebagai layanan `quota-pulse-soak`, lihat hasilnya dengan
`journalctl --user -u quota-pulse-soak`. Layanan pengujian memakai D-Bus dan data
sementara sendiri, terpisah dari aplikasi tray yang digunakan sehari-hari.

Handshake dan pembacaan status akun dengan direktori sesi sementara kosong
dapat diuji tanpa login atau membuka browser dengan
`cargo test --locked --test real_codex -- --ignored` (memerlukan Codex CLI).
Target resource aplikasi utama: idle CPU mendekati 0% dan RSS di bawah 30 MB;
Codex App Server diukur terpisah. RPM/Flatpak, banyak akun, grafik,
histori, notifikasi, device code, dan eksekusi reset belum termasuk MVP.

Referensi protokol resmi: [Codex App Server](https://learn.chatgpt.com/docs/app-server)
dan [autentikasi Codex](https://learn.chatgpt.com/docs/auth).

## Paket RPM dan launcher

Paket Fedora 44 x86_64, build offline, pemasangan, dan migrasi instalasi lokal
tersedia dalam [panduan RPM](packaging/RPM.md). Ikon aplikasi tersedia di
[assets/icons](assets/icons/). Jalankan `/usr/bin/quota-pulse --open` atau pilih
Quota Pulse dari launcher desktop setelah RPM dipasang. Instalasi RPM baru
memulai dengan autostart mati; aktifkan dari Pengaturan bila diperlukan.

Codex ditemukan otomatis saat koneksi dimulai: konfigurasi executable lama yang
valid tetap diprioritaskan, kemudian PATH/lokasi instalasi umum pengguna dan
NVM (`NVM_DIR` atau `~/.nvm/versions/node`). Jika ada beberapa versi NVM,
aplikasi memilih versi terbaru yang memiliki executable Codex. Lokasi symlink
tetap digunakan agar Node di direktori yang sama dapat ditemukan. Pencarian tidak
menjalankan shell profile. Tidak diperlukan pengaturan lokasi Codex di panel.

Panel menampilkan akun secara ringkas dengan indikator koneksi, waktu reset
dalam zona waktu lokal, dan tanggal kedaluwarsa reset terdekat bila provider
memberikannya. Pengaturan tertutup ketika panel dibuka; gunakan tombol chevron
untuk membukanya. Ikon tray menampilkan cincin progres dengan pusat putih dan
angka gelap memakai font sans-serif sistem. Angka tray mengutamakan sisa kuota
5 jam dengan teks gelap. Jika nilai asli kuota 5 jam tepat 0 atau datanya tidak
tersedia, tray menampilkan kuota mingguan, lalu bulanan (30 hari) jika mingguan
tidak tersedia, dengan teks biru tua. Angka dibulatkan ke bawah tanpa simbol persen; nilai 5 jam 0,9%
masih ditampilkan sebagai 0 dengan teks gelap. Setelah data terbaru menunjukkan
kuota 5 jam tersedia kembali, tray otomatis kembali ke periode tersebut. Jika
5 jam habis dan tidak ada periode panjang, tray tetap menampilkan 0 untuk 5 jam.
Periode aktif tercantum pada judul dan tooltip. Cincin mengikuti angka yang
ditampilkan. Warna cincin hijau
untuk >70%, kuning 30–70%, orange 5–<30%, dan merah <5%. Warna progress bar
tetap mengikuti ambang konfigurasi.

### Memilih provider tray

Di **Settings / Pengaturan → Tray provider / Provider tray**, pilih **Codex**, **Claude Code**, atau **Antigravity**.
Pilihan menentukan angka tray dan tersimpan untuk startup berikutnya.
Panel menampilkan semua provider enabled yang sudah login, berurutan Codex, Claude, lalu Antigravity.
Masing-masing memiliki kuota, status koneksi, dan waktu pembaruan sendiri.
Refresh utama panel memperbarui semua provider; refresh menu tray hanya provider tray.
Kegagalan jaringan mempertahankan bagian provider dengan data terakhir. Provider
yang belum login atau sesinya tidak valid disembunyikan; login Codex dan petunjuk
sesi Claude tersedia dalam Pengaturan. Mengganti provider tray tidak memutus sesi
atau menghapus kuota provider lainnya.
Konfigurasi lama tetap memilih Codex; sesi Codex dipertahankan saat berpindah.
Field konfigurasi opsional: `selected_provider = "openai"`, `"anthropic"`, atau `"antigravity"`.

Claude memakai sesi langganan yang sudah login melalui `claude auth login`.
Kredensial dibaca dari `$CLAUDE_CONFIG_DIR/.credentials.json`, dengan default
`~/.claude/.credentials.json`; variabel tersebut harus tersedia pada proses layanan.
Quota Pulse tidak menulis atau menghapus token Claude. Jika access token
kedaluwarsa (atau tersisa <1 menit), Quota Pulse menjalankan `claude doctor`
(tanpa inference) agar Claude CLI memperbarui sesinya sendiri, lalu membaca ulang
kredensial; maksimal sekali per 5 menit. Dengan begitu kuota Claude tetap termuat
saat startup tanpa membuka CLI. Executable `claude` dicari di `PATH` dan
`~/.local/bin`. Jika refresh token juga tidak valid, login ulang melalui
`claude auth login` lalu pilih **Segarkan**.
API key dan sesi Bedrock/Vertex tidak didukung untuk kuota langganan ini.

Antigravity memakai sesi CLI yang sudah ada. Quota Pulse menjalankan
`agy usage --output-format json` saat refresh untuk membaca grup model, kuota,
periode, dan waktu reset. Login tetap dikelola melalui Antigravity CLI.

Panel menampilkan sisa kuota 5 jam dan mingguan beserta waktu reset jika tersedia.
Reset tersimpan Claude ditampilkan sebagai **Reset tersedia** beserta kedaluwarsa
terdekat dalam zona waktu lokal, mengikuti tampilan Codex. Jumlah diperbarui saat
refresh kuota dan hanya menghitung grant yang sudah dimulai, belum kedaluwarsa,
serta tidak paused; reset yang belum dapat digunakan saat ini tetap dihitung.
Data yang tidak tersedia disembunyikan, sedangkan jumlah nol yang valid tetap
ditampilkan. Pembacaan memakai parameter `cedar_ember=1` dan header kompatibilitas
Claude CLI; HTTP 400/403 dicoba sekali tanpa parameter/header tersebut.
Quota Pulse hanya membaca informasi reset, tanpa menggunakan reset.
Angka tray memakai aturan periode yang sama dengan Codex. Pembacaan kuota tidak
menjalankan inference. Pada HTTP 429, aplikasi menunggu `Retry-After` (fallback
5 menit), termasuk untuk refresh manual. Kegagalan jaringan mempertahankan data
terakhir dengan penanda stale existing. Endpoint OAuth usage Claude merupakan
endpoint internal yang dapat berubah; login Claude khusus aplikasi dan kuota per
model belum didukung.
