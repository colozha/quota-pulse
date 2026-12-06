# Validasi MVP — 4 Oktober 2026

Lingkungan: Fedora 44/GNOME, Rust 1.99.0, Codex CLI 0.160.0.

## Tray dan panel ringkas — RPM release 3, 4 Oktober 2026

- Ikon tray menampilkan angka besar tanpa simbol persen, dengan outline empat
  warna berdasarkan sisa kuota terendah. Batas 5/30/70% serta angka 0/5/30/70/100
  pada ukuran 16/22/24/32/48/64 diverifikasi. Persentase lengkap tetap di tooltip.
- Header memakai indikator koneksi bulat; email dan paket ditempatkan sejajar.
  Timestamp tipis dalam kurung berada di sebelah judul kuota tebal. Pengaturan
  tertutup secara default, dengan toggle chevron dan metadata aksesibilitas.
- Jam reset memakai zona waktu lokal; kuota mingguan baru menampilkan jam saat
  kurang dari 24 jam. Tanggal kedaluwarsa terdekat berasal dari reset berstatus
  available, dengan fallback ketika detail tidak tersedia. Jumlah tetap memakai
  availableCount; daftar detail yang sebagian tidak menggantikan jumlah ini.
- 26 tes relevan lulus: 24 unit/provider, integrasi desktop D-Bus, serta tes GTK.
  Tes GTK lulus pada Wayland 100% dan X11 200%; portal pada sesi X11 terisolasi
  tidak menyediakan FileChooser, sehingga uji terakhir memakai
  `GDK_DEBUG=no-portals` untuk dialog GTK native. Ini hanya pengaturan sesi uji.
- Render terang/gelap, pengaturan terbuka/tertutup, email panjang, error, dan
  sesi kosong diperiksa. Hasil sintetis ada di `target/panel-preview/` dan
  `target/tray-preview/`. Tinggi awal panel dikurangi dari 720 menjadi 600 piksel.
- Format dan clippy seluruh target dengan `-D warnings` lulus. RPM/SRPM release 3
  dibangun offline; 24 tes release dan checksum artefak lulus. rpmlint memiliki
  0 error dan 3 warning dokumentasi yang sama dengan release sebelumnya.
- Upgrade nyata release 2 → 3, restart, reinstall, dan remove diuji dalam
  container Fedora dengan systemd pengguna. Sesi/config dan pilihan autostart
  tetap terjaga; lokasi NVM ditemukan otomatis dan snapshot membawa tanggal
  kedaluwarsa. Data tidak dihapus saat remove. Reset batas restart dilakukan
  sebelum transaksi tambahan yang berdekatan dalam rangkaian sintetis.
- RPM release 3 siap di `dist/`; paket pada host utama belum diperbarui.

## Pencarian otomatis Codex — RPM release 2, 4 Oktober 2026

- Codex ditemukan dari konfigurasi valid, PATH/lokasi umum pengguna, dan NVM
  (`NVM_DIR` atau `~/.nvm`). Versi NVM dibandingkan secara numerik dan executable
  yang tidak dapat dijalankan dilewati. Symlink npm dipertahankan untuk Node.
- 23 pengujian unit/provider dan satu integrasi desktop D-Bus lulus. Integrasi
  memakai PATH tanpa NVM dan konfigurasi tanpa lokasi Codex: CLI terdeteksi,
  login tersedia, serta sesi tetap tersimpan setelah quit/restart.
- Format dan clippy seluruh target dengan `-D warnings` lulus.
- RPM/SRPM release 2 dibangun offline dalam container Fedora 44; 23 pengujian
  release dan checksum artefak lulus. rpmlint: 0 error, 3 warning dokumentasi
  yang sama seperti release 1.
- Upgrade nyata release 1 → 2 diuji dengan systemd pengguna dan CLI sintetis
  hanya di NVM. Release 1 gagal menemukan CLI; release 2 otomatis terhubung
  tanpa perubahan konfigurasi atau pemilihan file. Hash sesi/config tetap sama
  setelah upgrade dan restart. Autostart aktif dipertahankan saat upgrade,
  nonaktif dipertahankan saat reinstall, dan remove menghentikan layanan tanpa
  menghapus data. Batas restart systemd di-reset sebelum transaksi sintetis
  tambahan karena rangkaian uji memulai layanan lebih dari tiga kali semenit.
- Paket release 2 tersedia di `dist/`; belum dipasang pada host utama karena
  pemasangan sistem memerlukan kata sandi sudo. Akun nyata tidak dipakai dalam
  pengujian transaksi paket.

## Paket RPM dan ikon — 4 Oktober 2026

- Target Fedora 44 x86_64: RPM dan SRPM dibuat dengan Cargo.lock, vendor, dan
  `--network=none` pada container Podman Fedora 44. Compiler container Rust 1.98.1.
- Binary layanan 3.02 MiB dan panel 549 KiB; ukuran paket RPM sekitar 1.4 MiB.
- Launcher, ikon SVG/symbolic dan PNG 32/48/64/128/256/512 dipasang ke lokasi
  sistem standar. Desktop entry dan unit systemd berhasil divalidasi.
- 24 tes aplikasi relevan lulus, termasuk D-Bus/Gio, pemilih file native, perubahan
  lokasi Codex, PATH interpreter di direktori yang sama, konfigurasi atomik 0600,
  persistensi login, dan penolakan lokasi tidak valid.
- Ikon pada berbagai ukuran serta panel terang/gelap pada skala 100%/200%
  diperiksa. Dialog native dipertahankan sampai pembersihan respons selesai.
- Systemd sistem dan pengguna berjalan dalam container pengujian. Instalasi baru
  tidak mengaktifkan autostart; start manual mempertahankan status nonaktif.
- Pengujian pembaruan memakai transaksi reinstall versi RPM yang sama, yang
  menjalankan jalur scriptlet upgrade. Pilihan autostart aktif/nonaktif, config,
  dan auth.json tetap terjaga. Remove menghentikan layanan tanpa menghapus data.
- Empat skenario migrasi sintetis lulus: autostart aktif, nonaktif, unit kustom
  ditolak tanpa perubahan, serta rollback ketika daemon-reload gagal.
- `rpmlint` binary RPM: 0 error, 3 warning dokumentasi (URL upstream belum
  terdaftar dan kedua binary belum memiliki man page). Spec memiliki warning
  Source0 lokal; paket ini merupakan distribusi lokal, bukan paket resmi Fedora.
- Format, clippy `-D warnings`, sintaks shell/Python, dan installer lokal lulus.
  Instalasi utama pengguna tidak digunakan untuk transaksi RPM pengujian.

## Pengaturan autostart dan persistensi login — 4 Oktober 2026

- Switch **Jalankan saat masuk desktop** sudah terpasang dalam bagian Pengaturan.
  Status dibaca dari unit systemd pengguna; perubahan tidak memakai `--now`.
- 23 pengujian relevan lolos, termasuk perubahan autostart melalui D-Bus/Gio,
  status aktif/nonaktif, rollback saat gagal, unit tidak tersedia, dan timeout.
  Semua perubahan autostart pada pengujian memakai systemctl tiruan.
- Uji aplikasi menyeluruh: login sintetis, perubahan autostart, quit, lalu startup
  ulang memakai file sesi yang sama. Kuota terbaca tanpa permintaan login kedua;
  logout eksplisit tetap menghapus kredensial.
- Installer baru mempertahankan pilihan autostart pada pembaruan. Uji instalasi
  pertama/ulang/uninstall mempertahankan konfigurasi dan sesi.
- Tampilan terang/gelap, kegagalan penyimpanan, dan pengaturan pada skala 200%
  diperiksa; scroll menjaga switch dan tindakan akun tetap dapat dijangkau.
- Format, lint, build release, pengujian packaging, dan verifikasi unit lolos.
- Pembaruan sudah dipasang dan layanan aktif tanpa restart otomatis. Autostart
  pengguna tetap aktif, sesi nyata tetap terhubung, dan dua periode kuota terbaca.
  Panel pengaturan yang diperbarui telah dibuka.

## Pembaruan panel GTK — 4 Oktober 2026

- Panel GTK4 sudah terpasang bersama layanan tray. Provider/akun, kuota, informasi
  tambahan, dan tindakan akun dipisahkan menjadi kelompok yang jelas.
- 22 pengujian relevan lolos: model/protokol, provider, tray D-Bus, snapshot panel,
  widget GTK, dan komunikasi Gio/zbus. Pengujian panel menggunakan data sintetis.
- Bar 0/31/83/100%, ambang 20/50%, data kosong, refresh, logout, dan kegagalan
  jaringan diverifikasi. Snapshot D-Bus tidak menyertakan URL OAuth atau kredensial.
- Pembukaan executable panel berulang memakai satu instance GTK; jumlah handshake
  provider tetap satu. Menutup panel mempertahankan layanan; quit layanan menutup panel.
- Render terang/gelap, email panjang, dan skala 100%/200% diperiksa. Pengujian 200%
  memakai X11 dengan `GDK_SCALE=2`; pengujian 100% memakai sesi Wayland. Konten panjang
  dan layar pendek dapat digulir. Hasil sintetis: `target/panel-preview/`.
- Format, clippy dengan `-D warnings`, build release, skrip shell, pengujian
  install/uninstall, dan pemeriksaan unit systemd lolos.
- Layanan terpasang aktif tanpa restart otomatis. Sesi pengguna tetap terhubung,
  dengan periode 5 jam dan mingguan terbaca setelah pembaruan. Panel telah dibuka.
- RSS layanan utama 5708 KiB (sekitar 5.57 MiB) saat pemeriksaan; layanan tidak
  menautkan GTK. Binary layanan sekitar 3 MiB dan panel sekitar 529 KiB; dependensi
  GTK dimuat oleh panel saat dibuka. Angka ini tidak termasuk Codex App Server/panel.

Pengujian otomatis berjalan pada D-Bus terisolasi; portal GNOME dan bus aksesibilitas
melaporkan keterbatasan pada sesi uji tersebut. Widget memiliki label aksesibilitas
dan persentase tertulis, tetapi pembacaan melalui screen reader belum diuji langsung.

## Validasi implementasi awal

- Format dan `cargo clippy --all-targets --locked -- -D warnings`: lolos.
- `dbus-run-session -- cargo test --locked -- --include-ignored`: 21 test lolos.
- Instalasi/uninstall pada direktori pengguna tiruan: lolos, konfigurasi dan sesi dipertahankan.
- Unit systemd terpasang: lolos `systemd-analyze --user verify`.
- Smoke test Codex asli: handshake, sesi kosong terisolasi, mulai/batalkan login browser; file sesi CLI tidak berubah.
- Tray menyeluruh melalui D-Bus: login, persentase, jaringan terputus, login kedaluwarsa, crash/reconnect, logout, quit, dan penolakan instance kedua.
- Ikon 0/19/50/83/100%, loading, dan error diperiksa secara visual.

Uji 120 detik dengan provider tiruan: RSS puncak aplikasi 5.43 MiB, CPU rata-rata
0.008%, satu subprocess tetap. RSS aplikasi terpasang dengan Codex asli saat belum
login: 5.20 MiB, satu thread. Binary release sekitar 3 MiB. Angka ini bukan ukuran
keseluruhan Codex App Server/Node/browser.

Layanan `quota-pulse` aktif dan autostart mengikuti sesi grafis. Menu **Masuk
dengan ChatGPT** sudah tersedia pada host tray GNOME. Pembacaan kuota akun nyata
memerlukan pengguna menyelesaikan login browser; test otomatis menggunakan data
sintetis dan tidak mengonsumsi kuota inference.

Uji ketahanan delapan jam untuk versi awal dimulai pada layanan sementara `quota-pulse-soak`.
Hasil belum tersedia saat catatan ini dibuat. Periksa:

```bash
systemctl --user status quota-pulse-soak
journalctl --user -u quota-pulse-soak
```

Layanan uji menggunakan provider tiruan dan sesi D-Bus terisolasi. Status dan
pengukuran akhirnya dicatat ke journal setelah pengujian selesai.
