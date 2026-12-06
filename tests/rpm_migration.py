#!/usr/bin/env python3
"""Run only inside a disposable container with Quota Pulse RPM installed.
Replaces its panel with a CLI observer; all accounts and systemctl calls are synthetic.
"""
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import tempfile
import time

assert Path('/run/.containerenv').exists(), 'This check must not run on the host'
ROOT = Path('/workspace')
panel = Path('/usr/bin/quota-pulse-panel')
panel.write_text('''#!/usr/bin/python3
import json,os,sys
from pathlib import Path
Path(os.environ['TEST_HOME']).joinpath('panel.json').write_text(json.dumps(sys.argv[1:]))
''')
panel.chmod(0o755)
SYSTEMCTL = '''#!/usr/bin/python3
import os,sys,subprocess,signal
from pathlib import Path
home=Path(os.environ['TEST_HOME']); args=sys.argv[2:]; action=args[0]
with (home/'calls').open('a') as f: f.write(' '.join(args)+'\\n')
if action=='show': print((home/'state').read_text().strip())
elif action in ('enable','disable'): (home/'state').write_text('enabled' if action=='enable' else 'disabled')
elif action=='stop':
 if (home/'pid').exists():
  try: os.kill(int((home/'pid').read_text()),signal.SIGTERM)
  except ProcessLookupError: pass
elif action=='daemon-reload':
 if (home/'fail-reload').exists():
  (home/'fail-reload').unlink(); sys.exit(1)
elif action=='start':
 unit=home/'.config/systemd/user/quota-pulse.service'
 if unit.exists(): sys.exit(0) # rollback restores the synthetic old service
 if not (home/'pid').exists():
  child=subprocess.Popen(['/usr/bin/quota-pulse'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
  (home/'pid').write_text(str(child.pid))
else: sys.exit(1)
'''

def case(enabled, conflict=False, rollback=False):
    with tempfile.TemporaryDirectory(prefix='quota-rpm-') as folder:
        home = Path(folder)
        runtime = home / 'nvm/bin'
        runtime.mkdir(parents=True)
        shutil.copy2(ROOT/'tests/fixtures/fake_codex.py', runtime/'codex')
        shutil.copy2(ROOT/'tests/fixtures/rate_limits.json', runtime/'rate_limits.json')
        (runtime/'codex').chmod(0o755)
        private = home/'.local/share/quota-pulse/providers/openai/codex-home'
        private.mkdir(parents=True)
        credentials = b'{"synthetic":true,"preserve":"session"}'
        (private/'auth.json').write_bytes(credentials)
        (private/'_scenario.json').write_text(json.dumps({'signed_in': True}))
        unit = home/'.config/systemd/user/quota-pulse.service'
        unit.parent.mkdir(parents=True)
        original = (ROOT/'packaging/quota-pulse.service.in').read_text().replace('@RUNTIME_PATH@',f'{runtime}:/usr/bin')
        if conflict: original = original.replace('RestartSec=3','RestartSec=9')
        unit.write_text(original)
        for name in ['quota-pulse','quota-pulse-panel']:
            binary=home/'.local/bin'/name
            binary.parent.mkdir(parents=True,exist_ok=True)
            binary.write_text('synthetic previous executable')
        (home/'state').write_text('enabled' if enabled else 'disabled')
        fakebin = home/'test-bin'
        fakebin.mkdir()
        (fakebin/'systemctl').write_text(SYSTEMCTL)
        (fakebin/'systemctl').chmod(0o755)
        if rollback: (home/'fail-reload').touch()
        env = {**os.environ,'HOME':str(home),'TEST_HOME':str(home),'PATH':f'{fakebin}:/usr/bin:/bin'}
        for key in ['XDG_CONFIG_HOME','XDG_DATA_HOME','XDG_STATE_HOME']:
            env.pop(key,None)
        result=subprocess.run(['dbus-run-session','--','/usr/bin/quota-pulse','--open'],env=env,capture_output=True,timeout=30)
        args=json.loads((home/'panel.json').read_text())
        assert (private/'auth.json').read_bytes()==credentials
        assert (home/'state').read_text()==('enabled' if enabled else 'disabled')
        if conflict or rollback:
            assert result.returncode!=0 and args[0]=='--setup-error'
            assert unit.read_text()==original
            assert (home/'.local/bin/quota-pulse').exists()
            if conflict: assert not (home/'calls').exists()
        else:
            assert result.returncode==0, result.stderr.decode()
            assert args==[]
            assert not unit.exists()
            backups=list((home/'.local/state/quota-pulse').glob('migration-*'))
            assert len(backups)==1
            assert (backups[0]/'quota-pulse.service').read_text()==original
            assert (backups[0]/'quota-pulse').read_text()=='synthetic previous executable'
            config=(home/'.config/quota-pulse/config.toml').read_text()
            assert str(runtime/'codex') in config
            assert not (home/'.local/bin/quota-pulse').exists()
            assert '--now' not in (home/'calls').read_text()
        if (home/'pid').exists():
            pid = int((home/'pid').read_text())
            try: os.kill(pid, signal.SIGTERM)
            except ProcessLookupError: pass
            # The daemon is adopted by PID 1; wait for its provider to finish writing.
            deadline = time.monotonic() + 10
            while time.monotonic() < deadline:
                try: state = Path(f'/proc/{pid}/stat').read_text().split(') ', 1)[1].split()[0]
                except FileNotFoundError: break
                if state == 'Z': break
                time.sleep(.02)
            else: raise AssertionError('synthetic migration daemon did not terminate')

for enabled in [False,True]: case(enabled)
case(True,conflict=True)
case(True,rollback=True)
print('RPM migration: enabled/disabled preserved; auth intact; conflicts untouched; rollback verified')
