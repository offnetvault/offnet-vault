"""Inventory candidate notices in the pinned local Cargo cache without extracting packages."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import tarfile
import tomllib

PROJECT = Path(__file__).resolve().parents[1]
NOTICE = re.compile(r'^(?:LICEN[CS]E|NOTICE|COPYING|COPYRIGHT|UNLICENSE)(?:[^A-Za-z]|$)', re.I)
CONTENT = ['assets/catalog.json', 'assets/display.json', 'assets/manual.json',
           'assets/kiwix-mirrors.json', 'assets/kiwix-pieces.bin', 'assets/guide.txt',
           'planning/families.json', 'planning/illustration.cjs', 'frontend/mark.svg',
           'frontend/art.js', 'frontend/picks.js', 'frontend/pictures/SOURCE.txt', 'native/libzim/COPYING',
           'native/libzim/SOURCE.txt', 'native/RUNTIME.txt', 'native/RUNTIME-LINUX.txt',
           'native/reader.cpp', 'maintenance/linux_reader.sh']


def stamp(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def package_bytes(row, caches):
    package = row['name']+'-'+row['version']
    if not re.fullmatch(r'[A-Za-z0-9._+-]+', package):
        raise ValueError('Invalid crate name')
    for cache in caches:
        path = cache/(package+'.crate')
        if not path.is_file() or not 0 < path.stat().st_size <= 64 * 1024 * 1024:
            continue
        # Inspect exactly the bytes we verified, even if the cache is replaced.
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == row['sha256']:
            return package, data
    raise ValueError('No matching local cache for '+package+'. Review separately. Nothing was fetched.')


def candidates(row, caches, inspect=None):
    package, data = package_bytes(row, caches)
    files = []
    with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as crate:
        seen = set()
        for member in crate:
            rel = PurePosixPath(member.name)
            if not member.isfile() or not NOTICE.match(rel.name):
                continue
            if ('..' in rel.parts or len(rel.parts) < 2 or rel.parts[0] != package
                    or member.name != rel.as_posix() or chr(92) in member.name
                    or member.name in seen or not 0 < member.size <= 4 * 1024 * 1024):
                raise ValueError('Review notice layout in '+package)
            seen.add(member.name)
            with crate.extractfile(member) as stream:
                sha = hashlib.file_digest(stream, 'sha256').hexdigest()
            files.append(dict(file=rel.relative_to(package).as_posix(), bytes=member.size, sha256=sha))
        if inspect:
            inspect(crate, package, files, len(data))
    return files


def cache_dirs():
    cache = Path(os.getenv('CARGO_HOME') or Path.home()/'.cargo')/'registry/cache'
    return sorted(cache.glob('index.crates.io-*'))


def inventory():
    caches = cache_dirs()
    version = tomllib.loads((PROJECT/'Cargo.toml').read_text())['package']['version']
    data = json.loads((PROJECT/'assets/dependencies.json').read_bytes())
    for row in data['crates']:
        row['candidates'] = candidates(row, caches)
    catalog = json.loads((PROJECT/'assets/catalog.json').read_bytes())
    return dict(version=version,
                scope='Private local inventory. File names and hashes only. No licensing decision.',
                originalGroups=len(catalog['items']),
                originalFiles=sum(len(group['files']) for group in catalog['items']),
                reviewInputs={p: stamp(PROJECT/p) for p in CONTENT},
                crates=data['crates'], native=data['native'])


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--report', action='store_true', help='Keep a private versioned inventory under local/')
    args = parser.parse_args()
    report = inventory()
    rows = report['crates']
    missing = [r['name']+' '+r['version'] for r in rows if not r['candidates']]
    print(len(rows), 'crate hashes checked,', sum(len(r['candidates']) for r in rows),
          'candidate files in', len(rows)-len(missing), 'packages.')
    print('No matching file name:', ', '.join(missing) or 'none')
    print('Original catalog:', report['originalGroups'], 'packages,', report['originalFiles'], 'file records.')
    if args.report:
        target = PROJECT/'local'/('notice-review-'+report['version']+'.json')
        target.parent.mkdir(exist_ok=True)
        data = (json.dumps(report, indent=2)+'\n').encode()
        if not target.exists():
            with target.open('xb') as stream:
                stream.write(data)
        if target.read_bytes() != data:
            raise ValueError('Inventory changed. Review the previous local report before replacing it.')
        print('Private inventory verified:', target.name)
