"""First launch and local state checks. All libraries, paths and profiles are temporary."""
from contextlib import closing
import json
import os
from pathlib import Path
import shutil
import sqlite3
import stat
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
from program import EXE, KIT, PROJECT, SERVICE, WINDOWS
from setup import choice, confirm, service


def redirect(name, folder):
    if WINDOWS:
        import _winapi
        _winapi.CreateJunction(str(folder), str(name))
    else:
        name.symlink_to(folder)


def forget_location(temp, exe):
    state = temp/'profiles'
    record = state/'last-vault.json'
    original = record.read_bytes()
    entry = json.loads(original)
    vault = Path(entry['path'])
    db = state/'Vaults'/entry['id']/'vault.sqlite'
    (vault/'unfinished.part').write_bytes(b'partial')
    (state/'private-export.txt').write_text('keep')
    review = dict(action='reviewForget')

    def approve(token):
        return dict(action='confirmForget', approved=True, token=token)

    def untouched():
        return {p.relative_to(temp):p.read_bytes() for p in temp.rglob('*')
                if p.is_file() and p.name not in ('instance.lock','last-vault.json')}

    before = untouched()
    with service(temp, exe=exe) as (call, _):
        config = call('setup')
        key = config['key']
        assert config['canForget'] and not config['unavailable']
        ask = lambda: call('setup', review, key)['token']
        call('setup', review, status=403)
        call('setup', dict(review, path=str(db)), key, 400)
        token = ask()
        call('setup', dict(action='cancel', token=token), key)
        call('setup', approve(token), key, 400)
        for attempt in [lambda t:dict(approve(t),approved=False), confirm,
                        lambda t:dict(approve(t), path=str(db)), lambda t:approve('wrong')]:
            token = ask()
            call('setup', attempt(token), key, 400)
            call('setup', approve(token), key, 400)
        token = call('setup', choice(vault,'open'), key)['token']
        call('setup', approve(token), key, 400)
        token = ask()
        ask()
        call('setup', approve(token), key, 400)
        assert record.read_bytes() == original
        token = ask()
        moved = state/'older.json'
        record.rename(moved)
        assert not call('setup')['canForget']
        call('setup', approve(token), key, 400)
        moved.rename(record)
        token = ask()
        record.rename(moved)
        shutil.copy2(moved, record)  # Same bytes and timestamp, but another file.
        call('setup', approve(token), key, 400)
        assert record.read_bytes() == original
        moved.replace(record)
        token = ask()
        record.write_text(json.dumps(dict(entry,automatic=True)))
        call('setup', approve(token), key, 400)
        assert json.loads(record.read_bytes())['automatic']
        record.write_bytes(original)
        record.chmod(stat.S_IREAD)
        try:
            assert not call('setup')['canForget']
            call('setup', review, key, 400)
        finally:
            record.chmod(stat.S_IREAD | stat.S_IWRITE)
        if WINDOWS:
            token = ask()
            with record.open('rb') as locked:
                call('setup', approve(token), key, 400)
                assert locked.read() == original
            call('setup', approve(token), key, 400)
        token = ask()
        os.link(record, moved)
        assert not call('setup')['canForget']
        call('setup', approve(token), key, 400)
        assert moved.read_bytes() == record.read_bytes() == original
        moved.unlink()
        token = ask()
        record.rename(moved)
        redirect(record, vault)
        try:
            assert not call('setup')['canForget']
            call('setup', approve(token), key, 400)
            assert record.is_dir() and record.resolve() == vault
            assert (record/'unfinished.part').read_bytes()==b'partial'
        finally:
            record.rmdir() if WINDOWS else record.unlink()
            moved.rename(record)
        for bad in [b'broken',original+b' '*4096,json.dumps(dict(entry,id='../invalid')).encode(),
                    json.dumps(dict(entry,path=r'\\invalid\share')).encode(),
                    json.dumps(dict(entry,extra=True)).encode()]:
            record.write_bytes(bad)
            invalid = call('setup')
            assert invalid['unavailable'] and not invalid['canForget'] and not invalid['last']
            call('setup', review, key, 400)
            assert record.read_bytes() == bad
        record.write_bytes(original)
        token = ask()
        assert call('setup', approve(token), key) == {'forgotten': True}
        call('setup', approve(token), key, 400)
        call('setup', review, key, 400)
        cleared = call('setup')
        assert not any(cleared[k] for k in ('last','unavailable','canForget'))
    assert not record.exists() and before == untouched()

    for connected in ('unplugged','replaced','connected'):
        with service(temp, exe=exe) as (call, _):
            config = call('setup')
            assert not config['last']
            key = config['key']
            token = call('setup', choice(vault,'open'), key)['token']
            call('setup', confirm(token,True), key)
            cat = call('catalog')
            assert Path(cat['settingsFile']) == db and cat['ui']['saved'] == ['wiki']
            call('setup', status=404)
        before = untouched()
        if connected != 'connected':
            vault.rename(temp/'away')
        if connected == 'replaced':
            (vault/'Kit').mkdir(parents=True)
            shutil.copyfile(PROJECT/'assets/catalog.json',vault/'Kit/catalog.json')
        check = untouched()
        args = ['--setup'] if connected == 'connected' else []
        with service(temp, *args, exe=exe) as (call, _):
            config = call('setup')
            assert config['canForget'] and config['unavailable'] == (connected != 'connected')
            key = config['key']
            details = call('setup', review, key)
            assert details['automatic'] and Path(details['path']) == vault
            call('setup', approve(details['token']), key)
        assert not record.exists() and check == untouched()
        if connected == 'replaced':
            vault.rename(temp/'replacement')
        if connected != 'connected':
            (temp/'away').rename(vault)
        assert all((temp/name).read_bytes() == data for name,data in before.items())
    with service(temp,exe=exe) as (call,_):
        assert call('setup')['last'] is None
    print('Forget with automatic opening on/off, cancellation, stale and invalid records, locks, drive changes and profile reuse passed.')


def headers(client, origin, route):
    with client.open(origin + route, timeout=8) as response:
        assert 'no-store' in response.headers['Cache-Control']
        assert response.headers['Referrer-Policy'] == 'no-referrer'
        assert response.headers['X-Content-Type-Options'] == 'nosniff'
        assert response.headers['X-Frame-Options'] == 'DENY'
        policy = response.headers['Content-Security-Policy']
        assert "default-src 'self'" in policy and "form-action 'none'" in policy
        assert "frame-ancestors 'none'" in policy


def first_start(temp, exe):
    vault = temp/'Test library'
    rejected = temp/'Private unconfirmed folder'
    store = temp/'profiles'
    log = temp/'test-stderr.txt'
    with log.open('wb') as errors, service(temp, exe=exe, errors=errors) as (call, origin):
        headers(call.client, origin, '/')
        headers(call.client, origin, '/api/setup')
        config = call('setup')
        assert config['last'] is None and config['standalone']
        assert not list(store.glob('*.sqlite*'))
        old = config['key']
        unused = call('setup', choice(rejected), old)['token']
        assert not rejected.exists() and not (store/'last-vault.json').exists()
        approved = call('setup', choice(vault), old)['token']
        call('setup', confirm(approved, False), old)
        headers(call.client, origin, '/api/catalog')
        headers(call.client, origin, '/api/status')
        key = call('catalog')['key']
        assert key != old
        assert call('status')['mode'] == 'offline' and not call('jobs')
        assert not call('library')['rows']
        call('action', dict(action='save', key='saved', value=['wiki']), key)
    recent = json.loads((store/'last-vault.json').read_bytes())
    assert set(recent) == {'path', 'id', 'automatic'}
    assert not recent['automatic'] and Path(recent['path']) == vault
    db = store/'Vaults'/recent['id']/'vault.sqlite'
    assert db.is_file()
    with closing(sqlite3.connect(db.as_uri()+'?mode=ro', uri=True)) as conn:
        kv = dict(conn.execute('select k,v from kv'))
        assert Path(kv['archive_path']) == vault and json.loads(kv['ui-saved']) == ['wiki']
        assert conn.execute('select count(*) from transfers').fetchone() == (0,)
    with log.open('ab') as errors, service(temp, exe=exe, errors=errors) as (call, origin):
        again = call('setup')
        assert Path(again['last']) == vault and again['key'] not in (old, key)
        call('catalog', status=404)
        call('setup', choice(rejected), old, 403)
    assert not rejected.exists()
    for f in [log, *store.rglob('*'), *vault.rglob('*')]:
        if f.is_file():
            content = f.read_bytes()
            for secret in [old, unused, approved, key, again['key'], rejected.name]:
                assert secret.encode() not in content and secret.encode('utf-16le') not in content
    print('Offline setup, private headers, manual reopen, saved fields and transient session data passed.')


def history_scope(temp, exe):
    # Reopen a remembered library with a paused reading position and a bookmark.
    temp.mkdir()
    vault = temp/'Reading'
    record = temp/'profiles/last-vault.json'
    article = dict(title='Example', path='A/Example')
    row = dict(id='books', at=123, article=dict(article, position=6000))
    recent = dict(paused=True, rows=[row])
    kept = dict(articles=[dict(article, id='books')], startPage='store')
    with service(temp, exe=exe) as (call, _):
        key = call('setup')['key']
        token = call('setup', choice(vault), key)['token']
        call('setup', confirm(token, True), key)
        key = call('catalog')['key']
        for name, value in dict(kept, libraryRecent=recent).items():
            call('action', dict(action='save', key=name, value=value), key)
    with service(temp, '--setup', exe=exe) as (call, _):
        key = call('setup')['key']
        token = call('setup', dict(action='reviewForget'), key)['token']
        call('setup', dict(action='confirmForget', approved=True, token=token), key)
    assert not record.exists()
    with service(temp, exe=exe) as (call, _):
        setup = call('setup')
        assert not setup['last']
        token = call('setup', choice(vault, 'open'), setup['key'])['token']
        call('setup', confirm(token, True), setup['key'])
        cat = call('catalog')
        assert cat['ui']['libraryRecent'] == recent
        remembered = record.read_bytes()
        cleared = dict(paused=True, rows=[])
        call('action', dict(action='save', key='libraryRecent', value=cleared), cat['key'])
    assert record.read_bytes() == remembered
    with service(temp, exe=exe) as (call, _):
        ui = call('catalog')['ui']
        assert ui['libraryRecent'] == cleared
        assert all(ui[name] == value for name, value in kept.items())
    print('Forgetting the folder kept history. Clearing history kept pause, bookmarks, start page and auto-open.')


def legacy_location(temp, exe):
    # A complete disposable legacy layout beside this executable. No drive probing.
    library = temp/'legacy'
    (library/'Kit').mkdir(parents=True)
    shutil.copyfile(PROJECT/'assets/catalog.json', library/'Kit/catalog.json')
    app = library/'App'
    app.mkdir()
    binary = app/SERVICE
    shutil.copy(exe, binary)
    for line in (PROJECT/'native/runtime.sha256').read_text().splitlines() if WINDOWS else ():
        name = line.split()[1]
        shutil.copyfile(exe.with_name(name), app/name)
    with service(library, '--root', library, exe=binary) as (call, _):
        assert Path(call('status')['root']) == library
    db = library/'profiles/vault.sqlite'
    with service(library, '--setup', exe=binary) as (call, _):
        config = call('setup')
        assert not config['standalone'] and not config['canForget']
        token = call('setup', choice(temp/'separate'), config['key'])['token']
        call('setup', confirm(token), config['key'])
    saved = db.read_bytes()
    with service(library, '--setup', exe=binary) as (call, _):
        key = call('setup')['key']
        token = call('setup', dict(action='reviewForget'), key)['token']
        call('setup', dict(action='confirmForget',token=token,approved=True), key)
        assert not call('setup')['last']
    assert db.read_bytes() == saved
    for remembered, expected in [(library, 'restricted'), (temp/'previous', 'offline')]:
        with closing(sqlite3.connect(db)) as conn:
            conn.executemany('insert or replace into kv(k,v) values(?,?)',
                             [('mode', 'restricted'), ('archive_path', str(remembered))])
            conn.commit()
        with service(library, exe=binary) as (call, _):
            status = call('status')
            assert Path(status['root']) == library and status['mode'] == expected
            assert not call('jobs') and not status['job']['active']
    print('Same legacy location kept the preference. A changed location stayed offline.')


if __name__ == '__main__':
    source = EXE
    if sys.argv[1:] == ['--kit']:
        source = KIT/SERVICE
    with tempfile.TemporaryDirectory(prefix='vault-privacy-') as folder:
        root = Path(folder).resolve()
        first_start(root, source)
        forget_location(root, source)
        history_scope(root/'history', source)
        legacy_location(root, source)
