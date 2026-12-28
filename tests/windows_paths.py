"""Windows setup regression checks in disposable paths only. No drive discovery launches."""
import argparse
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
from setup import EXE, PROJECT, choice, confirm, service


def deep_profile(base, exe, length, op):
    # Use a short library path and vary just the app's state directory.
    label = 'state-'+str(length)
    prefix = base/label
    tail = Path('profiles/Vaults')/('0'*64)/'vault.sqlite'
    width = length-len(str(prefix/tail))-1
    assert 1 < width < 245
    app = prefix/('x'*width)
    app.mkdir(parents=True)
    lib = base/('library-'+str(length))
    if op=='open':
        # Simulate a previous attempt which published a catalog, but no profile.
        (lib/'Kit').mkdir(parents=True)
        shutil.copyfile(PROJECT/'assets/catalog.json', lib/'Kit/catalog.json')
        (lib/'Kit/independent.lock').touch()
        (lib/'example.txt').write_bytes(b'Keep my file')
    with service(app, exe=exe) as (call, _):
        key = call('setup')['key']
        review = call('setup', choice(lib,op), key)
        assert not (app/'profiles/Vaults').exists()
        result = call('setup', confirm(review['token'],True), key)
        assert result['restore'] == (op=='restore')
        cat = call('catalog')
        profile = cat['settingsFile']
        assert len(profile)==length and not profile.startswith('\\\\?\\')
        assert Path(profile).is_relative_to(app/'profiles/Vaults')
        assert call('status')['mode']=='offline' and not call('jobs')
        call('action',dict(action='save',key='saved',value=['wiki']),cat['key'])
    with service(app, exe=exe) as (call, _):
        cat = call('catalog')
        assert cat['settingsFile']==profile and cat['ui']['saved']==['wiki']
        assert Path(call('status')['root'])==lib and not call('jobs')
    entries = list((app/'profiles/Vaults').iterdir())
    assert entries == [Path(profile).parent], 'The settings check must remove its scratch data'
    if op=='open':
        assert (lib/'example.txt').read_bytes()==b'Keep my file'
    print(length,op,'offline, saved preferences, reopen and cleanup passed.',flush=True)


def blocked(base, exe):
    app = base/'blocked'
    state = app/'profiles'
    state.mkdir(parents=True)
    for op in ('create','restore','open'):
        lib = base/('blocked-'+op)
        if op=='open':
            (lib/'Kit').mkdir(parents=True)
            shutil.copyfile(PROJECT/'assets/catalog.json',lib/'Kit/catalog.json')
        if op=='restore':
            lib.mkdir()
        with service(app, '--setup', exe=exe) as (call, _):
            key = call('setup')['key']
            review = call('setup',choice(lib,op),key)
            # A conflicting file appears between review and confirmation.
            (state/'Vaults').write_bytes(b'keep')
            error = call('setup',confirm(review['token']),key,400)
            assert 'could not save settings' in json.loads(error)['error']
            assert (state/'Vaults').read_bytes()==b'keep' and not (state/'last-vault.json').exists()
            if op=='create':
                assert not lib.exists()
            if op=='restore':
                assert not list(lib.iterdir())
            if op=='open':
                assert (lib/'Kit/catalog.json').read_bytes()==(PROJECT/'assets/catalog.json').read_bytes()
                assert not (lib/'Kit/independent.lock').exists()
            (state/'Vaults').rename(state/('conflict-'+op))
            call('setup',confirm(review['token']),key,400)
    with service(app,exe=exe) as (call,_):
        key=call('setup')['key']
        vault=base/'Another library'
        token=call('setup',choice(vault),key)['token']
        (state/'last-vault.json').mkdir()
        call('setup',confirm(token),key,400)
        assert not vault.exists()
        (state/'last-vault.json').rename(state/'blocked-recent')
        retry=call('setup',choice(vault),key)['token']
        call('setup',confirm(retry),key)
        assert call('status')['mode']=='offline'
    print('Blocked settings, no library writes, one-use approval and retry passed.')


def unicode_folder(base, exe):
    app=base/'international'
    app.mkdir()
    # Distinguish UTF-16 length from UTF-8 byte length. Include a surrogate pair.
    root=base/('文'*(180-len(str(base))-3)+'🌍')
    assert len(str(root).encode('utf-16le'))==360
    with service(app, exe=exe) as (call, _):
        key=call('setup')['key']
        error=call('setup',choice(str(root)+'x'),key,400)
        assert '180' in json.loads(error)['error'] and not root.exists()
        token=call('setup',choice(root),key)['token']
        call('setup',confirm(token, True),key)
        assert Path(call('status')['root'])==root
    with service(app,exe=exe) as (call,_):
        assert Path(call('status')['root'])==root
    print('180 UTF-16 units accepted intact, 181 rejected before creation.')


def preview(base, source):
    # Only the matched service and its six libraries in a disposable deep App.
    program=base/('Preview test '+'x'*110)
    app=program/'App'
    app.mkdir(parents=True)
    target=app/'OfflineVault.exe'
    shutil.copyfile(source,target)
    for row in (PROJECT/'native/runtime.sha256').read_text().splitlines():
        name=row.split()[1]
        shutil.copyfile(source.with_name(name),app/name)
    lib=base/'Preview library'
    with service(program,exe=target,default=True) as (call,_):
        key=call('setup')['key']
        token=call('setup',choice(lib),key)['token']
        call('setup',confirm(token,True),key)
        cat=call('catalog')
        call('action',dict(action='save',key='saved',value=['books']),cat['key'])
    with service(program,'--preview',exe=target,default=True) as (call,_):
        view=call('catalog')
        assert call('status')['preview'] and not view['ui'].get('saved')
        assert len(view['settingsFile'])>260 and Path(view['settingsFile']).is_relative_to(app/'PreviewState')
        call('setup',status=404)
        call('setup',dict(action='reviewForget'),view['key'],404)
    with service(program,exe=target,default=True) as (call,_):
        assert call('catalog')['ui']['saved']==['books'] and call('status')['mode']=='offline'
    profiles = [Path('\\\\?\\'+s['settingsFile']) for s in (cat,view)]
    before = [p.read_bytes() for p in profiles]
    with service(program,'--setup',exe=target,default=True) as (call,_):
        key=call('setup')['key']
        token=call('setup',dict(action='reviewForget'),key)['token']
        call('setup',dict(action='confirmForget',token=token,approved=True),key)
        assert not call('setup')['last']
    assert [p.read_bytes() for p in profiles] == before
    with service(program,exe=target,default=True) as (call,_):
        key=call('setup')['key']
        token=call('setup',choice(lib,'open'),key)['token']
        call('setup',confirm(token),key)
        assert call('catalog')['ui']['saved']==['books']
    with service(program,'--preview',exe=target,default=True) as (call,_):
        assert call('catalog')['settingsFile']==view['settingsFile']
    print('Standalone deep App folder, forget and both profiles preserved through reopen.')


if __name__ == '__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--kit',action='store_true')
    args=parser.parse_args()
    assert os.name=='nt'
    version=tomllib.loads((PROJECT/'Cargo.toml').read_text())['package']['version']
    exe=PROJECT/'dist'/f'Offline-Vault-{version}-Windows-x64/App/OfflineVault.exe' if args.kit else EXE
    local=PROJECT/'local'
    local.mkdir(exist_ok=True)
    # Python cleanup also needs extended paths. Supply ordinary paths to Vault.
    with tempfile.TemporaryDirectory(prefix='pc-path-',dir='\\\\?\\'+str(local)) as folder:
        temp=Path(folder.removeprefix('\\\\?\\'))
        assert temp.parent==local
        for length,op in [(239,'create'),(240,'create'),(256,'restore'),(260,'open'),(300,'create')]:
            deep_profile(temp,exe,length,op)
        blocked(temp,exe)
        unicode_folder(temp,exe)
        preview(temp,exe)
