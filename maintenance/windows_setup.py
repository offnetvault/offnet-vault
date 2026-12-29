"""Build inputs and read-only checks for the per-user Windows setup."""
from pathlib import Path
import argparse
import hashlib
import re
import struct
import subprocess
import sys
import tomllib

project = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(project/'tests'))
sys.path.insert(0, str(project/'maintenance'))
from distribution import NAMES, check_inputs, check_kit, markers, require
from release_check import release
import runtime_imports

version = tomllib.loads((project/'Cargo.toml').read_text())['package']['version']
require(re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+', version), 'Review setup version')
dist = project/'dist'
prefix = 'Offline-Vault-'+version+'-Windows-x64'
output = dist/(prefix+'-Setup.exe')
record = output.with_suffix('.exe.sha256')
source = project/'local'/('setup-'+version+'.rs')


def sha(data):
    return hashlib.sha256(data).hexdigest().upper()


def payload():
    pins = release(dist, version)
    require(set(pins) == NAMES, 'Unexpected kit')
    check_kit(dist, prefix, check_inputs())
    lines = ['static FILES: &[(&str, &[u8], &str)] = &[']
    for name in sorted(NAMES):
        require(re.fullmatch(r'[A-Za-z0-9 ./_-]+', name), 'Unexpected file name')
        lines.append(f'    ("{name}", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), '
                     f'"/../dist/{prefix}/{name}")), "{pins[name]}"),')
    lines.append('];')
    return ('\n'.join(lines)+'\n').encode('ascii')


def private_exe(data):
    # Inspect the PE32+ certificate table only. Never label a file trusted
    # based on table presence. A signed release requires a separate review.
    require(data[:2] == b'MZ' and 1024 <= len(data) <= 96*1024*1024, 'Unexpected executable')
    header = struct.unpack_from('<I',data,60)[0]
    optional = header + 24
    require(optional+152 <= len(data) and data[header:header+6] == b'PE\x00\x00\x64\x86'
            and struct.unpack_from('<H', data, optional)[0] == 0x20b
            and struct.unpack_from('<H', data, header+20)[0] >= 152
            and struct.unpack_from('<I', data, optional+108)[0] >= 5, 'Expected Windows x64 PE32+')
    require(struct.unpack_from('<II', data, optional+112+4*8) == (0, 0),
            'Unexpected certificate table. Review before changing the private signing policy.')


def inspect_setup(data):
    private_exe(data)
    require(b'requestedExecutionLevel level="asInvoker"' in data, 'Missing per-user manifest')
    # Exclude only the exact embedded kit binaries which were checked separately.
    for name in sorted(NAMES):
        if name.endswith(('.exe','.dll')):
            original = (dist/prefix/name).read_bytes()
            require(data.count(original)==1, 'Expected exactly one embedded copy of '+name)
            data = data.replace(original, b'\x00')
    require(not markers(data), 'Review Windows setup build paths or private markers')


def create(path, content):
    with path.open('xb') as f:
        f.write(content)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    options = parser.add_mutually_exclusive_group(required=True)
    for option in ('prepare', 'stage', 'verify'):
        options.add_argument('--'+option, action='store_true')
    args = parser.parse_args()
    if args.prepare or args.stage:
        contents = payload()
        if args.prepare and not source.exists():
            source.parent.mkdir(parents=True, exist_ok=True)
            create(source, contents)
        require(source.read_bytes() == contents, 'Setup inputs changed')
        if args.prepare:
            return
    else:
        require(set(release(dist, version)) == NAMES, 'Unexpected package layout')
    runtime_imports.check_programs({n: dist/prefix/n for n in NAMES if n.endswith(('.exe','.dll'))})
    for name in ('Offline Vault.exe','App/OfflineVault.exe'):
        private_exe((dist/prefix/name).read_bytes())
    if args.stage:
        require(not output.exists() and not record.exists(), 'Keep the existing setup files')
        build = project/'desktop/target/release/vault-setup.exe'
        data = build.read_bytes()
        inspect_setup(data)
        runtime_imports.check_file('Setup', build)
        result = subprocess.run([build, '--self-test'], cwd=project, timeout=75,
                                creationflags=subprocess.CREATE_NO_WINDOW, capture_output=True)
        require(result.returncode == 0 and b'Setup self-test passed' in result.stdout
                and b'Visual C++ checks passed' in result.stdout
                and b'Setup readiness passed' in result.stdout
                and b'Settings check passed' in result.stdout
                and b'Reversible removal passed' in result.stdout,
                'Setup test failed '+result.stderr.decode(errors='replace')[:350])
        require(build.read_bytes() == data, 'Build changed during self-test')
        print(result.stdout.decode().strip())
        create(output, data)
        create(record, (sha(data)+'  '+output.name+'\n').encode('ascii'))
    data = output.read_bytes()
    inspect_setup(data)
    require(record.read_text(encoding='ascii').splitlines() == [sha(data)+'  '+output.name],
            'Setup differs from its checksum file')
    if args.verify:
        runtime_imports.check_file('Setup', output)
        print('Setup and launcher have no direct Visual C++ runtime imports.')
    print('Setup, launcher and service are unsigned.')
    print(output.name, len(data), sha(data))


if __name__ == '__main__':
    main()
