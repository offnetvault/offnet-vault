"""Pack local/reader-source.zip, the source code of the book reader. No downloads.

Put the files listed below anywhere under local/downloads first. Each one must
match its SHA-256. The ZIP is published next to every release.
"""
import hashlib
from pathlib import Path
import zipfile

PROJECT = Path(__file__).resolve().parents[1]
DOWNLOADS = PROJECT/'local/downloads'
TARGET = PROJECT/'local/reader-source.zip'
KIWIX = 'afe7ad99725873bf88d281c7133149ed8a49903e'
XAPIAN = 'd3efba172e832ce9b0860996576e96eef7850d83'
WRAPS = 'https://wrapdb.mesonbuild.com/v2/'
HUB = 'https://github.com/'
PARTS = [
    ('libzim 9.8.2', 'libzim-9.8.2.tar.gz',
     '38f8e2139a089f00196f288f52f2d0677a6becc218f380b54ca70b6f162398bd',
     'https://codeload.github.com/openzim/libzim/tar.gz/refs/tags/9.8.2'),
    ('Xapian 1.4.23, the version Kiwix uses for Windows', f'xapian-meson-{XAPIAN}.tar.gz',
     '9aef4919ebc6755edff63d8d50d88d7da3af6b978ee46aee5eac8b033b14761f',
     'https://codeload.github.com/openzim/xapian-meson/tar.gz/'+XAPIAN),
    ('Zstandard 1.5.7', 'zstd-1.5.7.tar.gz',
     'eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3',
     HUB+'facebook/zstd/releases/download/v1.5.7/zstd-1.5.7.tar.gz'),
    ('zlib 1.3.1', 'zlib-1.3.1.tar.gz',
     '9a93b2b7dfdac77ceba5a558a580e74667dd6fede4585b91eefb60f03b72df23',
     HUB+'madler/zlib/releases/download/v1.3.1/zlib-1.3.1.tar.gz'),
    ('zlib build files', 'zlib_1.3.1-1_patch.zip',
     'e79b98eb24a75392009cec6f99ca5cdca9881ff20bfa174e8b8926d5c7a47095', WRAPS+'zlib_1.3.1-1/get_patch'),
    ('liblzma 5.2.11 (XZ Utils)', 'xz-5.2.11.tar.xz',
     '503b4a9fb405e70e1d3912e418fdffe5de27e713e58925fb67e12d20d03a77bc',
     HUB+'mesonbuild/wrapdb/releases/download/liblzma_5.2.11-2/xz-5.2.11.tar.xz'),
    ('liblzma build files', 'liblzma_5.2.11-2_patch.zip',
     '1a1a008b2f3a81e7332d8d5d28df16df70488038901496fe73c734afab74c645', WRAPS+'liblzma_5.2.11-2/get_patch'),
    ('ICU 74.1', 'icu4c-74_1-src.tgz',
     '86ce8e60681972e60e4dcb2490c697463fcec60dd400a5f9bffba26d0b52b8d0',
     HUB+'unicode-org/icu/releases/download/release-74-1/icu4c-74_1-src.tgz'),
    ('Kiwix build scripts and patches', f'kiwix-build-{KIWIX}.tar.gz',
     '76b570a9e6b2a8c3b69b38cbc73c9a02a86ff595e23c319e9fe8298038c3e98f',
     'https://codeload.github.com/kiwix/kiwix-build/tar.gz/'+KIWIX),
]
README = '''SOURCE CODE OF THE BOOK READER IN OFFNET VAULT

You do not need this file to use the app.

OffNet Vault reads books with libzim. On Windows it uses zim-9.dll and five
ICU files, the official builds from the libzim 4.1.0 Python package. On Linux
the reader is built from this ZIP and is part of the program. This ZIP holds
the source code for both, unchanged from the official projects:

{rows}

How the Windows reader was built: see kiwixbuild/dependencies in the Kiwix
build scripts. Its Windows steps use Meson and the Microsoft C++ compiler. The
one Zstandard patch is kiwixbuild/patches/zstd_qsort.patch.

How the Linux reader is built: maintenance/linux_reader.sh in the source code
of OffNet Vault does it, with the GNU compiler and the same Zstandard patch. It
makes two small changes to the build file of Xapian: unique numbers come from
Linux itself instead of one more library, and Xapian's tests are left out.

The Kiwix and Xapian copies are the newest ones from before libzim 9.8.2 was
released on August 13, 2026.

The source of OffNet Vault itself is on the project page, under the same
version tag as the download. Its Cargo.lock files name every Rust package.
'''


def main():
    found = {p.name: p for p in DOWNLOADS.rglob('*') if p.is_file()}
    rows, files = [], []
    for title, name, sha, url in PARTS:
        if name not in found:
            raise SystemExit(f'Missing {name}\n  Get it from {url}')
        data = found[name].read_bytes()
        if hashlib.sha256(data).hexdigest() != sha:
            raise SystemExit('Wrong checksum: '+name)
        files.append((name, data))
        rows.append(f'{title}\n  {name}\n  {url}\n  SHA-256 {sha}')
    files.append(('README.txt', README.format(rows='\n\n'.join(rows)).encode()))
    # Fixed dates and no compression, so the same inputs give the same ZIP.
    with zipfile.ZipFile(TARGET, 'w', zipfile.ZIP_STORED) as package:
        for name, data in sorted(files):
            package.writestr(zipfile.ZipInfo('reader-source/'+name, (1980, 1, 1, 0, 0, 0)), data)
    print(TARGET.name, TARGET.stat().st_size, 'bytes', hashlib.sha256(TARGET.read_bytes()).hexdigest())


if __name__ == '__main__':
    main()
