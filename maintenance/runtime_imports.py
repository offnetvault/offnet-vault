"""Offline dependency inventory for our Windows x64 release files.
Read import names with the installed MSVC tools. Never launch a kit file.
"""
import os
from pathlib import Path
import re
import subprocess
from functools import lru_cache

CRT = frozenset({'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll'})
EXPECTED = {
    'Setup': frozenset(),
    'Offline Vault.exe': frozenset(),
    'App/OfflineVault.exe': CRT,
    'App/icudt74.dll': frozenset(),  # data only
    'App/icuin74.dll': CRT - {'msvcp140.dll'},
    'App/icuio74.dll': CRT,
    'App/icutu74.dll': CRT,
    'App/icuuc74.dll': CRT,
    'App/zim-9.dll': CRT,
}


@lru_cache(maxsize=1)
def tool():
    # Ignore PATH, the working directory and the kit when finding dumpbin.
    candidates = []
    for key in ('ProgramFiles', 'ProgramFiles(x86)'):
        root = os.environ.get(key)
        if root and Path(root).is_absolute():
            candidates.extend((Path(root)/'Microsoft Visual Studio').glob(
                '*/*/VC/Tools/MSVC/*/bin/Hostx64/x64/dumpbin.exe'))
    if not candidates:
        raise ValueError('MSVC x64 dumpbin required for the private Windows release review')
    return max(candidates, key=lambda p: p.parts[-5])


def check_names(name, output):
    # Match complete indented DLL names, excluding the input path and headings.
    names = {s.lower() for s in re.findall(
        rb'(?im)^[ \t]+([a-z0-9_.-]+\.dll)[ \t]*\r?$', output)}
    if name != 'App/icudt74.dll' and b'kernel32.dll' not in names:
        raise ValueError('Incomplete Windows import report for '+name)
    runtime = {n.decode('ascii') for n in names
               if n.startswith((b'vcruntime', b'msvcp', b'concrt', b'vcomp', b'vccorlib', b'msvcr1'))}
    if runtime != EXPECTED[name]:
        raise ValueError(f'Review changed Visual C++ imports in {name}: {sorted(runtime)}')
    if name in ('Setup', 'Offline Vault.exe') and b'webview2loader.dll' in names:
        raise ValueError('External WebView2 loader required by '+name)
    return sorted(runtime)


def check_file(name, path):
    result = subprocess.run([tool(), '/nologo', '/dependents', path.resolve(strict=True)],
                            cwd=tool().parent, capture_output=True, check=True,
                            creationflags=subprocess.CREATE_NO_WINDOW, timeout=20)
    return check_names(name, result.stdout)


def check_programs(files):
    if set(files) != EXPECTED.keys() - {'Setup'}:
        raise ValueError('Review Windows program and DLL inventory')
    for name, path in sorted(files.items()):
        check_file(name, path)
    print('Checked Visual C++ imports of launcher, service and six reader DLLs.')
