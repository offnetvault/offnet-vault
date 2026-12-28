"""An empty archive and two disposable previews. No network except this process's loopback."""
import json
import pathlib
import shutil
import socket
import sqlite3
import subprocess
import tempfile
import time
import urllib.request
import sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from browser_access import browser_client

project=pathlib.Path(__file__).resolve().parents[1]
exe=project/'target'/'release'/'offline-vault.exe'
client=None

def run(folder, check):
    with socket.socket() as port:
        port.bind(('127.0.0.1',0))
        origin='http://127.0.0.1:'+str(port.getsockname()[1])
    proc=subprocess.Popen([exe,'--preview','--port',origin.rsplit(':',1)[1],
        '--root',folder/'root','--state',folder/'settings'],
        stdout=subprocess.PIPE,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    client=browser_client(proc,origin)
    def get(name):
        with client.open(origin+'/api/'+name,timeout=5) as r:
            return json.load(r)
    def action(name,**kwargs):
        req=urllib.request.Request(origin+'/api/action',json.dumps(dict(action=name,**kwargs)).encode(),
            headers={'Origin':origin,'X-Vault':cat['key'],'Content-Type':'application/json'})
        with client.open(req,timeout=5) as r:
            return json.load(r)
    try:
        for _ in range(100):
            assert proc.poll() is None
            try:
                cat=get('catalog')
                break
            except OSError:
                time.sleep(.05)
        else:
            raise RuntimeError('Preview unavailable')
        status=get('status')
        assert status['preview'] and status['mode']=='offline'
        assert status['last'] is None and not status['job']['active']
        assert pathlib.Path(status['root']).resolve()==(folder/'root').resolve()
        check(cat,action,get)
        assert get('jobs')==[]
        action('quit')
        proc.wait(timeout=5)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=7)

article={'id':'wiki','title':'First title','path':'A/Test'}
def first(cat,action,get):
    assert cat['ui']==dict(notificationSettings=dict(finished=True,issues=True,
        flash=False,banner=False,sound=False,quiet=False,start=1320,end=480,until=0))
    assert get('discover')['searches']==[]
    action('mergePrefs',value=dict(saved=['q38'],articles=[article],pick=['books'],view='list',light=False))
    updated=action('mergePrefs',value=dict(saved=['q38','wiki'],articles=[dict(article,title='Second title')],pick=['books','wiki']))
    assert updated==dict(saved=['q38','wiki'],articles=[article],pick=['books','wiki'])

def second(cat,action,get):
    ui=cat['ui']
    assert ui['articles']==[article] and ui['saved']==['q38','wiki']
    assert ui['pick']==['books','wiki'] and 'lastQueue' not in ui
    assert ui['view']=='list' and ui['light'] is False
    feed=get('discover')
    assert feed['extras']==[]
    rows={family['name']:[e for e in family['entries'] if 'id' not in e] for family in feed['generations']}
    assert [x['version'] for x in rows['Qwen']]==['5.6','5.6','3.10']
    assert rows['Qwen'][0]['at']==200 and rows['Qwen'][1]['conversion']
    assert rows['Qwen Coder'][0]['version']=='6'
    assert sum(map(len,rows.values()))==4

with tempfile.TemporaryDirectory(prefix='ov-settings-') as temp:
    folder=pathlib.Path(temp)
    kit=folder/'root'/'Kit'
    kit.mkdir(parents=True)
    shutil.copyfile(project/'assets'/'catalog.json',kit/'catalog.json')
    run(folder,first)
    # Synthetic provider snapshots inserted only into the stopped test service.
    snapshots=[
        dict(kind='models',term='Qwen',at=100,items=[dict(repo='Qwen/Qwen5.6-27B')]),
        dict(kind='github',term='example',at=400,items=[dict(repo='Qwen/Qwen9-27B')]),
        dict(kind='models',term='',at=200,items=[dict(repo=name) for name in [
            'Qwen/Qwen5.6-27B','Qwen/Qwen3.10-4B','Qwen/Qwen6-Coder-12B',
            'unsloth/Qwen5.6-27B-GGUF','other/Qwen7-27B','Qwen/Qwen8-Lora',
            'Qwen/Qwen3.8-27B']])]
    db=sqlite3.connect(folder/'settings'/'vault.sqlite')
    try:
        with db:
            db.execute("INSERT OR REPLACE INTO kv(k,v) VALUES('searches',?)",(json.dumps(snapshots),))
    finally:
        db.close()
    run(folder,second)
    print('Offline generations, saved settings, missing book, unchanged jobs and restart passed.')
