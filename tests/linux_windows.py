"""Open the real Linux window on invisible screens and check what it does.

Every part has its own screen, message bus and home folder. Nothing shows up, and
nothing that belongs to this user is read or changed. Needs Xvfb, dbus-daemon and
WebKitGTK 4.1. Run it as a normal user, because the window refuses to be root.

usage: python3 tests/linux_windows.py          the programs in target
       python3 tests/linux_windows.py --kit    the finished package in dist
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import ctypes
import itertools
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

sys.path.insert(0, str(Path(__file__).resolve().parent))
from program import EXE, KIT, PROJECT, SERVICE

LAUNCHER = "offnet-vault"
NUMBERS = itertools.count(100+os.getpid() % 300*30)


class Attributes(ctypes.Structure):
    _fields_ = [("place", ctypes.c_int*6), ("visual", ctypes.c_void_p), ("root", ctypes.c_ulong), ("kinds", ctypes.c_int*4),
                ("backing", ctypes.c_ulong*2), ("save_under", ctypes.c_int), ("colors", ctypes.c_ulong), ("installed", ctypes.c_int),
                ("shown", ctypes.c_int), ("events", ctypes.c_long*3), ("override", ctypes.c_int), ("screen", ctypes.c_void_p)]


class Message(ctypes.Structure):
    _fields_ = [("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("sent", ctypes.c_int), ("display", ctypes.c_void_p),
                ("window", ctypes.c_ulong), ("message", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long*5),
                ("rest", ctypes.c_long*24)]


def library():
    x = ctypes.CDLL("libX11.so.6")
    pointer, number = ctypes.c_void_p, ctypes.c_ulong
    for name, result, *arguments in [
        ("XOpenDisplay", pointer, ctypes.c_char_p), ("XDefaultRootWindow", number, pointer),
        ("XInternAtom", number, pointer, ctypes.c_char_p, ctypes.c_int),
        ("XQueryTree", ctypes.c_int, pointer, number, pointer, pointer, pointer, pointer),
        ("XGetWindowAttributes", ctypes.c_int, pointer, number, pointer),
        ("XFetchName", ctypes.c_int, pointer, number, pointer), ("XFree", ctypes.c_int, pointer),
        ("XSendEvent", ctypes.c_int, pointer, number, ctypes.c_int, ctypes.c_long, pointer),
        ("XSync", ctypes.c_int, pointer, ctypes.c_int), ("XCloseDisplay", ctypes.c_int, pointer),
    ]:
        function = getattr(x, name)
        function.restype, function.argtypes = result, arguments
    x.XInitThreads()
    # A window can close while this test looks at it. That is no error here.
    x.ignore = ctypes.CFUNCTYPE(ctypes.c_int, pointer, pointer)(lambda *_: 0)
    x.XSetErrorHandler(x.ignore)
    return x


X = library()


class Screen:
    """One invisible screen with its own message bus and home folder."""
    def __init__(self, folder):
        self.home = folder/"home"
        run = folder/"run"
        self.home.mkdir()
        run.mkdir(mode=0o700)
        self.started = []
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("XDG_", "WAYLAND_", "DBUS_", "GTK_"))}
        self.env.update(HOME=str(self.home), XDG_RUNTIME_DIR=str(run), LANG="C.UTF-8", NO_AT_BRIDGE="1")
        for number in itertools.islice(NUMBERS, 20):
            ready, tell = os.pipe()
            self.server = subprocess.Popen(["Xvfb", f":{number}", "-screen", "0", "1600x1000x24", "-nolisten", "tcp", "-displayfd", str(tell)],
                                           pass_fds=[tell], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            os.close(tell)
            with open(ready) as answer:
                if answer.readline().strip():
                    break
            self.server.wait()
        else:
            raise RuntimeError("No free screen number")
        self.env["DISPLAY"] = f":{number}"
        self.bus = subprocess.Popen(["dbus-daemon", "--session", "--nofork", "--print-address"], env=self.env,
                                    stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        self.env["DBUS_SESSION_BUS_ADDRESS"] = self.bus.stdout.readline().strip()
        self.display = X.XOpenDisplay(self.env["DISPLAY"].encode())
        assert self.display, "The invisible screen did not open"

    def close(self):
        for process in self.started:
            if process.poll() is None:
                process.kill()
                process.wait()
        X.XCloseDisplay(self.display)
        for process in (self.bus, self.server):
            process.terminate()
            process.wait()

    def start(self, program, *arguments):
        process = subprocess.Popen([program, *arguments], cwd=self.home, env=self.env, stdin=subprocess.DEVNULL,
                                   stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, text=True)
        self.started.append(process)
        return process

    def windows(self):
        """Every window that shows, with its title."""
        root, parent, count = ctypes.c_ulong(), ctypes.c_ulong(), ctypes.c_uint()
        children, found = ctypes.POINTER(ctypes.c_ulong)(), {}
        X.XQueryTree(self.display, X.XDefaultRootWindow(self.display), *map(ctypes.byref, (root, parent, children, count)))
        for window in children[:count.value]:
            state, name = Attributes(), ctypes.c_char_p()
            if X.XGetWindowAttributes(self.display, window, ctypes.byref(state)) and state.shown == 2 \
                    and X.XFetchName(self.display, window, ctypes.byref(name)):
                found[window] = name.value.decode()
        if children:
            X.XFree(children)
        return found

    def wait(self, wanted, process, seconds=40):
        end = time.monotonic()+seconds
        while time.monotonic() < end:
            found = [w for w, title in self.windows().items() if wanted(w, title)]
            if found:
                return found[0]
            assert process.poll() is None, (process.returncode, process.stderr.read())
            time.sleep(.1)
        raise AssertionError(f"No window. Showing: {self.windows()}")

    def ask_to_close(self, window):
        """What the X in the corner sends."""
        event = Message(type=33, window=window, message=X.XInternAtom(self.display, b"WM_PROTOCOLS", 0), format=32)
        event.data[0] = X.XInternAtom(self.display, b"WM_DELETE_WINDOW", 0)
        X.XSendEvent(self.display, window, 0, 0, ctypes.byref(event))
        X.XSync(self.display, 0)

    def explains(self, process, words, before=()):
        """One message says why, then the program ends with a failure."""
        self.ask_to_close(self.wait(lambda w, title: title == "OffNet Vault" and w not in before, process))
        assert process.wait(15) == 1
        said = process.stderr.read()
        assert words in said, said


def running(name, parent):
    found = []
    for process in Path("/proc").glob("[0-9]*"):
        try:
            state = (process/"stat").read_text().rsplit(")", 1)[1].split()
            if int(state[1]) == parent and name in (process/"cmdline").read_bytes().split(b"\0")[0].decode():
                found.append(int(process.name))
        except OSError:
            pass
    return found


def program(folder):
    """A fresh copy of the finished package, or the same layout from target."""
    copy = folder/"OffNet Vault é"
    if "--kit" in sys.argv:
        shutil.copytree(KIT.parent, copy)
    else:
        (copy/"App").mkdir(parents=True)
        shutil.copy(PROJECT/"desktop/target/release/vault-desktop", copy/LAUNCHER)
        shutil.copy(EXE, copy/"App"/SERVICE)
    return copy/LAUNCHER


def self_test(screen, app):
    process = screen.start(app, "--self-test")
    assert process.wait(80) == 0, process.stderr.read()


def missing_app_folder(screen, app):
    shutil.rmtree(app.parent/"App")
    screen.explains(screen.start(app), "Unpack the whole download first")


def damaged_service(screen, app):
    with (app.parent/"App"/SERVICE).open("ab") as file:
        file.write(b"damaged")
    screen.explains(screen.start(app), "does not match this desktop release")


def stopped_service(screen, app):
    process = screen.start(app)
    window = screen.wait(lambda w, title: title.startswith("OffNet Vault"), process)
    time.sleep(2)
    service, = running(SERVICE, process.pid)
    os.kill(service, signal.SIGKILL)
    screen.explains(process, "The local service stopped.", before=[window])


def normal_day(screen, app):
    process = screen.start(app)
    window = screen.wait(lambda w, title: title.startswith("OffNet Vault"), process)
    time.sleep(2)
    again = screen.start(app)
    assert again.wait(15) == 0 and len(running(SERVICE, process.pid)) == 1, "The second start did not end quietly"
    assert len(screen.windows()) == 1, screen.windows()
    service, = running(SERVICE, process.pid)
    screen.ask_to_close(window)
    assert process.wait(30) == 0 and not screen.windows(), "A normal close showed a message"
    assert not Path(f"/proc/{service}").exists(), "The service is still running"
    left = [str(p.relative_to(screen.home)) for p in screen.home.rglob("*") if p.is_file()]
    assert not [name for name in left if "webkit" in name.lower() or "vault" in name.lower()], left


def no_screen(screen, app):
    del screen.env["DISPLAY"]
    process = screen.start(app)
    assert process.wait(20) == 1
    said = process.stderr.read()
    assert "--browser" in said, said


def cargo_tests():
    """The window tests of the launcher. Each needs a process and a screen of its own."""
    built = subprocess.run(["cargo", "test", "--offline", "--locked", "--no-run", "--message-format", "json",
                            "--manifest-path", PROJECT/"desktop/Cargo.toml"], check=True, stdout=subprocess.PIPE, text=True)
    messages = [json.loads(line) for line in built.stdout.splitlines() if line.startswith("{")]
    binary, = [m["executable"] for m in messages if m.get("executable") and m["profile"]["test"]]
    names = subprocess.run([binary, "--ignored", "--list"], check=True, stdout=subprocess.PIPE, text=True).stdout
    names = [line.rsplit(":", 1)[0] for line in names.splitlines() if line.endswith(": test")]

    def one(name):
        def test(screen, _):
            process = screen.start(binary, "--ignored", "--exact", name)
            assert process.wait(150) == 0, process.stderr.read()
        test.__name__ = name.rsplit("::", 1)[-1]
        return test

    def book_pages(screen, _):
        process = screen.start(sys.executable, "-I", "-B", PROJECT/"tests/book_pages.py", "--window", binary)
        assert process.wait(150) == 0, process.stderr.read()

    # The book test starts that one itself, with a made-up book.
    return [one(name) for name in names if not name.endswith("::follow_prepared_steps")]+[book_pages]


def run(part):
    began = time.monotonic()
    problem = ""
    with tempfile.TemporaryDirectory(prefix="ov-screen-", ignore_cleanup_errors=True) as name:
        folder = Path(name).resolve()
        try:
            screen = Screen(folder)
            try:
                part(screen, program(folder))
            finally:
                screen.close()
        except Exception:
            problem = traceback.format_exc()
    return part.__name__, problem, time.monotonic()-began


def main():
    if os.geteuid() == 0:
        raise SystemExit("Run this as a normal user. The window refuses to be root.")
    parts = [self_test, missing_app_folder, damaged_service, stopped_service, normal_day, no_screen]
    if "--kit" not in sys.argv:
        parts = cargo_tests()+parts
    failed = 0
    with ThreadPoolExecutor(6) as pool:
        for name, problem, seconds in pool.map(run, parts):
            failed += bool(problem)
            print("FAIL" if problem else "ok  ", f"{seconds:5.1f}s", name, flush=True)
            if problem:
                print(problem, flush=True)
    raise SystemExit(f"{failed} of {len(parts)} parts failed." if failed else None)


if __name__ == "__main__":
    main()
