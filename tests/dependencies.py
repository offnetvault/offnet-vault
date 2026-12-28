"""Reproduce the embedded Windows dependency inventory from both lockfiles."""
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'maintenance'))
from dependency_graph import checked_inventory

if __name__ == '__main__':
    if sys.argv[1:] not in ([], ['--write']):
        raise SystemExit('Expected only the optional --write argument')
    data, _ = checked_inventory(write=sys.argv[1:] == ['--write'])
    print(len(data['crates']), 'Windows crates,', len(data['native']), 'native DLLs,',
          sum(r['license'] == 'Unknown' for r in data['crates']), 'missing crate license fields')
