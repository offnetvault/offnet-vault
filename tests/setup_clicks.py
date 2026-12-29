"""Click through the real Setup file the way a person does.

Everything runs on an invisible desktop with a pretend Windows user folder.
Your own programs, Start menu, library and settings are never touched.
"""
import argparse
import ast
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import time
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hidden_desktop

project = Path(__file__).resolve().parents[1]
version = tomllib.loads((project/'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
name = f'Offline Vault {version}'
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--kit', action='store_true', help='test the Setup file in dist')
parser.add_argument('--setup', type=Path, help='test this Setup file')
parser.add_argument('--pictures', type=Path, help='save a picture of every window here')
args = parser.parse_args()
setup = (args.setup or project/'dist'/f'Offline-Vault-{version}-Windows-x64-Setup.exe').resolve()
# Ask Windows for the same two folders as Setup: local app data and Programs.
FOLDERS = '''
import ctypes, uuid
for value in ('F1B32785-6FBA-4FCF-9D55-7B8E7F157091', 'A77F5D77-2E2B-44C3-A6A2-ABA601054A51'):
    path, guid = ctypes.c_wchar_p(), (ctypes.c_byte*16).from_buffer_copy(uuid.UUID(value).bytes_le)
    assert ctypes.windll.shell32.SHGetKnownFolderPath(ctypes.byref(guid), 0, None, ctypes.byref(path)) == 0
    print(ascii(path.value))
'''


def expect(condition, *details):
    assert condition, details


class Person:
    """A pretend Windows user with an empty account."""
    def __init__(self, desktop, folder, label):
        self.desktop, self.label, self.shots = desktop, label, 0
        self.local = folder/'AppData/Local'
        self.menu = folder/'AppData/Roaming/Microsoft/Windows/Start Menu/Programs'
        self.program = self.local/name
        self.shortcut = self.menu/(name+'.lnk')
        self.backup = self.program/'Setup backup'
        self.env = {'USERPROFILE': folder, 'LOCALAPPDATA': self.local, 'APPDATA': folder/'AppData/Roaming'}
        for path in (self.local, self.menu):
            path.mkdir(parents=True)
        # Some PCs keep these folders elsewhere. Stop before starting Setup there.
        found = subprocess.run([sys.executable, '-I', '-c', FOLDERS], capture_output=True, text=True, check=True,
                               env={**os.environ, **{k: str(v) for k, v in self.env.items()}}).stdout
        expect([Path(ast.literal_eval(f)) for f in found.splitlines()] == [self.local, self.menu],
               'This PC would use its real folders. Nothing was started.', found)

    def files(self):
        kept = {str(p.relative_to(self.program)): hashlib.sha256(p.read_bytes()).hexdigest()
                for p in self.program.rglob('*') if p.is_file()} if self.program.exists() else {}
        return kept, self.shortcut.is_file()

    def open_setup(self):
        self.setup = self.desktop.start(setup, env=self.env)
        self.window = None

    def looks(self):
        self.window = self.desktop.window(self.setup, after=self.window)
        time.sleep(.15)

    def sees(self, *buttons, enter, next_window=True):
        """The window has exactly these buttons, and Enter presses this one."""
        if next_window:
            self.looks()
        if args.pictures:
            self.shots += 1
            self.window.picture(args.pictures/f'{self.label}-{self.shots:02}.png')
        shown = self.window.buttons
        # Windows labels the last one, Cancel or Close, in its own language.
        expect(shown[:-1] == list(buttons[:-1]) and len(shown) == len(buttons), shown, buttons)
        self.labels = dict(zip(buttons, shown))
        expect(self.window.enter == self.labels[enter], self.window.enter, enter)
        expect(self.window.title == name+' Setup', self.window.title)

    def press(self, label):
        self.window.press(self.labels[label])

    def setup_ends(self):
        expect(self.setup.wait() == 0)
        expect(not self.desktop.windows(), 'A window stayed open')

    def app(self):
        window = self.desktop.window(kind='OfflineVault.Desktop', seconds=60)
        path = self.program/'Offline Vault.exe'
        expect(path.is_file())
        return window, hidden_desktop.Process(window.pid)


FIRST = dict(buttons=('Install', 'Cancel'), enter='Install')
AGAIN = dict(buttons=('Open Offline Vault', 'Remove it from this PC', 'Cancel'), enter='Open Offline Vault')
REMOVE = dict(buttons=('Remove', 'Cancel'), enter='Cancel')
OPEN_NOW = dict(buttons=('Open now', 'Close'), enter='Open now')


def sees(person, page):
    person.sees(*page['buttons'], enter=page['enter'])


def install(person):
    person.open_setup()
    sees(person, FIRST)
    person.press('Install')
    sees(person, OPEN_NOW)
    expect((person.program/'App/OfflineVault.exe').is_file() and person.shortcut.is_file())


def same_file_three_times(desktop, folder):
    """What went wrong on a second PC: the same file asked to remove, then to restore."""
    person = Person(desktop, folder, 'same')
    # Cancel and the X both leave nothing behind.
    for leave in ('Cancel', None):
        person.open_setup()
        sees(person, FIRST)
        person.press(leave) if leave else person.window.close()
        person.setup_ends()
        expect(not any(person.local.iterdir()) and not any(person.menu.iterdir()))
    install(person)
    person.press('Close')
    person.setup_ends()
    # Two more times. Neither Enter, Cancel nor the X may remove anything.
    before = person.files()
    expect(before[1] and len(before[0]) >= 18)
    for leave in ('Cancel', None):
        person.open_setup()
        sees(person, AGAIN)
        person.press(leave) if leave else person.window.close()
        person.setup_ends()
        expect(person.files() == before)
    # Remove asks once more, and Cancel is what Enter presses.
    person.open_setup()
    sees(person, AGAIN)
    person.press('Remove it from this PC')
    sees(person, REMOVE)
    person.press('Cancel')
    person.setup_ends()
    expect(person.files() == before)
    person.open_setup()
    sees(person, AGAIN)
    person.press('Remove it from this PC')
    sees(person, REMOVE)
    person.press('Remove')
    person.sees('Close', enter='Close')
    person.press('Close')
    person.setup_ends()
    expect(not person.shortcut.exists() and not (person.program/'Offline Vault.exe').exists())
    # The same file puts it back exactly as it was.
    person.open_setup()
    sees(person, FIRST)
    person.press('Install')
    sees(person, OPEN_NOW)
    person.press('Close')
    person.setup_ends()
    expect(person.files() == before)
    print('Same file three times, Cancel, the X, removing and putting back passed.')


def open_and_close(desktop, folder):
    """Open now starts the app. While it is open, Setup can show it but not remove it."""
    person = Person(desktop, folder, 'open')
    install(person)
    person.press('Open now')
    person.setup_ends()
    window, app = person.app()
    try:
        state = person.program/'App/State'
        until = time.monotonic()+30
        while not (state/'instance.lock').exists() and time.monotonic() < until:
            time.sleep(.1)
        expect((state/'instance.lock').exists(), 'The app did not start')
        person.open_setup()
        sees(person, AGAIN)
        person.press('Open Offline Vault')
        person.setup_ends()
        time.sleep(1)
        expect(app.running() and len(desktop.windows('OfflineVault.Desktop')) == 1, 'Opened twice')
        person.open_setup()
        sees(person, AGAIN)
        person.press('Remove it from this PC')
        person.sees('Try again', 'Cancel', enter='Try again')
        person.press('Try again')
        person.sees('Try again', 'Cancel', enter='Try again')
        expect(person.shortcut.is_file() and app.running())
        window.close()
        expect(app.wait() == 0)
    finally:
        app.stop()
    until = time.monotonic()+20
    while time.monotonic() < until:  # the browser part may need a moment
        person.press('Try again')
        person.looks()
        if 'Remove' in person.window.buttons:
            break
    person.sees('Remove', 'Cancel', enter='Cancel', next_window=False)
    # Setup holds the lock during its question, so the app can't start meanwhile.
    try:
        (state/'instance.lock').read_bytes()
    except PermissionError:
        pass
    else:
        raise AssertionError('The app could start during the question')
    settings = state/'settings-of-this-person'
    settings.write_bytes(b'favorites and queue')
    person.press('Remove')
    person.sees('Close', enter='Close')
    person.press('Close')
    person.setup_ends()
    expect(settings.read_bytes() == b'favorites and queue')
    print('Open now, opening it from Setup, removing while open and kept settings passed.')


def unusual(desktop, folder):
    """Interrupted moves, a shortcut deleted by hand, two starts and another version."""
    person = Person(desktop, folder, 'unusual')
    # A leftover shortcut is never replaced.
    person.shortcut.write_bytes(b'mine')
    person.open_setup()
    person.sees('Close', enter='Close')
    person.press('Close')
    expect(person.setup.wait() == 1 and person.shortcut.read_bytes() == b'mine')
    person.shortcut.unlink()
    # Another version with settings stays. The new one does not open by itself.
    older = person.local/'Offline Vault 0.46.1/App/State'
    older.mkdir(parents=True)
    (older/'vault.sqlite').write_bytes(b'settings')
    person.open_setup()
    sees(person, FIRST)
    # A second start shows the window that is already waiting.
    second = desktop.start(setup, env=person.env)
    expect(second.wait() == 0 and len(desktop.windows()) == 1)
    person.press('Install')
    person.sees('Open now', 'Close', enter='Close')
    person.press('Close')
    person.setup_ends()
    expect((older/'vault.sqlite').read_bytes() == b'settings')
    before = person.files()
    # Power loss halfway through a removal.
    (person.program/'START HERE.txt').rename(person.backup/'START HERE.txt.saved')
    person.shortcut.rename(person.backup/(name+'.lnk.saved'))
    person.open_setup()
    person.sees('Repair', 'Cancel', enter='Repair')
    person.press('Repair')
    sees(person, OPEN_NOW)
    person.press('Close')
    person.setup_ends()
    expect(person.files() == before)
    # Without its shortcut the program still opens from here, and a
    # changed launcher does not.
    aside = person.shortcut.with_suffix('.aside')
    person.shortcut.rename(aside)
    launcher = person.program/'Offline Vault.exe'
    original = launcher.read_bytes()
    launcher.write_bytes(original[:-1]+b'x')
    person.open_setup()
    sees(person, AGAIN)
    person.press('Open Offline Vault')
    person.sees('Close', enter='Close')
    person.press('Close')
    expect(person.setup.wait() == 1 and not desktop.windows('OfflineVault.Desktop'))
    launcher.write_bytes(original)
    aside.rename(person.shortcut)
    expect(person.files() == before)
    print('Leftover shortcut, another version, two starts, repair and a changed program passed.')


if args.pictures:
    args.pictures.mkdir(parents=True, exist_ok=True)
began = time.monotonic()
hidden_desktop.run(same_file_three_times, open_and_close, unusual)
print(f'Setup clicks passed for {version} in {time.monotonic()-began:.0f} s.')
