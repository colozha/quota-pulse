#!/usr/bin/env python3
"""Check local installation without touching the real user service or credentials."""
import os, pathlib, subprocess, tempfile

root = pathlib.Path(__file__).resolve().parent.parent
with tempfile.TemporaryDirectory(prefix='quota-pulse-install-') as temp:
    base = pathlib.Path(temp)
    user_dir = base / 'user with space%'
    user_dir.mkdir()
    fake_bin = base / 'bin'
    fake_bin.mkdir()
    calls = base / 'calls'
    for name, body in [('codex','exit 0'),('node','exit 0'),('systemctl','printf "%s\\n" "$*" >> "$PACKAGING_LOG"')]:
        executable = fake_bin/name
        executable.write_text('#!/bin/sh\n'+body+'\n')
        executable.chmod(0o755)
    config = user_dir / '.config/quota-pulse/config.toml'
    config.parent.mkdir(parents=True)
    config.write_text('refresh_interval_seconds = 100\n')
    session = user_dir / '.local/share/quota-pulse/providers/openai/codex-home/auth.json'
    session.parent.mkdir(parents=True)
    session.write_text('synthetic session to preserve')
    env = dict(os.environ, HOME=str(user_dir), XDG_CONFIG_HOME=str(user_dir/'.config'),
        PATH=str(fake_bin)+':/usr/local/bin:/usr/bin:/bin', PACKAGING_LOG=str(calls))
    subprocess.run([str(root/'packaging/install.sh'), '--no-start'], env=env, check=True, stdout=subprocess.DEVNULL)
    assert (user_dir/'.local/bin/quota-pulse').is_file()
    assert (user_dir/'.local/bin/quota-pulse-panel').is_file()
    unit = (user_dir/'.config/systemd/user/quota-pulse.service').read_text()
    assert 'WantedBy=graphical-session.target' in unit
    assert 'UMask=0077' in unit and str(fake_bin) in unit
    assert 'user with space%%' in unit
    assert '--config "' in unit
    assert config.read_text() == 'refresh_interval_seconds = 100\n'
    assert 'enable quota-pulse.service' in calls.read_text()
    assert 'restart' not in calls.read_text()
    # A disabled installation must remain disabled during an upgrade: no enable call.
    calls.write_text('')
    subprocess.run([str(root/'packaging/install.sh'), '--no-start'], env=env, check=True, stdout=subprocess.DEVNULL)
    assert 'daemon-reload' in calls.read_text()
    assert 'enable' not in calls.read_text() and 'restart' not in calls.read_text()
    assert config.read_text() == 'refresh_interval_seconds = 100\n'
    assert session.read_text() == 'synthetic session to preserve'
    subprocess.run([str(root/'packaging/uninstall.sh')], env=env, check=True, stdout=subprocess.DEVNULL)
    assert not (user_dir/'.local/bin/quota-pulse').exists()
    assert not (user_dir/'.local/bin/quota-pulse-panel').exists()
    assert not (user_dir/'.config/systemd/user/quota-pulse.service').exists()
    assert config.exists() and session.read_text() == 'synthetic session to preserve'
print('Packaging install/uninstall: passed (private test directory)')
