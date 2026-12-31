"""Run the local test suites side by side. No downloads, real libraries or settings.

Windows runs everything. The pages, the notices and most rules are the same files
on Linux, so Linux runs the parts that depend on the system: the Rust code, the
service and the window.

usage: python tests/run_all.py          tests for the source and release build
       python tests/run_all.py --kit    tests for the finished files in dist
"""
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import os
import shlex
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
LOGS = ROOT/'local/test-logs'
CARGO = 'cargo {} --offline --locked '
DESKTOP = '--manifest-path desktop/Cargo.toml '
UI = 'python -I -B tests/workspace_ui.py '


def python(*names):
    return ['python -I -B '+name for name in names]


# Cargo holds a build lock, so these run one after another.
RUST = (1, ['cargo fmt --check', 'cargo fmt --check '+DESKTOP, CARGO.format('test'), CARGO.format('test')+DESKTOP,
            CARGO.format('clippy')+'--all-targets -- -D warnings',
            CARGO.format('clippy')+DESKTOP+'--all-targets -- -D warnings'])
SOURCE = [
    RUST,
    (6, ['node --check '+p.relative_to(ROOT).as_posix() for p in sorted((ROOT/'frontend').glob('*.js'))]
        + ['node '+p.relative_to(ROOT).as_posix() for p in sorted((ROOT/'tests').glob('*.cjs'))
           if p.name != 'page_system.cjs']
        + [UI+flags for flags in ('', '--store --picks --guide', '--aisles', '--personal', '--queue', '--library', '--session',
                                  '--privacy --community', '--tour', '--models', '--newer', '--releases', '--plans')]
        + python(*('tests/'+n+'.py' for n in ('checks_ui', 'downloads_ui', 'welcome_ui', 'smoke', 'privacy', 'desktop',
                                             'setup', 'window_access', 'browser_session', 'windows_paths',
                                             'vault_isolation', 'handoff', 'dependencies', 'distribution', 'start_message',
                                             'book_pages')))
        + python('maintenance/notices.py', 'maintenance/third_party.py', 'maintenance/distribution.py')),
    # Real windows and fixed ports. Keep these on their own.
    (1, python('tests/browser_start.py')
        + [CARGO.format('test')+DESKTOP+'-- --ignored --skip interactive_acceptance --test-threads=1']),
]
KIT = [
    (5, python('tests/privacy.py --kit', 'tests/setup.py --kit', 'tests/window_access.py --kit',
               'tests/browser_session.py --kit', 'tests/windows_paths.py --kit', 'tests/release_check.py',
               'tests/setup_clicks.py --kit', 'tests/start_message.py --kit', 'tests/book_pages.py --kit',
               'maintenance/distribution.py --kit', 'maintenance/windows_setup.py --verify')
        + ['node tests/releases.cjs --kit']),
    (1, python('tests/browser_start.py --kit')),
]
LINUX = [
    RUST,
    (6, python(*('tests/'+n+'.py' for n in ('smoke', 'privacy', 'setup', 'window_access', 'browser_session',
                                           'vault_isolation', 'handoff', 'secure_links')))),
    (1, python('tests/linux_windows.py')),
]
LINUX_KIT = [
    (5, python('tests/privacy.py --kit', 'tests/setup.py --kit', 'tests/window_access.py --kit',
               'tests/browser_session.py --kit')),
    (1, python('tests/linux_windows.py --kit')),
]


def run(command):
    start = time.monotonic()
    log = LOGS/(''.join(c if c.isalnum() else '_' for c in command)[-70:]+'.log')
    with log.open('wb') as out:
        words = shlex.split(command)
        if words[0] == 'python':
            words[0] = sys.executable
        code = subprocess.run(words, cwd=ROOT, stdin=subprocess.DEVNULL, stdout=out,
                              stderr=subprocess.STDOUT).returncode
    return command, code, time.monotonic()-start, log


if __name__ == '__main__':
    if sys.argv[1:] not in ([], ['--kit']):
        raise SystemExit(__doc__)
    windows = os.name == 'nt'
    if not (ROOT/'desktop/target/release'/('vault-desktop.exe' if windows else 'vault-desktop')).is_file():
        raise SystemExit('Build first with '+('.\\build-windows.ps1' if windows else './build-linux.sh'))
    plan = (KIT if windows else LINUX_KIT) if sys.argv[1:] else SOURCE if windows else LINUX
    LOGS.mkdir(parents=True, exist_ok=True)
    total = failed = 0
    for workers, commands in plan:
        with ThreadPoolExecutor(workers) as pool:
            for command, code, seconds, log in pool.map(run, commands):
                total += 1
                failed += code != 0
                print('ok  ' if code == 0 else 'FAIL', f'{seconds:6.1f}s', command, flush=True)
                if code:
                    print('\n'.join('       '+line for line in
                                    log.read_text(encoding='utf8', errors='replace').splitlines()[-12:]), flush=True)
    print(f'\n{total-failed} of {total} passed. Logs are in {LOGS.relative_to(ROOT)}')
    sys.exit(bool(failed))
