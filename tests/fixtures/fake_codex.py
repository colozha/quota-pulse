#!/usr/bin/env python3
"""Synthetic account server: never opens a browser or contacts OpenAI."""
import json, os, pathlib, signal, subprocess, sys, time

home = pathlib.Path(os.environ['CODEX_HOME'])
scenario_file = home / '_scenario.json'
scenario = json.loads(scenario_file.read_text()) if scenario_file.exists() else {}
mode = scenario.get('mode', 'normal')
signed_in = scenario.get('signed_in', False) or (home / 'auth.json').exists()
quota = json.loads((pathlib.Path(__file__).parent / 'rate_limits.json').read_text())
private_env = not any(k.startswith('CODEX_') and k not in ('CODEX_HOME', 'CODEX_CA_CERTIFICATE') or k == 'OPENAI_API_KEY' for k in os.environ)

def emit(value):
    print(json.dumps(value), flush=True)

def notify(method, **params):
    emit({'method': method, 'params': params})

def finish(*_):
    (home / '_stopped').write_text('yes')
    sys.exit(0)

signal.signal(signal.SIGTERM, finish)
if mode == 'descendant':
    child = subprocess.Popen([sys.executable, '-c', 'import signal,time;signal.signal(signal.SIGTERM,signal.SIG_IGN);time.sleep(600)'])
    (home / '_grandchild.pid').write_text(str(child.pid))
    time.sleep(.05)

initialized = False
for line in sys.stdin:
    if scenario_file.exists():
        mode = json.loads(scenario_file.read_text()).get('mode', 'normal')
    request = json.loads(line)
    method, rid = request['method'], request.get('id')
    with (home / '_requests.jsonl').open('a') as log:
        log.write(json.dumps({'method': method, 'id': rid}) + '\n')
    if 'jsonrpc' in request:
        emit({'id': rid, 'error': {'code': -32600, 'message': 'unexpected header'}})
        continue
    if method == 'initialize':
        (home / '_argv.json').write_text(json.dumps(sys.argv[1:]))
        emit({'id': rid, 'result': {'privateHome': str(home), 'privateEnv': private_env}})
        continue
    if method == 'initialized':
        initialized = True
        continue
    if not initialized:
        emit({'id': rid, 'error': {'code': -32600, 'message': 'not initialized'}})
        continue
    if method == 'account/read':
        if not private_env:
            emit({'id': rid, 'error': {'code': 401, 'message': 'inherited auth'}})
            continue
        account = {'type': 'chatgpt', 'email': scenario.get('email', 'synthetic@example.com'), 'planType': 'plus'} if signed_in else None
        if mode == 'api_key': account = {'type': 'apiKey'}
        emit({'id': rid, 'result': {'account': account, 'requiresOpenaiAuth': True}})
    elif method == 'account/login/start':
        url = 'https://auth.openai.com/authorize?state=synthetic-private-state'
        if mode == 'bad_url': url = 'file:///tmp/unsafe'
        emit({'id': rid, 'result': {'type': 'chatgpt', 'loginId': 'synthetic-login', 'authUrl': url}})
        if mode == 'login_success':
            signed_in = True
            (home / 'auth.json').write_text('{"synthetic": true}')
            notify('account/login/completed', loginId='synthetic-login', success=True, error=None)
            notify('account/updated', authMode='chatgpt', planType='plus')
    elif method == 'account/login/cancel':
        emit({'id': rid, 'result': {'status': 'canceled'}})
        notify('account/login/completed', loginId=request['params']['loginId'], success=False, error='synthetic cancel')
    elif method == 'account/logout':
        signed_in = False
        (home / 'auth.json').unlink(missing_ok=True)
        emit({'id': rid, 'result': {}})
        notify('account/updated', authMode=None, planType=None)
    elif method == 'account/rateLimits/read':
        count_file = home / '_quota_count'
        count_file.write_text(str(int(count_file.read_text() if count_file.exists() else '0') + 1))
        if mode == 'timeout': continue
        if mode == 'delayed': time.sleep(.2)
        if mode == 'malformed': print('{not-json', flush=True); continue
        if mode == 'crash': sys.exit(3)
        if mode == 'expired':
            emit({'id': rid, 'error': {'code': 401, 'message': 'token expired sk-synthetic-secret', 'data': {'accessToken': 'synthetic-secret'}}})
            continue
        if mode == 'network':
            emit({'id': rid, 'error': {'code': -1, 'message': 'network unavailable'}})
            continue
        if mode == 'no_result': emit({'id': rid}); continue
        emit({'id': rid, 'result': quota})
        if mode == 'partial':
            notify('account/rateLimits/updated', rateLimits={'limitId': 'codex', 'primary': {'usedPercent': 31, 'windowDurationMins': None}, 'secondary': None, 'credits': None})
    else:
        emit({'id': rid, 'error': {'code': -32601, 'message': 'unsupported method'}})
