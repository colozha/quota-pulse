#!/usr/bin/env python3
"""Private synthetic unit state; never contacts the real systemd manager."""
import os, pathlib, sys

root = pathlib.Path(os.environ['QUOTA_PULSE_TEST_UNIT_DIR'])
args = sys.argv[1:]
assert args[0] == '--user' and '--now' not in args
with (root / 'unit.calls').open('a') as calls:
    calls.write(' '.join(args) + '\n')
mode = (root / 'unit.mode').read_text() if (root / 'unit.mode').exists() else ''
if mode == 'missing':
    sys.exit(4)
if args[1] == 'show':
    print((root / 'unit.state').read_text())
elif mode == 'fail':
    sys.exit(1)
else:
    assert args[1] in ('enable', 'disable')
    (root / 'unit.state').write_text('enabled' if args[1] == 'enable' else 'disabled')
