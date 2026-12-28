"""Check a finished ZIP against its checksum file, staged folder and manifest. Read-only."""
import hashlib
from pathlib import Path
import tomllib
import zipfile

project = Path(__file__).resolve().parents[1]


def check(ok, text):
    if not ok:
        raise ValueError(text)


def digest(data):
    return hashlib.sha256(data).hexdigest().upper()


def release(folder, version):
    prefix = 'Offline-Vault-' + version + '-Windows-x64'
    kit = folder / (prefix+'.zip')
    record = (folder / (prefix+'.zip.sha256')).read_text(encoding='ascii').split()
    check(record == [digest(kit.read_bytes()), kit.name], 'ZIP differs from its checksum file')
    result = {}
    with zipfile.ZipFile(kit) as package:
        entries = package.namelist()
        check(len(set(entries)) == len(entries), 'Duplicate ZIP entry')
        for name in entries:
            check(name.startswith(prefix+'/') and '..' not in name and '\\' not in name, 'Unexpected ZIP path')
            relative = name[len(prefix)+1:]
            result[relative] = digest(package.read(name))
            check(result[relative] == digest((folder / name).read_bytes()), 'Changed staged file '+relative)
        rows = package.read(prefix+'/App/SHA256SUMS.txt').decode('ascii').splitlines()
        check(len(rows) == 7, 'Unexpected runtime manifest')
        for row in rows:
            expected, leaf = row.split()
            check(result['App/'+leaf] == expected.upper(), 'Runtime manifest mismatch '+leaf)
    return result


if __name__ == '__main__':
    version = tomllib.loads((project/'Cargo.toml').read_text(encoding='utf8'))['package']['version']
    print('Verified', len(release(project/'dist', version)), 'files in', version)
