"""Make both Linux downloads from the finished build, then read them back and check them.

The same source and the same build give the same files again: names are sorted,
everything belongs to root and has the date of the commit. Nothing is uploaded.

usage: python3 maintenance/linux_package.py            make and check the files in dist
       python3 maintenance/linux_package.py --check    only check them again
"""
import gzip
import hashlib
import io
import lzma
import os
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import textwrap

PROJECT = Path(__file__).resolve().parents[1]
DIST = PROJECT/'dist'
VERSION = re.search(r'^version = "(\d+\.\d+\.\d+)"$', (PROJECT/'Cargo.toml').read_text(encoding='utf8'), re.M)[1]
NAME = f'OffNet-Vault-{VERSION}-Linux-x64'
SERVICE = 'App/OffNetVault'
MANIFEST = 'App/SHA256SUMS.txt'
# Name in the package: file in the project
PROGRAMS = {'offnet-vault': 'desktop/target/release/vault-desktop', SERVICE: 'target/release/offnet-vault'}
TEXTS = {
    'START HERE.txt': 'desktop/linux/START HERE.txt',
    'LICENSE.txt': 'LICENSE',
    'App/COPYING': 'native/libzim/COPYING',
    'App/RUNTIME.txt': 'native/RUNTIME-LINUX.txt',
    'App/THIRD-PARTY-NOTICES.txt': 'assets/THIRD-PARTY-NOTICES.txt',
    'App/offnet-vault.desktop': 'desktop/linux/offnet-vault.desktop',
    'App/offnet-vault.svg': 'desktop/linux/offnet-vault.svg',
}
MENU = {'add-to-menu.sh': 'desktop/linux/add-to-menu.sh'}
# What every supported system has, as in Depends below. A build on a newer system
# would need more.
LIBRARIES = {'libc.so.6', 'libm.so.6', 'libgcc_s.so.1', 'libstdc++.so.6', 'ld-linux-x86-64.so.2'}
NEWEST = {'GLIBC': (2, 34), 'GLIBCXX': (3, 4, 30), 'CXXABI': (1, 3, 13), 'GCC': (12, 0)}
CONTROL = '''\
Package: offnet-vault
Version: {version}
Architecture: amd64
Maintainer: OffNet Vault project <support@offnetvault.com>
Homepage: https://github.com/offnetvault/offnet-vault
Installed-Size: {size}
Depends: libc6 (>= 2.34), libgcc-s1, libstdc++6 (>= 12), libwebkit2gtk-4.1-0
Recommends: ca-certificates, xdg-utils
Section: utils
Priority: optional
Description: Find, save and use AI models, books and tools without the internet
 OffNet Vault keeps a library of AI models, books, maps, guides and programs
 on your own drive and opens it without the internet. It starts Offline.
 Nothing downloads until you review it and approve it.
'''
COPYRIGHT = '''\
Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/
Upstream-Name: OffNet Vault
Upstream-Contact: support@offnetvault.com
Source: https://github.com/offnetvault/offnet-vault
Comment: Included software has its own licenses. They are in
 /opt/offnet-vault/App/COPYING and
 /opt/offnet-vault/App/THIRD-PARTY-NOTICES.txt

Files: *
Copyright: the authors of OffNet Vault
License: GPL-3.0-or-later
 This program is free software: you can redistribute it and/or modify it
 under the terms of the GNU General Public License as published by the Free
 Software Foundation, either version 3 of the License, or (at your option)
 any later version. It comes with no warranty.
 .
 The full text is in /opt/offnet-vault/LICENSE.txt
 On Debian systems it is also in /usr/share/common-licenses/GPL-3
'''


def require(ok, message):
    if not ok:
        raise SystemExit('Stopped: '+message)


def commit_date():
    fixed = os.environ.get('SOURCE_DATE_EPOCH')
    if not fixed:
        git = subprocess.run(['git', 'log', '-1', '--format=%ct'], cwd=PROJECT, stdout=subprocess.PIPE, text=True)
        fixed = git.stdout.strip()
    require(fixed.isdigit(), 'the date of the source is unknown. Set SOURCE_DATE_EPOCH.')
    return int(fixed)


def check_program(name, data):
    """The program starts on every supported system and says nothing about the builder."""
    require(data[:20] == b'\x7fELF\x02\x01\x01'+data[7:8]+bytes(8)+data[16:18]+b'\x3e\x00', name+' is not a program for x64 Linux')
    private = {str(Path.home()), str(PROJECT)}-{'/build/vault'} | {'PRIVATE KEY-----\n'}
    for text in private:
        require(text.encode() not in data, f'{name} contains a private path or key. Build with ./build-linux.sh')
    if not sys.platform.startswith('linux'):
        return
    shown = subprocess.run(['readelf', '--dynamic', '--version-info', '--wide', PROJECT/PROGRAMS[name]], check=True,
                           stdout=subprocess.PIPE, text=True, env={**os.environ, 'LC_ALL': 'C'}).stdout
    needed = set(re.findall(r'\(NEEDED\).*\[(.+)\]', shown))
    require(needed and needed <= LIBRARIES, f'{name} needs {sorted(needed-LIBRARIES)}')
    for family, version in set(re.findall(r'Name: ([A-Z]+)_([\d.]+)\b', shown)):
        require(tuple(map(int, version.split('.'))) <= NEWEST[family],
                f'{name} needs {family} {version}. Build on Ubuntu 22.04, see docs/BUILDING.md')


def inputs():
    """Everything that goes into a package folder, as name: (mode, bytes)."""
    files = {}
    for name, source in {**PROGRAMS, **TEXTS, **MENU}.items():
        path = PROJECT/source
        require(path.is_file(), f'{source} is missing')
        data = path.read_bytes()
        if name in PROGRAMS:
            check_program(name, data)
        else:
            require(b'\r' not in data, source+' has Windows line ends')
        files[name] = (0o755 if name in PROGRAMS or name in MENU else 0o644, data)
    mode, start = files['START HERE.txt']
    files['START HERE.txt'] = (mode, start.replace(b'{version}', VERSION.encode()))
    record = f'{hashlib.sha256(files[SERVICE][1]).hexdigest().upper()} {PurePosixPath(SERVICE).name}\n'
    files[MANIFEST] = (0o644, record.encode())
    return files


def tar(files, links, date, top=''):
    """A tar file with its folders. Names are sorted, and no user is named."""
    folders = {str(p) for name in (*files, *links) for p in PurePosixPath(name).parents}-{'.'}
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode='w', format=tarfile.GNU_FORMAT) as archive:
        def add(name, kind, mode, data=b'', target=''):
            entry = tarfile.TarInfo(top+name)
            entry.type, entry.mode, entry.mtime, entry.size, entry.linkname = kind, mode, date, len(data), target
            entry.uname = entry.gname = 'root'
            archive.addfile(entry, io.BytesIO(data))
        if top == './':
            add('', tarfile.DIRTYPE, 0o755)
        for name in sorted({*folders, *files, *links}):
            if name in folders:
                add(name, tarfile.DIRTYPE, 0o755)
            elif name in links:
                add(name, tarfile.SYMTYPE, 0o777, target=links[name])
            else:
                add(name, tarfile.REGTYPE, *files[name])
    return out.getvalue()


def installed(files):
    """The same folder as it is on a system that installed the .deb file."""
    app = {'opt/offnet-vault/'+name: value for name, value in files.items() if name not in MENU}
    menu = {'usr/share/applications/offnet-vault.desktop': files['App/offnet-vault.desktop'],
            'usr/share/icons/hicolor/scalable/apps/offnet-vault.svg': files['App/offnet-vault.svg'],
            'usr/share/doc/offnet-vault/copyright': (0o644, COPYRIGHT.encode())}
    return {**app, **menu}, {'usr/bin/offnet-vault': '/opt/offnet-vault/offnet-vault'}


def control(files):
    size = sum(-(-len(data)//1024) for _, data in files.values())
    sums = ''.join(f'{hashlib.md5(files[name][1]).hexdigest()}  {name}\n' for name in sorted(files))
    return {'control': (0o644, CONTROL.format(version=VERSION, size=size).encode()), 'md5sums': (0o644, sums.encode())}


def deb(files, date):
    content, links = installed(files)
    parts = [('debian-binary', b'2.0\n'),
             ('control.tar.xz', lzma.compress(tar(control(content), {}, date, './'), preset=9)),
             ('data.tar.xz', lzma.compress(tar(content, links, date, './'), preset=9 | lzma.PRESET_EXTREME))]
    out = b'!<arch>\n'
    for name, data in parts:
        out += f'{name:<16}{date:<12}{0:<6}{0:<6}{100644:<8}{len(data):<10}`\n'.encode()+data+b'\n'*(len(data) % 2)
    return out


def save(name, data):
    (DIST/name).write_bytes(data)
    (DIST/(name+'.sha256')).write_text(f'{hashlib.sha256(data).hexdigest().upper()}  {name}\n', encoding='ascii', newline='\n')


def make(files):
    require(not list(DIST.glob(NAME+'*')), f'dist already has Linux files for {VERSION}. Move them away first.')
    date = commit_date()
    for name, (mode, data) in files.items():
        path = DIST/NAME/name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        path.chmod(mode)
    packed = io.BytesIO()
    with gzip.GzipFile(filename='', mode='wb', fileobj=packed, compresslevel=9, mtime=0) as out:
        out.write(tar({f'{NAME}/{name}': value for name, value in files.items()}, {}, date))
    save(NAME+'.tar.gz', packed.getvalue())
    save(NAME+'.deb', deb(files, date))


def look(archive, files, links, top=''):
    """Exactly these files, with these rights and these bytes."""
    seen = {}
    for entry in archive.getmembers():
        name = entry.name if not top else './'+entry.name.lstrip('./')
        require(name not in seen, 'the same name twice: '+name)
        require((entry.uid, entry.gid, entry.uname, entry.gname) == (0, 0, 'root', 'root'), 'a user name in '+name)
        if entry.isdir():
            require(entry.mode == 0o755, 'rights of '+name)
            seen[name] = None
        elif entry.issym():
            seen[name] = entry.linkname
        else:
            require(entry.isreg(), 'an unexpected kind of file: '+name)
            seen[name] = (entry.mode, archive.extractfile(entry).read())
    got = {name: value for name, value in seen.items() if value is not None}
    wanted = {top+name: value for name, value in {**files, **links}.items()}
    require(got.keys() == wanted.keys(), f'unexpected or missing files {sorted(got.keys() ^ wanted.keys())}')
    for name, value in wanted.items():
        require(got[name] == value, 'other content or rights: '+name)


def members(data):
    require(data[:8] == b'!<arch>\n', 'not a .deb file')
    at, found = 8, {}
    while at < len(data):
        head = data[at:at+60].decode('ascii')
        size = int(head[48:58])
        require(head[58:] == '`\n' and head[28:48].split() == ['0', '0', '100644'], 'the head of the .deb file')
        found[head[:16].rstrip()] = data[at+60:at+60+size]
        at += 60+size+size % 2
    return found


def check(files):
    folder = DIST/NAME
    staged = {p.relative_to(folder).as_posix() for p in folder.rglob('*') if not p.is_dir()}
    require(staged == set(files), 'unexpected files in dist/'+NAME)
    for name, (mode, data) in files.items():
        require((folder/name).read_bytes() == data, 'dist has another '+name)
        require(os.name == 'nt' or (folder/name).stat().st_mode & 0o777 == mode, 'rights of '+name)
    for ending in ('.tar.gz', '.deb'):
        data = (DIST/(NAME+ending)).read_bytes()
        record = (DIST/(NAME+ending+'.sha256')).read_text(encoding='ascii')
        require(record == f'{hashlib.sha256(data).hexdigest().upper()}  {NAME}{ending}\n', 'the checksum file of '+ending)
        if ending == '.tar.gz':
            with tarfile.open(fileobj=io.BytesIO(data), mode='r:gz') as archive:
                look(archive, {f'{NAME}/{name}': value for name, value in files.items()}, {})
        else:
            content, links = installed(files)
            parts = members(data)
            require(list(parts) == ['debian-binary', 'control.tar.xz', 'data.tar.xz'] and parts['debian-binary'] == b'2.0\n',
                    'the parts of the .deb file')
            for part, wanted, others in (('control.tar.xz', control(content), {}), ('data.tar.xz', content, links)):
                with tarfile.open(fileobj=io.BytesIO(lzma.decompress(parts[part])), mode='r:') as archive:
                    look(archive, wanted, others, './')
        print(f'{NAME}{ending}  {len(data)} bytes  {hashlib.sha256(data).hexdigest().upper()}')


if __name__ == '__main__':
    if sys.argv[1:] not in ([], ['--check']):
        raise SystemExit(textwrap.dedent(__doc__))
    content = inputs()
    if not sys.argv[1:]:
        make(content)
    check(content)
    print('Checked the exact contents, rights and checksums of both Linux downloads.')
