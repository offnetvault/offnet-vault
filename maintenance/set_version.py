"""Copy the version from Cargo.toml into the lock files and tests, then report stale places."""
from pathlib import Path
import re
import sys
import tomllib

PROJECT = Path(__file__).resolve().parents[1]
TESTS = ['tests/setup.py', 'tests/browser_session.py', 'tests/welcome_ui.py', 'tests/window_access.py']
WRITTEN = ['desktop/START HERE.txt', 'QUICKSTART.txt', 'CHANGELOG.md', 'frontend/releases.js']


def text(name):
    return (PROJECT/name).read_text(encoding='utf8')


def main():
    version, desktop = (tomllib.loads(text(n))['package']['version'] for n in ('Cargo.toml', 'desktop/Cargo.toml'))
    if version != desktop or not re.fullmatch(r'\d+\.\d+\.\d+', version):
        raise SystemExit(f'Cargo.toml says {version} and desktop/Cargo.toml says {desktop}. Make them match first.')
    for name, package in [('Cargo.lock', 'offline-vault'), ('desktop/Cargo.lock', 'vault-desktop')]:
        body, found = re.subn(rf'(name = "{package}"\nversion = ")[^"]+', rf'\g<1>{version}', text(name))
        if found != 1:
            raise SystemExit('Review '+name)
        (PROJECT/name).write_text(body, encoding='utf8', newline='\n')
    for name in TESTS:
        body, found = re.subn(r'0\.\d+\.\d+(?=["\'-])', version, text(name))
        if not found:
            raise SystemExit('Review '+name)
        (PROJECT/name).write_text(body, encoding='utf8', newline='\n')
    old = [name for name in WRITTEN if version not in '\n'.join(text(name).splitlines()[:12])]
    print('Version', version, 'is in the lock files and tests.')
    if old:
        sys.exit('Still to update by hand: '+', '.join(old))


if __name__ == '__main__':
    main()
