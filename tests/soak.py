#!/usr/bin/env python3
"""Run a disposable fake-provider soak on an isolated D-Bus (no real credentials)."""
import argparse, json, os, pathlib, re, signal, subprocess, tempfile, time

parser = argparse.ArgumentParser()
parser.add_argument('--seconds', type=int, default=28800)
args = parser.parse_args()
if args.seconds < 10:
    parser.error('--seconds must be at least 10')
root = pathlib.Path(__file__).resolve().parent.parent
binary = root / 'target/release/quota-pulse'
if not binary.exists():
    raise SystemExit('Build first: cargo build --release --locked')

def dbus(dest, path, method, *params):
    return subprocess.check_output(['gdbus', 'call', '--session', '--dest', dest,
        '--object-path', path, '--method', method, *params], stderr=subprocess.DEVNULL, text=True)

def memory(pid):
    try:
        text = pathlib.Path(f'/proc/{pid}/status').read_text()
        return int(re.search(r'VmRSS:\s+(\d+)', text).group(1))
    except (FileNotFoundError, AttributeError):
        return 0

def ticks(pid):
    fields = pathlib.Path(f'/proc/{pid}/stat').read_text().split()
    return int(fields[13])+int(fields[14])

with tempfile.TemporaryDirectory(prefix='quota-pulse-soak-') as tmp:
    tmp = pathlib.Path(tmp)
    home = tmp / 'data/quota-pulse/providers/openai/codex-home'
    home.mkdir(parents=True)
    (home / '_scenario.json').write_text(json.dumps({'signed_in': True}))
    config = tmp / 'config.toml'
    config.write_text('refresh_interval_seconds = 10\ncodex_path = '+json.dumps(str(root/'tests/fixtures/fake_codex.py'))+'\n')
    env = dict(os.environ, XDG_DATA_HOME=str(tmp/'data'), CODEX_HOME=str(home), CLAUDE_CONFIG_DIR=str(tmp/'claude'))
    with (tmp/'application.log').open('w+') as log:
        app = subprocess.Popen([str(binary), '--config', str(config)], env=env, stdout=log, stderr=log)
        name = f'org.kde.StatusNotifierItem-{app.pid}-1'
        deadline = time.monotonic()+8
        ready = False
        try:
            while time.monotonic() < deadline:
                try:
                    title = dbus(name, '/StatusNotifierItem', 'org.freedesktop.DBus.Properties.Get', 'org.kde.StatusNotifierItem', 'Title')
                    if '83%' in title:
                        ready = True
                        break
                except subprocess.CalledProcessError:
                    pass
                time.sleep(.1)
            assert ready, 'initial quota should appear'
            start, start_ticks = time.monotonic(), ticks(app.pid)
            peak = 0
            children = set()
            while time.monotonic()-start < args.seconds:
                assert app.poll() is None, 'application must stay alive'
                assert '83%' in dbus(name, '/StatusNotifierItem', 'org.freedesktop.DBus.Properties.Get', 'org.kde.StatusNotifierItem', 'Title')
                peak = max(peak, memory(app.pid))
                task_children = set()
                for task in pathlib.Path(f'/proc/{app.pid}/task').iterdir():
                    task_children.update((task/'children').read_text().split())
                children.update(task_children)
                assert len(task_children) == 1, 'one persistent provider subprocess expected'
                time.sleep(max(0, min(5, args.seconds-(time.monotonic()-start))))
            assert len(children) == 1, 'healthy provider must not be respawned'
            assert peak < 30*1024, 'main application RSS target: below 30 MiB'
            cpu = 100*(ticks(app.pid)-start_ticks)/os.sysconf('SC_CLK_TCK')/(time.monotonic()-start)
            provider_rss = max(map(lambda p: memory(int(p)), children))
            print(json.dumps({'seconds': args.seconds, 'main_peak_rss_kib': peak, 'main_average_cpu_percent': round(cpu,3), 'provider_rss_kib': provider_rss, 'provider_processes': len(children)}, indent=2), flush=True)
        finally:
            app.send_signal(signal.SIGTERM)
            try:
                app.wait(timeout=15)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
        assert app.returncode == 0, 'graceful shutdown expected'
        assert (home/'_stopped').exists(), 'provider shutdown expected'
