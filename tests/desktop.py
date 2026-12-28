"""Isolated Windows desktop checks. Optional --book uses a verified copy of the Python manual."""
import hashlib
import json
import os
import pathlib
import re
import shutil
import sqlite3
from contextlib import closing
import subprocess
import sys
import tempfile
import time
import urllib.request

project=pathlib.Path(__file__).resolve().parents[1]
release=project/'target/release'
exe=release/'offline-vault.exe'
desktop=project/'desktop/target/release/vault-desktop.exe'
flags=subprocess.CREATE_NO_WINDOW
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from desktop_session import begin, local_client

def startup(path):
    proc=subprocess.Popen([exe,'--desktop-host','--root',path/'Archive','--state',path/'Settings'],
        stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,creationflags=flags,text=True)
    proc.access=begin(proc)
    return proc

def pipe_test(path):
    kit=path/'Archive/Kit'
    kit.mkdir(parents=True)
    shutil.copyfile(project/'assets/catalog.json',kit/'catalog.json')
    proc=startup(path)
    try:
        line=proc.stdout.readline().strip()
        assert re.fullmatch(r'VAULT_READY \d+\.\d+\.\d+(?:\+[\w.-]+)? http://127\.0\.0\.1:[0-9]+',line),line
        origin=line.split()[-1]
        def request(name,**params):
            req=urllib.request.Request(origin+'/api/'+name)
            if params:
                req.data=json.dumps(params).encode()
                for k,v in [('Origin',origin),('X-Vault',catalog['key']),('Content-Type','application/json')]:
                    req.add_header(k,v)
            with local_client(origin,proc.access).open(req,timeout=8) as response:
                return json.load(response)
        catalog=request('catalog')
        assert request('status')['mode']=='offline' and request('jobs')==[]
        other=startup(path)
        out,err=other.communicate('',timeout=10)
        assert other.returncode and 'already open' in err and 'VAULT_READY' not in out,(out,err)
        def send(command):
            proc.stdin.write(command+'\n')
            proc.stdin.flush()
            return proc.stdout.readline().strip()
        assert send('UNKNOWN')=='VAULT_UNKNOWN'
        big=next(t for t in catalog['items'] if len(t['files'])==1 and 700_000_000<t['bytes']<1_550_000_000)
        testfile=path/'Archive'/big['files'][0]['path']
        testfile.parent.mkdir(parents=True,exist_ok=True)
        with testfile.open('xb') as fp:
            fp.truncate(big['bytes'])
        request('action',action='verify',ids=[big['id']])
        assert send('CLOSE')=='VAULT_BUSY'
        request('action',action='pause')
        for _ in range(80):
            if not request('status')['job']['active']:
                break
            time.sleep(.1)
        # No desktop receiver here. Intercept signals without displaying or sounding anything.
        sample=next(t for t in catalog['items'] if t['id']=='devdocs-6')
        file=path/'Archive'/sample['files'][0]['path']
        file.parent.mkdir(parents=True,exist_ok=True)
        file.write_bytes(b'fixture')
        def fail_check(signal=False):
            request('action',action='verifySmart',ids=[sample['id']])
            for _ in range(100):
                data=request('status')
                if not data['job']['active']:
                    break
                time.sleep(.1)
            assert not data['job']['active'] and data['job']['error']
            # A command after the finished job also waits for its gate.
            snap=request('action',action='alerts',op='save',value=request('catalog')['ui']['notificationSettings'])
            assert snap['issues']
            report=send('UNKNOWN')
            if signal:
                assert report==f"VAULT_ALERT {data['job']['seq']} verify error 7",report
                assert proc.stdout.readline().strip()=='VAULT_UNKNOWN'
            else:
                assert report=='VAULT_UNKNOWN',report
        prefs=catalog['ui']['notificationSettings']
        assert catalog['desktop'] and not any(prefs[k] for k in ['banner','flash','sound','quiet','until'])
        fail_check()
        enabled=dict(prefs,banner=True,flash=True,sound=True)
        assert request('action',action='alerts',op='save',value=enabled)==enabled
        fail_check(True)
        mute=request('action',action='alerts',op='snooze',minutes=60)
        assert abs(mute['until']-int(time.time())-3600)<=3
        fail_check()
        assert send('CLOSE')=='VAULT_CLOSING'
        assert proc.wait(timeout=10)==0
        proc=startup(path)
        origin=proc.stdout.readline().strip().split()[-1]
        catalog=request('catalog')
        assert catalog['ui']['notificationSettings']==mute and send('UNKNOWN')=='VAULT_UNKNOWN'
        assert request('action',action='alerts',op='snooze',minutes=0)==enabled
        # The guide now asks its window to close. It cannot skip pending saves.
        assert request('action',action='quit')['ok']
        assert proc.stdout.readline().strip()=='VAULT_REQUEST_CLOSE'
        assert proc.poll() is None and request('status')['mode']=='offline'
        assert send('CLOSE')=='VAULT_CLOSING'
        print('Desktop alerts off by default. Opt-in failure, snooze, restart and no replay passed.',flush=True)
        assert proc.wait(timeout=10)==0
        print('Second writer refused, close blocked during verification and normal close passed.',flush=True)
    finally:
        if proc.poll() is None:
            proc.stdin.close()
            proc.wait(timeout=25)
    # Simulate a lost window by closing the private pipe, without an HTTP quit.
    proc=startup(path)
    try:
        line=proc.stdout.readline().strip()
        assert line.startswith('VAULT_READY ') and line.split()[-1].startswith('http://127.0.0.1:')
        origin=line.split()[-1]
        catalog=request('catalog')
        request('action',action='save',key='saved',value=['wiki'])
        request('action',action='verify',ids=[big['id']])
        running=request('status')['job']
        assert running['active'] and running['verify']
    finally:
        proc.stdin.close()
        assert proc.wait(timeout=25)==0
    db=path/'Settings/vault.sqlite'
    with closing(sqlite3.connect(db.as_uri()+'?mode=ro',uri=True)) as conn:
        assert conn.execute('pragma integrity_check').fetchone()==('ok',)
    proc=startup(path)
    try:
        line=proc.stdout.readline().strip()
        assert line.startswith('VAULT_READY ') and line.split()[-1].startswith('http://127.0.0.1:')
        origin=line.split()[-1]
        catalog=request('catalog')
        state=request('status')
        assert catalog['ui']['saved']==['wiki'] and state['mode']=='offline'
        assert not state['job']['active'] and state['last']['seq']==running['seq']
        assert state['last']['state']=='paused' and state['last']['ids']==[big['id']]
        assert send('CLOSE')=='VAULT_CLOSING'
    finally:
        proc.stdin.close()
        assert proc.wait(timeout=25)==0
    print('Desktop pipe loss paused verification. Database integrity, queue and favorite survived reopen.',flush=True)

def window_test(path):
    package=path/'Desktop test - portable'
    app=package/'App'
    app.mkdir(parents=True)
    target=package/'Offline Vault.exe'
    shutil.copyfile(desktop,target)
    shutil.copyfile(exe,app/'OfflineVault.exe')
    for row in (project/'native/runtime.sha256').read_text().splitlines():
        digest,name=row.split()
        shutil.copyfile(release/name,app/name)
        assert hashlib.sha256((app/name).read_bytes()).hexdigest().upper()==digest
    flag='--self-test-reader' if '--book' in sys.argv else '--self-test'
    env=os.environ.copy()
    if '--book' in sys.argv:
        env.setdefault('OFFLINE_VAULT_TEST_ROOT',r'X:\OfflineVault')
    result=subprocess.run([target,flag],capture_output=True,text=True,timeout=70,creationflags=flags,env=env)
    print(result.stdout,result.stderr,flush=True)
    assert result.returncode==0 and 'Vault desktop passed' in result.stdout
    assert not any((app/n).exists() for n in ['State','PreviewState'])
    with (app/'OfflineVault.exe').open('ab') as f:
        f.write(b'fixture')
    result=subprocess.run([target,'--self-test'],capture_output=True,text=True,timeout=40,creationflags=flags)
    assert result.returncode!=0 and 'does not match' in result.stderr,result
    print('Changed service executable rejected without launch.',flush=True)

with tempfile.TemporaryDirectory(prefix='vault-desktop-test-') as tmp:
    root=pathlib.Path(tmp)
    if sys.argv[1:] in (['--window'],['--window','--book']):
        window_test(root)
    elif len(sys.argv)==1:
        pipe_test(root)
    else:
        raise SystemExit('Expected no options or --window')
