"""Check the two Windows lockfiles and the optional Setup feature set offline."""
import json
from pathlib import Path
import re
import subprocess
import tomllib

PROJECT = Path(__file__).resolve().parents[1]
REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'


def resolve(folder, *flags):
    lock = tomllib.loads((folder/'Cargo.lock').read_text(encoding='utf8'))
    pins = {(p['name'], p['version'], p.get('source')): p.get('checksum') for p in lock['package']}
    data = json.loads(subprocess.check_output([
        'cargo', 'metadata', '--offline', '--locked', '--format-version', '1',
        '--filter-platform', 'x86_64-pc-windows-msvc', *flags
    ], cwd=folder))
    nodes = {n['id']: n for n in data['resolve']['nodes']}
    root = data['resolve']['root']
    todo, seen = [root], set()
    while todo:
        node = todo.pop()
        if node not in seen:
            seen.add(node)
            todo.extend(d['pkg'] for d in nodes[node]['deps']
                        if any(k['kind'] != 'dev' for k in d['dep_kinds']))
    rows = {}
    for p in data['packages']:
        if p['id'] not in seen or p['id'] == root:
            continue
        key = p['name'], p['version']
        pin = pins.get((*key, p['source']))
        if not re.fullmatch('[a-f0-9]{64}', pin or '') or p['source'] != REGISTRY or key in rows:
            raise ValueError('Review new source or missing checksum for '+p['name'])
        if not p.get('license'):
            raise ValueError('Review missing license declaration for '+p['name'])
        rows[key] = (pin, p['license'], sorted(nodes[p['id']]['features']))
    return rows


def inventory():
    service = resolve(PROJECT)
    desktop = resolve(PROJECT/'desktop')
    setup = resolve(PROJECT/'desktop', '--features', 'private-setup')
    if {k: v[:2] for k, v in desktop.items()} != {k: v[:2] for k, v in setup.items()}:
        raise ValueError('Setup dependency set differs. Review the embedded inventory.')
    table, features = {}, {}
    for component, graph in [('Service', service), ('Desktop', desktop), ('Setup', setup)]:
        for key, (pin, license_id, enabled) in graph.items():
            row = table.setdefault(key, dict(name=key[0], version=key[1], license=license_id,
                                             sha256=pin, components=[]))
            if (row['sha256'], row['license']) != (pin, license_id):
                raise ValueError('Different package metadata across builds for '+key[0])
            # Setup shares the Desktop crate set. Keep the embedded schema stable.
            if component != 'Setup':
                row['components'].append(component)
            features.setdefault(key, {})[component] = enabled
    native = [dict(name=name, sha256=digest) for digest, name in (
        line.split() for line in (PROJECT/'native/runtime.sha256').read_text().splitlines())]
    return dict(crates=[table[k] for k in sorted(table)], native=native), features


def checked_inventory(write=False):
    data, features = inventory()
    target = PROJECT/'assets/dependencies.json'
    payload = json.dumps(data, ensure_ascii=True, indent=2)+'\n'
    if write:
        target.write_text(payload, encoding='utf8', newline='\n')
    elif target.read_text(encoding='utf8') != payload:
        raise ValueError('Review dependencies and regenerate the shipped inventory.')
    return data, features
