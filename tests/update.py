"""Move settings from an older kit to a newer one, with generated data only.

usage: python -I -B tests/update.py OLD.zip NEW.zip

Follows the update steps in START HERE. The old version creates a library,
favorites, an added model, a stopped download and a partial file. The new
version must show the same things after App/State is copied, and the old copy
must still open. The Setup click test uses the same sample.
"""
from contextlib import closing
import hashlib
import json
from pathlib import Path
import shutil
import sqlite3
import sys
import tempfile
import zipfile

project = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(project/'tests'))
from setup import choice, confirm, service

# A made-up model that a person added. It is only a note, nothing requests it.
LINK, ADDED = 'https://huggingface.co/example/sample', 'extra-d4beafa67a6e9dd851735bb5'
ADDITION = dict(id=ADDED, package=ADDED, group='extras', type='extra', name='example / sample.gguf', role='Models',
                link=LINK, note='Sample', bytes=1000, files=[dict(
                    path=f'Additions/Models/{ADDED}/sample.gguf', size=1000, method='sha256', digest='0'*64,
                    url=f'{LINK}/resolve/{"a"*40}/sample.gguf')])


def snapshot(folder):
    return {f.relative_to(folder): hashlib.sha256(f.read_bytes()).digest() for f in folder.rglob('*') if f.is_file()}


def unpack(kit, home):
    with zipfile.ZipFile(kit) as package:
        package.extractall(home)
    return home/kit.stem, kit.stem.split('-')[2]


def session(program, version, *args):
    exe, = (program/'App').glob('Off*Vault.exe')  # called OfflineVault.exe up to 0.46.34
    return service(program, *args, exe=exe, default=True, expected=version)


def create(program, version, library):
    with session(program, version) as (request, _):
        key = request('setup')['key']
        review = request('setup', choice(library), key)
        request('setup', confirm(review['token'], True), key)
        cat = request('catalog')
        assert request('status')['mode'] == 'offline' and not request('jobs')
        for name, value in [('saved', ['wiki']), ('firstTour', 'skipped'), ('startPage', 'store')]:
            request('action', dict(action='save', key=name, value=value), cat['key'])
        profile = Path(cat['settingsFile'])
        assert profile.is_relative_to(program/'App/State')
    with closing(sqlite3.connect(profile)) as db, db:
        item, path, size, sha = db.execute('select item,path,size,digest from original order by pos limit 1').fetchone()
        db.execute("insert into transfers(seq,kind,ids,state) values(1,'fetch',?,'error')", [json.dumps([item])])
        db.execute("insert into queue_files(seq,pos,item,path,size,state,note) values(1,0,?,?,?,'stopped','sample')",
                   (item, path, size))
        db.execute("insert into kv values('extras',?)", [json.dumps([ADDITION])])
    part = library/(path+'.'+sha[:12]+'.part')
    part.parent.mkdir(parents=True, exist_ok=True)
    part.write_bytes(b'unfinished example')
    (library/'personal note.txt').write_text('keep this example', encoding='utf8')


def reopen(program, version, library):
    with session(program, version) as (request, _):
        status = request('status')
        assert status['mode'] == 'offline' and not status['job']['active']
        assert Path(status['root']) == library and status['last']['state'] == 'error'
        assert request('queue/1')['files'][0]['state'] == 'stopped'
        ui = request('catalog')['ui']
        assert ui['saved'] == ['wiki'] and ui['firstTour'] == 'skipped' and ui['startPage'] == 'store'
        assert request('discover')['extras'] == [ADDITION]


if __name__ == '__main__':
    assert __debug__ and len(sys.argv) == 3, __doc__
    # Older profiles need a short path. The temp folder can be too deep.
    (project/'local').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='update-', dir=project/'local') as tmp:
        home = Path(tmp).resolve()
        (previous, old), (program, new) = (unpack(Path(p).resolve(), home) for p in sys.argv[1:])
        assert old != new, 'Choose two different versions'
        library = home/'My library'
        create(previous, old, library)
        kept, before = snapshot(library), snapshot(previous)
        shutil.copytree(previous/'App/State', program/'App/State')
        reopen(program, new, library)
        assert snapshot(library) == kept and snapshot(previous) == before
        reopen(previous, old, library)
        reopen(program, new, library)
        assert snapshot(library) == kept
    print(old, 'to', new, 'kept the library, favorites, added model, start page, stopped download and partial file.')
