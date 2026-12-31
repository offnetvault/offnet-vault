"""Reproduce the embedded package list for Windows and Linux from both lockfiles."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'maintenance'))
from dependency_graph import SYSTEMS, checked_inventory

if __name__ == '__main__':
    if sys.argv[1:] not in ([], ['--write']):
        raise SystemExit('Expected only the optional --write argument')
    data = checked_inventory(write=sys.argv[1:] == ['--write'])
    print(', '.join(f'{sum(bool(r[name]) for r in data["crates"])} {name} crates' for name in SYSTEMS)+',',
          len(data['native']), 'Windows reader DLLs')
