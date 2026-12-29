"""A start that fails must say why, and a normal close must stay quiet.

Runs throwaway copies on an invisible desktop with a pretend Windows user folder.
"""
from pathlib import Path
import shutil
import subprocess
import sys
import time
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hidden_desktop

project = Path(__file__).resolve().parents[1]
version = tomllib.loads((project/'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
runtime = [row.split()[1] for row in (project/'native/runtime.sha256').read_text().splitlines()]


def start(desktop, folder, damage=lambda app: None):
    if '--kit' in sys.argv:
        shutil.copytree(project/'dist'/f'Offline-Vault-{version}-Windows-x64', folder/'app')
    else:
        build = project/'target/release'
        (folder/'app/App').mkdir(parents=True)
        shutil.copy2(project/'desktop/target/release/vault-desktop.exe', folder/'app/Offline Vault.exe')
        shutil.copy2(build/'offline-vault.exe', folder/'app/App/OfflineVault.exe')
        for name in runtime:
            shutil.copy2(build/name, folder/'app/App'/name)
    damage(folder/'app/App')
    local, roaming = folder/'AppData/Local', folder/'AppData/Roaming'
    for path in (local, roaming):
        path.mkdir(parents=True)
    return desktop.start(folder/'app/Offline Vault.exe', cwd=folder,
                         env={'USERPROFILE': folder, 'LOCALAPPDATA': local, 'APPDATA': roaming})


def says(desktop, process, words):
    message = desktop.window(process, seconds=40)
    assert words in message.text and message.title == 'Offline Vault', (message.title, message.text)
    message.close()
    assert process.wait() == 1


def opened(desktop, process):
    window = desktop.window(process, kind='OfflineVault.Desktop', seconds=60)
    time.sleep(2)
    return window


def opened_inside_the_zip(desktop, folder):
    says(desktop, start(desktop, folder, shutil.rmtree), 'Extract the whole ZIP first')


def damaged_file(desktop, folder):
    says(desktop, start(desktop, folder, lambda app: (app/runtime[-1]).write_bytes(b'damaged')), runtime[-1])


def service_stopped(desktop, folder):
    process = start(desktop, folder)
    opened(desktop, process)
    # Only the service that this launcher started.
    query = f'(Get-CimInstance Win32_Process -Filter "ParentProcessId={process.pid} AND Name=\'OfflineVault.exe\'").ProcessId'
    service = subprocess.run(['powershell', '-NoProfile', '-NonInteractive', '-Command', query], check=True,
                             capture_output=True, text=True, creationflags=subprocess.CREATE_NO_WINDOW).stdout
    hidden_desktop.Process(int(service)).stop()
    says(desktop, process, 'The local service stopped.')


def normal_close(desktop, folder):
    process = start(desktop, folder)
    opened(desktop, process).close()
    assert process.wait() == 0 and not desktop.windows(), 'A normal close showed a message'


hidden_desktop.run(opened_inside_the_zip, damaged_file, service_stopped, normal_close)
print('A missing App folder, a damaged file and a stopped service were explained. A normal close stayed quiet.')
