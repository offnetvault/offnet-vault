"""List the Rust packages of the Windows and Linux builds from both lockfiles. Offline."""
import json
from pathlib import Path
import re
import subprocess
import tomllib

PROJECT = Path(__file__).resolve().parents[1]
REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'
SYSTEMS = {'windows': 'x86_64-pc-windows-msvc', 'linux': 'x86_64-unknown-linux-gnu'}


def resolve(folder, target, *flags):
    lock = tomllib.loads((folder/'Cargo.lock').read_text(encoding='utf8'))
    pins = {(p['name'], p['version']): p['checksum'] for p in lock['package'] if p.get('source') == REGISTRY}
    # Everything that is compiled, build tools included, but no test packages.
    lines = subprocess.check_output([
        'cargo', 'tree', '--offline', '--locked', '--target', target, '--edges', 'normal,build',
        '--prefix', 'none', '--no-dedupe', '--format', '{p}|{l}', *flags
    ], cwd=folder, encoding='utf8').splitlines()
    rows = {}
    for line in lines[1:]:
        package, license_id = line.split('|')
        found = re.fullmatch(r'(\S+) v(\S+)(?: \(proc-macro\))?', package)
        pin = pins.get(found.groups()) if found else None
        if not re.fullmatch('[a-f0-9]{64}', pin or ''):
            raise ValueError('Review new source or missing checksum for '+package)
        if not license_id:
            raise ValueError('Review missing license declaration for '+package)
        rows[found.groups()] = pin, license_id
    return rows


def inventory():
    table = {}
    for system, target in SYSTEMS.items():
        desktop = resolve(PROJECT/'desktop', target)
        if system == 'windows' and resolve(PROJECT/'desktop', target, '--features', 'private-setup') != desktop:
            raise ValueError('Setup dependency set differs. Review the embedded inventory.')
        for component, rows in [('Service', resolve(PROJECT, target)), ('Desktop', desktop)]:
            for key, (pin, license_id) in rows.items():
                row = table.setdefault(key, dict(name=key[0], version=key[1], license=license_id,
                                                 sha256=pin, **{name: [] for name in SYSTEMS}))
                if (row['sha256'], row['license']) != (pin, license_id):
                    raise ValueError('Different package metadata across builds for '+key[0])
                row[system].append(component)
    native = [dict(name=name, sha256=digest) for digest, name in (
        line.split() for line in (PROJECT/'native/runtime.sha256').read_text().splitlines())]
    return dict(crates=[table[k] for k in sorted(table)], native=native)


def checked_inventory(write=False):
    data = inventory()
    target = PROJECT/'assets/dependencies.json'
    payload = json.dumps(data, ensure_ascii=True, indent=2)+'\n'
    if write:
        target.write_text(payload, encoding='utf8', newline='\n')
    elif target.read_text(encoding='utf8') != payload:
        raise ValueError('Review dependencies and regenerate the shipped inventory.')
    return data
