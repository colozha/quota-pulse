# Paket RPM Quota Pulse

Target: Fedora 44, x86_64. Codex CLI dipasang terpisah; paket ini tidak menyertakan
Codex, Node, akun, token, atau konfigurasi pengguna. Ini paket distribusi lokal,
bukan paket resmi repositori Fedora.

## Build

Prasyarat host: Python 3.11+, Cargo, Podman rootless, jaringan untuk mengambil
image/dependensi pertama kali, dan ruang disk untuk source Rust serta build GTK.

```sh
python3 packaging/build-rpm.py
```

Script mengunci versi melalui Cargo.lock, menyertakan vendor dan pemberitahuan
lisensi dalam source RPM, kemudian menjalankan rpmbuild dalam Fedora 44 dengan
`--network=none`. Hasil ada di `dist/`: RPM, SRPM, dan SHA256SUMS. Gunakan
`--reuse-image` untuk memakai image build yang sudah tersedia. Release tambahan:
`python3 packaging/build-rpm.py --reuse-image --release 4`.

## Pasang dan jalankan

```sh
cd dist
sha256sum -c SHA256SUMS
sudo dnf install ./quota-pulse-0.1.0-3.fc44.x86_64.rpm
/usr/bin/quota-pulse --open
```

Buka **Quota Pulse** dari launcher GNOME. Autostart instalasi RPM baru **mati**;
aktifkan “Jalankan saat masuk desktop” di Pengaturan. Membuka launcher hanya
memulai layanan untuk sesi berjalan. Pilihan pengguna tetap berlaku saat upgrade.
GNOME memerlukan ekstensi AppIndicator untuk tray; panel tetap bisa dibuka dari
launcher. Codex dideteksi otomatis dari PATH, instalasi pengguna, dan NVM. Pilih “Masuk
dengan ChatGPT” untuk login melalui browser. Pemilihan executable di Pengaturan
hanya diperlukan untuk lokasi kustom yang belum ditemukan. Untuk npm/NVM, pilih path `.../bin/codex`
asli (jangan menggantinya dengan target symlink); Node di direktori yang sama
akan masuk PATH proses Codex.

## Migrasi instalasi lokal

Launcher RPM mendeteksi unit `~/.config/systemd/user/quota-pulse.service` buatan
`packaging/install.sh`. Unit, executable lokal, dan status autostart dicadangkan
ke `$XDG_STATE_HOME/quota-pulse/migration-*` (default `~/.local/state`). Layanan
dihentikan, unit lokal dipindahkan, systemd dimuat ulang, dan layanan RPM dimulai.
Lokasi Codex dari PATH unit lama disimpan jika sebelumnya masih `codex`.
Lokasi `--config` kustom dipertahankan dengan drop-in. Config dan auth.json tetap
di lokasi semula. Jika langkah systemd gagal setelah pemindahan, unit lama
dipulihkan dari cadangan.

Unit lokal yang dimodifikasi, symlink unit, atau drop-in kustom menghasilkan
pesan konflik di panel. Cadangkan dan pindahkan unit/override itu secara manual,
lalu jalankan `systemctl --user daemon-reload` dan buka launcher lagi.
Jangan menjalankan installer lokal setelah RPM dipasang karena unit lokal
mengalahkan unit global RPM. Gunakan launcher `/usr/bin/quota-pulse --open` untuk
migrasi, bukan binary lama yang masih berada di PATH.

## Upgrade dan hapus

```sh
sudo dnf upgrade ./quota-pulse-VERSION-RELEASE.fc44.x86_64.rpm
sudo dnf remove quota-pulse
```

RPM memakai macro systemd user untuk reload/restart pada upgrade dan menghentikan
layanan saat dihapus. Paket tidak memiliki file di home pengguna: konfigurasi,
sesi login, dan cadangan migrasi tidak dihapus. Entri autostart unit dibersihkan
oleh systemd saat paket dihapus; pilihan autostart dipertahankan saat upgrade.
Autostart tidak sama dengan login akun: menutup aplikasi atau mematikan autostart
tidak memanggil logout.

Ikon SVG dan symbolic ada di `assets/icons/`, berlisensi MIT. PNG ukuran
32/48/64/128/256/512 dibuat dari SVG menggunakan librsvg saat build, lalu dipasang
ke hicolor. Ikon tray angka kuota tetap digunakan.

Pedoman referensi:
- https://docs.fedoraproject.org/en-US/packaging-guidelines/Systemd/
- https://docs.fedoraproject.org/en-US/packaging-guidelines/Rust/
- https://docs.fedoraproject.org/en-US/packaging-guidelines/LicensingGuidelines/
