"""Click through the real Setup file the way a person does.

Everything runs on an invisible desktop with a pretend Windows user folder.
Your own programs, Start menu, library and settings are never touched.
"""
import argparse
import ast
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import tomllib

sys.path.insert(0, str(Path(__file__).resolve().parent))
import hidden_desktop
import update

project = Path(__file__).resolve().parents[1]
version = tomllib.loads((project/'Cargo.toml').read_text(encoding='utf-8'))['package']['version']
name = f'OffNet Vault {version}'
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('--kit', action='store_true', help='test the Setup file in dist')
parser.add_argument('--setup', type=Path, help='test this Setup file')
parser.add_argument('--older', type=Path, nargs='+', metavar='SETUP',
                    help='install these earlier Setup files first, then move the settings of the first one')
parser.add_argument('--pictures', type=Path, help='save a picture of every window here')
args = parser.parse_args()
setup = (args.setup or project/'dist'/f'OffNet-Vault-{version}-Windows-x64-Setup.exe').resolve()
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

    def open_setup(self, file=setup):
        self.setup = self.desktop.start(file, env=self.env)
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

    def app(self, picture=None, kind='OffNetVault.Desktop'):
        """The app window, once its own service has opened the settings."""
        window = self.desktop.window(kind=kind, seconds=60)
        if args.pictures and picture:
            time.sleep(3)
            window.picture(args.pictures/f'{self.label}-{picture}.png')
        return window, hidden_desktop.Process(window.pid)


FIRST = dict(buttons=('Install', 'Cancel'), enter='Install')
AGAIN = dict(buttons=('Open OffNet Vault', 'Remove it from this PC', 'Cancel'), enter='Open OffNet Vault')
REMOVE = dict(buttons=('Remove', 'Cancel'), enter='Cancel')
OPEN_NOW = dict(buttons=('Open now', 'Close'), enter='Open now')
COPY, WITHOUT = 'Install and copy my settings', 'Install without my settings'
SETTINGS = dict(buttons=(COPY, WITHOUT, 'Cancel'), enter=COPY)
BUSY = dict(buttons=('Try again', 'Cancel'), enter='Try again')


def sees(person, page):
    person.sees(*page['buttons'], enter=page['enter'])


def until(ready, problem, seconds=30):
    end = time.monotonic()+seconds
    while not ready():
        expect(time.monotonic() < end, problem)
        time.sleep(.1)


def install(person):
    person.open_setup()
    sees(person, FIRST)
    person.press('Install')
    sees(person, OPEN_NOW)
    expect((person.program/'App/OffNetVault.exe').is_file() and person.shortcut.is_file())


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
    expect(not person.shortcut.exists() and not (person.program/'OffNet Vault.exe').exists())
    # The same file puts it back exactly as it was.
    person.open_setup()
    sees(person, FIRST)
    person.press('Install')
    sees(person, OPEN_NOW)
    person.press('Close')
    person.setup_ends()
    expect(person.files() == before)
    print('Same file three times, Cancel, the X, removing and putting back passed.')


def try_again(person):
    def ready():  # the browser part may need a moment
        person.press('Try again')
        person.looks()
        return 'Try again' not in person.window.buttons
    until(ready, 'Setup still finds the app open')


def open_and_close(desktop, folder):
    """Open now starts the app. While it is open, Setup can show it but not remove it."""
    person = Person(desktop, folder, 'open')
    install(person)
    person.press('Open now')
    person.setup_ends()
    window, app = person.app()
    try:
        state = person.program/'App/State'
        until((state/'instance.lock').exists, 'The app did not start')
        person.open_setup()
        sees(person, AGAIN)
        person.press('Open OffNet Vault')
        person.setup_ends()
        time.sleep(1)
        expect(app.running() and len(desktop.windows('OffNetVault.Desktop')) == 1, 'Opened twice')
        person.open_setup()
        sees(person, AGAIN)
        person.press('Remove it from this PC')
        sees(person, BUSY)
        person.press('Try again')
        sees(person, BUSY)
        expect(person.shortcut.is_file() and app.running())
        window.close()
        expect(app.wait() == 0)
    finally:
        app.stop()
    try_again(person)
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
    # A newer version is mentioned, and its settings are not offered.
    newer, older = (person.local/f'Offline Vault {n}/App/State/vault.sqlite' for n in ('9999.0.0', '0.46.1'))
    for settings in (newer, older):
        settings.parent.mkdir(parents=True)
        settings.write_bytes(b'settings')
    person.open_setup()
    sees(person, FIRST)
    person.press('Install')
    person.sees('Open now', 'Close', enter='Close')
    person.press('Close')
    person.setup_ends()
    expect(person.program.is_dir() and not (person.program/'App/State').exists())
    person.program.rename(person.local/'aside')
    person.shortcut.unlink()
    newer.unlink()
    # An older version stays as it is when the person starts fresh.
    person.open_setup()
    sees(person, SETTINGS)
    # A second start shows the window that is already waiting.
    second = desktop.start(setup, env=person.env)
    expect(second.wait() == 0 and len(desktop.windows()) == 1)
    person.press(WITHOUT)
    sees(person, OPEN_NOW)
    person.press('Close')
    person.setup_ends()
    expect(older.read_bytes() == b'settings' and not (person.program/'App/State').exists())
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
    launcher = person.program/'OffNet Vault.exe'
    original = launcher.read_bytes()
    launcher.write_bytes(original[:-1]+b'x')
    person.open_setup()
    sees(person, AGAIN)
    person.press('Open OffNet Vault')
    person.sees('Close', enter='Close')
    person.press('Close')
    expect(person.setup.wait() == 1 and not desktop.windows('OffNetVault.Desktop'))
    launcher.write_bytes(original)
    aside.rename(person.shortcut)
    expect(person.files() == before)
    print('Leftover shortcut, other versions, two starts, repair and a changed program passed.')


def settings_come_along(desktop, folder):
    """The library, favorites, queue and added model of an older version show up in the new one."""
    person = Person(desktop, folder, 'settings')
    versions, libraries = {}, [folder/'My library', folder/'Tried once & left']
    if args.older:
        for file, library in zip(args.older, libraries, strict=False):
            before = set(person.local.glob('Off* Vault *'))
            person.open_setup(file.resolve())
            person.looks()  # earlier Setup files used other words, so go by position
            person.window.press(person.window.buttons[0])
            person.looks()
            person.window.press(person.window.buttons[-1])
            person.setup_ends()
            program, = set(person.local.glob('Off* Vault *'))-before
            versions[program] = program.name.split()[-1]
            expect(versions[program] != version, 'Choose earlier Setup files')
            update.create(program, versions[program], library)
    else:
        # The same program under two earlier names, so this needs no other files.
        install(person)
        person.press('Close')
        person.setup_ends()
        for number, library in zip(('0.46.1', '0.46.2'), libraries):
            program = person.local/f'Offline Vault {number}'
            shutil.copytree(person.program, program)
            versions[program] = version
            update.create(program, version, library)
        shutil.rmtree(person.program)
        person.shortcut.unlink()
    # The person used the first one. A second one was only tried, so Setup asks which.
    older, *others = versions
    old, library = versions[older], libraries[0]
    names = sorted((p.name for p in versions), key=lambda n: [int(x) for x in n.split()[-1].split('.')], reverse=True)
    labels = [f'{COPY} from {n}' for n in names] if others else [COPY]
    page = dict(buttons=(*labels, WITHOUT, 'Cancel'), enter=labels[0])
    choice = f'{COPY} from {older.name}' if others else COPY
    menu = sorted(person.menu.iterdir())
    # The older version is still open. Setup asks to close it, and Cancel changes nothing.
    database, = (older/'App/State/Vaults').glob('*/vault.sqlite')
    saved = database.read_bytes()
    launcher, = older.glob('Off* Vault.exe')  # called Offline Vault up to 0.46.34
    desktop.start(launcher, env=person.env)
    window, app = person.app(kind=launcher.stem.replace(' ', '')+'.Desktop')
    until(lambda: database.read_bytes() != saved, 'The older version did not open its library')
    person.open_setup()
    sees(person, page)
    person.press(choice)
    sees(person, BUSY)
    person.press('Cancel')
    person.setup_ends()
    expect(app.running() and not person.program.exists() and sorted(person.menu.iterdir()) == menu)
    person.open_setup()
    sees(person, page)
    person.press(choice)
    sees(person, BUSY)
    window.close()
    expect(app.wait() == 0)
    before, kept = [update.snapshot(p) for p in versions], update.snapshot(library)
    try_again(person)
    person.sees(*OPEN_NOW['buttons'], enter=OPEN_NOW['enter'], next_window=False)
    # Exactly the same settings, without the lock of the older version.
    copied = update.snapshot(person.program/'App/State')
    lock = Path('instance.lock')
    expect(copied == {k: v for k, v in update.snapshot(older/'App/State').items() if k != lock} and len(copied) == 2)
    # Open now goes straight to the library. The welcome page would leave the settings alone.
    settings = person.program/database.relative_to(older)
    saved = settings.read_bytes()
    person.press('Open now')
    person.setup_ends()
    window, app = person.app('app')
    until(lambda: settings.read_bytes() != saved, 'The new version did not open the library')
    window.close()
    expect(app.wait() == 0)
    update.reopen(person.program, version, library)
    expect([update.snapshot(p) for p in versions] == before and update.snapshot(library) == kept)
    # Opened again, the same file only offers what it always does.
    person.open_setup()
    sees(person, AGAIN)
    person.press('Cancel')
    person.setup_ends()
    update.reopen(older, old, library)
    print(f'Settings came along from {old if args.older else "the older version the person picked"}. It was not changed.')


if args.pictures:
    args.pictures.mkdir(parents=True, exist_ok=True)
began = time.monotonic()
hidden_desktop.run(same_file_three_times, open_and_close, unusual, settings_come_along)
print(f'Setup clicks passed for {version} in {time.monotonic()-began:.0f} s.')
