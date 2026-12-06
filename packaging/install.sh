#!/usr/bin/env bash
set -euo pipefail
project_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
start_service=true
if [[ ${1:-} == --no-start ]]; then start_service=false; shift; fi
if (( $# )); then printf '%s\n' 'Penggunaan: packaging/install.sh [--no-start]' >&2; exit 1; fi
binary="$project_dir/target/release/quota-pulse"
panel="$project_dir/target/release/quota-pulse-panel"
if [[ ! -x "$binary" || ! -x "$panel" ]]; then printf '%s\n' 'Jalankan cargo build --release --locked terlebih dahulu.' >&2; exit 1; fi
codex_bin="$(command -v codex || true)"
if [[ -z "$codex_bin" ]]; then printf '%s\n' 'Pasang Codex CLI dahulu dan pastikan codex berada di PATH.' >&2; exit 1; fi
node_bin="$(command -v node || true)"
runtime_path="$(dirname -- "$codex_bin"):/usr/local/bin:/usr/bin:/bin"
if [[ -n "$node_bin" ]]; then runtime_path="$(dirname -- "$node_bin"):$runtime_path"; fi
config_dir="${XDG_CONFIG_HOME:-$HOME/.config}/quota-pulse"
unit_dir="$HOME/.config/systemd/user"
first_install=true
if [[ -e "$unit_dir/quota-pulse.service" || -L "$unit_dir/quota-pulse.service" ]]; then first_install=false; fi
install -Dm755 "$binary" "$HOME/.local/bin/quota-pulse"
install -Dm755 "$panel" "$HOME/.local/bin/quota-pulse-panel"
mkdir -p -- "$config_dir" "$unit_dir"
if [[ ! -e "$config_dir/config.toml" ]]; then install -m600 "$project_dir/packaging/config.example.toml" "$config_dir/config.toml"; fi
python3 - "$project_dir/packaging/quota-pulse.service.in" "$unit_dir/quota-pulse.service" "$runtime_path" "$config_dir/config.toml" <<'PY'
import pathlib,sys
template,dest,runtime,config = sys.argv[1:]
if any(c in runtime+config for c in '\r\n\0'):
    raise SystemExit('Lokasi instalasi mengandung karakter yang tidak didukung')
def quote(value):
    return value.replace('\\','\\\\').replace('"','\\"').replace('%','%%')
text=pathlib.Path(template).read_text().replace('@RUNTIME_PATH@',quote(runtime))
# An explicit config location also supports a custom XDG_CONFIG_HOME in a user shell.
text=text.replace('ExecStart="%h/.local/bin/quota-pulse"','ExecStart="%h/.local/bin/quota-pulse" --config "'+quote(config)+'"')
pathlib.Path(dest).write_text(text)
PY
systemctl --user daemon-reload
if "$first_install"; then systemctl --user enable quota-pulse.service; fi
if "$start_service"; then systemctl --user restart quota-pulse.service; fi
printf '%s\n' 'Quota Pulse terpasang. Pilih “Buka Quota Pulse” pada tray untuk melihat panel kuota.'
printf '%s\n' 'Log: journalctl --user -u quota-pulse'
