#!/usr/bin/env bash
# Only run in the disposable Fedora container, with the built RPM under /dist.
set -euo pipefail
[[ -f /run/.containerenv ]]
rpm_file=${1:-/dist/quota-pulse-0.1.0-3.fc44.x86_64.rpm}
userctl() { runuser -u tester -- env HOME=/home/tester XDG_RUNTIME_DIR=/run/user/1000 systemctl --user "$@"; }
userbus() { runuser -u tester -- env HOME=/home/tester XDG_RUNTIME_DIR=/run/user/1000 busctl --user "$@"; }
rpm -Uvh "$rpm_file"
/usr/bin/quota-pulse --version
/usr/bin/quota-pulse --help >/dev/null
desktop-file-validate /usr/share/applications/org.quotapulse.Panel.desktop
runuser -u tester -- env XDG_RUNTIME_DIR=/run/user/1000 systemd-analyze --user verify /usr/lib/systemd/user/quota-pulse.service
[[ $(userctl is-enabled quota-pulse.service || true) == disabled ]]
[[ $(userctl is-active quota-pulse.service || true) == inactive ]]
private=/home/tester/.local/share/quota-pulse/providers/openai/codex-home
mkdir -p "$private" /home/tester/.config/quota-pulse
printf '%s\n' '{"synthetic":true,"preserve":"package-transactions"}' > "$private/auth.json"
printf '%s\n' '{"signed_in":true}' > "$private/_scenario.json"
printf '%s\n' 'codex_path = "/workspace/tests/fixtures/fake_codex.py"' > /home/tester/.config/quota-pulse/config.toml
chown -R tester:tester /home/tester/.config /home/tester/.local
config_before=$(sha256sum /home/tester/.config/quota-pulse/config.toml)
auth_before=$(sha256sum "$private/auth.json")
userctl start quota-pulse.service
for ((i=0;i<100;i++)); do
  if userbus get-property org.quotapulse.App /org/quotapulse/App org.quotapulse.App Snapshot 2>/dev/null | grep -q Terhubung; then break; fi
  sleep .1
done
userbus get-property org.quotapulse.App /org/quotapulse/App org.quotapulse.App Snapshot | grep -q Terhubung
[[ $(userctl is-enabled quota-pulse.service || true) == disabled ]]
for choice in enable disable; do
  userctl "$choice" quota-pulse.service
  expected=$(userctl is-enabled quota-pulse.service || true)
  # Replacing the installed version runs a real RPM upgrade transaction/scriptlets.
  rpm -Uvh --replacepkgs "$rpm_file"
  [[ $(userctl is-enabled quota-pulse.service || true) == "$expected" ]]
  [[ $(sha256sum /home/tester/.config/quota-pulse/config.toml) == "$config_before" ]]
  [[ $(sha256sum "$private/auth.json") == "$auth_before" ]]
  [[ $(userctl is-active quota-pulse.service) == active ]]
done
rpm -e quota-pulse
[[ ! -e /usr/bin/quota-pulse ]]
[[ $(userctl is-active quota-pulse.service || true) != active ]]
[[ $(sha256sum /home/tester/.config/quota-pulse/config.toml) == "$config_before" ]]
[[ $(sha256sum "$private/auth.json") == "$auth_before" ]]
echo 'RPM install/reinstall/remove: default off; both autostart choices preserved; auth/config intact; removal stops service'
# Reinstall for the separate synthetic migration check.
rpm -Uvh "$rpm_file"
python3 /workspace/tests/rpm_migration.py
