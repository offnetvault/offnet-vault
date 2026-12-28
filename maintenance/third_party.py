"""Build the shipped third-party notices from pinned local packages. Offline only.

Every text is copied from a checksum-verified crate archive or the installed
Rust toolchain. Nothing is written from memory. Known gaps are listed at the
top of the output. This tool gathers texts and makes no legal decision.
"""
import argparse
import html
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile

PROJECT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import notices

TARGET = PROJECT/'assets/THIRD-PARTY-NOTICES.txt'
RULE = '='*78
# Terms that sit in a source header and not in a separate notice file.
INLINE = {'futures-channel': 'src/mpsc/queue.rs'}
GAPS = {
    'webview2-com': 'MIT per its package metadata. The package has no license file.',
    'webview2-com-macros': 'MIT per its package metadata. The package has no license file.',
    'webview2-com-sys': 'MIT per its package metadata. The package has no license file.',
}
# Compiled into or shipped with the reader. Their own texts are not on this PC.
NATIVE = [
    ('libzim 9.8.2', 'GPL-2.0-or-later', 'App\\zim-9.dll. Full text in App\\COPYING.'),
    ('Xapian 1.4.23', 'GPL-2.0-or-later', 'Search code inside zim-9.dll. Same license text as App\\COPYING.'),
    ('Zstandard 1.5.7', 'BSD-3-Clause or GPL-2.0', 'Inside zim-9.dll. Copyright notice still to be added.'),
    ('liblzma (XZ Utils)', '0BSD or public domain', 'Inside zim-9.dll. Exact version still to be confirmed.'),
    ('zlib 1.3.1', 'Zlib', 'Inside zim-9.dll. License text still to be added.'),
    ('ICU 74', 'Unicode-3.0 and others', 'Five icu*74.dll files. License file still to be added.'),
    ('Microsoft WebView2 loader 1.0.3800.47', 'Microsoft WebView2 SDK license',
     'Inside Offline Vault.exe. License file still to be added.'),
]


def body(text):
    return '\n'.join(line.rstrip() for line in text.replace('\r\n', '\n').strip('\n\ufeff').split('\n'))


class Pool:
    """Print each distinct text once and refer to it by number."""
    def __init__(self):
        self.order, self.index = [], {}

    def add(self, text):
        text = body(text)
        key = ' '.join(text.split())
        if key not in self.index:
            self.order.append(text)
            self.index[key] = len(self.order)
        return self.index[key]


def crate_rows(pool):
    data = json.loads((PROJECT/'assets/dependencies.json').read_bytes())
    caches, rows, bare = notices.cache_dirs(), [], []
    for row in data['crates']:
        found = []

        def inspect(crate, package, files, _size, row=row, found=found):
            for item in files:
                raw = crate.extractfile(package+'/'+item['file']).read()
                found.append(pool.add(raw.decode('utf-8', errors='replace')))
            if row['name'] in INLINE:
                source = crate.extractfile(package+'/'+INLINE[row['name']]).read().decode()
                head = re.match(r'/\*.*?\*/', source, re.S)
                if not head or 'Redistribution' not in head[0]:
                    raise ValueError('Review inline terms in '+row['name'])
                found.append(pool.add(head[0]))
        notices.candidates(row, caches, inspect)
        if not found:
            bare.append(row['name'])
        rows.append((row['name'], row['version'], row['license'], sorted(set(found))))
    if set(bare) != set(GAPS):
        raise ValueError('Review packages without a license file: '+', '.join(sorted(bare)))
    return rows


def rust_section(pool):
    root = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    version = subprocess.check_output(['rustc', '--version'], text=True).strip()
    page = (root/'share/doc/rust/COPYRIGHT-library.html').read_text(encoding='utf8')
    page = page[page.index('<body>'):]

    def reference(match):
        return '\n[text '+str(pool.add(html.unescape(re.sub(r'<[^>]+>', '', match[1]))))+']\n'
    page = re.sub(r'<pre>(.*?)</pre>', reference, page, flags=re.S)
    page = html.unescape(re.sub(r'<[^>]+>', '', page))
    lines = [' '.join(line.split()) for line in page.split('\n')]
    for name in ('MIT', 'Apache-2.0', 'Unicode-3.0', 'BSD-2-Clause', 'ISC', 'LLVM-exception', 'NCSA'):
        path = root/'share/doc/rust/licenses'/(name+'.txt')
        lines.append(name+' [text '+str(pool.add(path.read_text(encoding='utf8')))+']')
    return version, '\n'.join(line for line in lines if line)


def render():
    pool = Pool()
    rows = crate_rows(pool)
    version, rust = rust_section(pool)
    out = ['OFFLINE VAULT  /  THIRD-PARTY NOTICES', '',
           'Offline Vault includes the software below. Each project belongs to its authors',
           'and keeps its own license. The numbers point to the full texts at the end.',
           'Some packages are build tools and may not be part of the finished program.', '',
           'STILL MISSING FROM THIS LIST', '',
           'This file is not complete yet. These texts were not available offline:', '']
    out += ['- '+name+'. '+note for name, note in GAPS.items()]
    out += ['- '+name+'. '+note for name, _, note in NATIVE if 'still to be' in note]
    out += ['', RULE, 'READER AND WINDOWS COMPONENTS', RULE, '']
    out += [f'{name}\n  License: {terms}\n  {note}' for name, terms, note in NATIVE]
    out += ['', 'SQLite is included through the libsqlite3-sys package. Its authors have placed it',
            'in the public domain. See https://sqlite.org/copyright.html', '',
            RULE, f'RUST PACKAGES ({len(rows)})', RULE, '']
    for name, number, terms, found in rows:
        refs = 'texts '+', '.join(map(str, found)) if found else 'no license file in the package'
        out.append(f'{name} {number}\n  {terms} · {refs}')
    out += ['', RULE, 'RUST STANDARD LIBRARY', version, RULE, '', rust, '',
            RULE, f'FULL TEXTS ({len(pool.order)})', RULE]
    for number, text in enumerate(pool.order, 1):
        out += ['', f'-------- text {number} '+'-'*(62-len(str(number))), '', text]
    return '\n'.join(out)+'\n', len(rows), len(pool.order)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--write', action='store_true', help='Replace the shipped notices file')
    args = parser.parse_args()
    text, packages, texts = render()
    if args.write:
        TARGET.write_text(text, encoding='utf8', newline='\n')
    if TARGET.read_text(encoding='utf8') != text:
        raise SystemExit('Notices differ from the pinned packages. Review, then run with --write.')
    print(packages, 'packages,', texts, 'distinct texts,', TARGET.stat().st_size, 'bytes. Known gaps are listed in the file.')
