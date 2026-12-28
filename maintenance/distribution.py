"""Read-only checks for the Windows kit. Never unpack or execute an entry."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import stat
import tomllib
import zipfile


PROJECT = Path(__file__).resolve().parents[1]
RUNTIME = {name: digest.lower() for digest, name in (
    row.split() for row in (PROJECT/'native/runtime.sha256').read_text().splitlines()
)}
SERVICE = 'App/OfflineVault.exe'
LAUNCHER = 'Offline Vault.exe'
MANIFEST = 'App/SHA256SUMS.txt'
INPUTS = {
    LAUNCHER: 'desktop/target/release/vault-desktop.exe',
    SERVICE: 'target/release/offline-vault.exe',
    'Open Vault.cmd': 'desktop/Open Vault.cmd',
    'Preview offline.cmd': 'desktop/Preview offline.cmd',
    'Preview desktop.cmd': 'desktop/Preview desktop.cmd',
    'START HERE.txt': 'desktop/START HERE.txt',
    'App/QUICKSTART.txt': 'QUICKSTART.txt',
    'App/COPYING': 'native/libzim/COPYING',
    'App/RUNTIME.txt': 'native/RUNTIME.txt',
    'App/THIRD-PARTY-NOTICES.txt': 'assets/THIRD-PARTY-NOTICES.txt',
    **{'App/'+name: 'target/release/'+name for name in RUNTIME},
}
# The app license joins the kit as soon as the project has one.
if (PROJECT/'LICENSE').is_file():
    INPUTS['LICENSE.txt'] = 'LICENSE'
NAMES = set(INPUTS) | {MANIFEST}
MAX_SIZE = 64 * 1024 * 1024


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return sha256(data).hexdigest()


def read_file(path, limit=MAX_SIZE):
    require(path.resolve(strict=True) == path and path.is_file(), 'Unexpected build file location')
    require(0 < path.stat().st_size <= limit, 'Unexpected file length')
    return path.read_bytes()


def markers(data):
    """Return categories only. Never print the original path or a matching secret."""
    needles = {
        'Windows user directory': [r'\Users' + '\\', '/Users/'],
        'build directory': [str(PROJECT), PROJECT.as_posix()],
        'private material': ['-----BEGIN PRIVATE KEY-----', '-----BEGIN RSA PRIVATE KEY-----',
                             '-----BEGIN OPENSSH PRIVATE KEY-----', '-----BEGIN EC PRIVATE KEY-----'],
        'settings database': ['SQLite format 3\x00'],
    }
    profile = os.getenv('USERPROFILE')
    if profile:
        needles['builder profile'] = [profile, profile.replace('\\', '/')]
    view = data.lower()
    return {kind for kind, values in needles.items() if any(
        value.encode(enc).lower() in view for value in values for enc in ('utf-8', 'utf-16le'))}


def check_inputs():
    require(len(RUNTIME) == 6 and len(NAMES) in (17, 18), 'Review kit layout')
    hashes = {}
    for name, source in INPUTS.items():
        data = read_file(PROJECT/source)
        hashes[name] = digest(data)
        if name.endswith('.dll'):
            require(hashes[name] == RUNTIME[name[4:]], 'Changed reader runtime')
        # The pinned libzim binary contains upstream compiler paths. Report
        # those separately. Never rewrite a third-party DLL to remove them.
        hits = markers(data)
        if name == 'App/zim-9.dll' and 'Windows user directory' in hits:
            hits.remove('Windows user directory')
            print('Review required: unchanged upstream libzim contains Windows source paths.')
        if name == SERVICE:
            # The SQLite engine itself carries the file format signature.
            hits.discard('settings database')
        require(not hits, name + ' contains ' + ', '.join(sorted(hits)))
    return hashes


def check_members(archive, prefix):
    expected = {prefix+'/'+n for n in NAMES}
    entries = archive.infolist()
    require(not archive.comment and len(entries) == len(expected)
            and {i.orig_filename for i in entries} == expected, 'Unexpected or duplicate ZIP contents')
    for i in entries:
        require(i.orig_filename == i.filename and not i.comment and not i.extra
                and not i.flag_bits & 1 and 0 < i.file_size <= MAX_SIZE
                and stat.S_IFMT(i.external_attr >> 16) in (0, stat.S_IFREG)
                and not i.external_attr & 0x410, 'Unexpected ZIP metadata')


def check_manifest(data, hashes):
    expected = {n[4:]: h for n, h in hashes.items() if n == SERVICE or n.endswith('.dll')}
    rows = [line.split() for line in data.decode('ascii').splitlines()]
    require(len(rows) == len(expected) == 7 and all(len(r) == 2 for r in rows)
            and {n: h.lower() for h, n in rows} == expected, 'Unexpected runtime manifest')


def check_kit(dist, prefix, hashes):
    folder = dist/prefix
    require(folder.resolve(strict=True) == folder and (folder/'App').resolve(strict=True) == folder/'App',
            'Unexpected kit folder')
    listing = {p.relative_to(folder).as_posix() for d in (folder, folder/'App') for p in d.iterdir()}
    require(listing == NAMES | {'App'}, 'Unexpected staged files')
    package = dist/(prefix+'.zip')
    expected = digest(read_file(package, 128*1024*1024))
    record = read_file(dist/(prefix+'.zip.sha256'), 1024).decode('ascii').splitlines()
    require(record == [expected.upper()+'  '+package.name], 'Unexpected checksum record')
    with zipfile.ZipFile(package) as archive:
        check_members(archive, prefix)
        for name in sorted(NAMES):
            staged = read_file(folder/name)
            require(archive.read(prefix+'/'+name) == staged, 'ZIP and staged files differ')
            if name == MANIFEST:
                check_manifest(staged, hashes)
            else:
                require(digest(staged) == hashes[name], 'Staged files differ from build inputs')
    print('Checked exact ZIP, staged files, runtime manifest and sidecar:', expected)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--kit', action='store_true', help='Also compare the finished ZIP and staged folder')
    args = parser.parse_args()
    pins = check_inputs()
    print('Checked build inputs for pinned DLLs and known path and key markers.')
    if args.kit:
        version = tomllib.loads((PROJECT/'Cargo.toml').read_text())['package']['version']
        check_kit(PROJECT/'dist', 'Offline-Vault-'+version+'-Windows-x64', pins)
    print('These checks do not certify privacy, licensing, signing or malware status.')
