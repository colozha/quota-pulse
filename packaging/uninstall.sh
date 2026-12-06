#!/usr/bin/env bash
set -euo pipefail
systemctl --user disable --now quota-pulse.service || true
rm -f -- "$HOME/.local/bin/quota-pulse" "$HOME/.local/bin/quota-pulse-panel" "$HOME/.config/systemd/user/quota-pulse.service"
systemctl --user daemon-reload
printf '%s\n' 'Quota Pulse dihapus. Konfigurasi dan sesi login dipertahankan.'
