"""Run a Windows program on an invisible desktop and press its buttons.

Nothing shows on the screen of the person using this PC. Their mouse,
keyboard focus, clipboard and open windows are never touched.
"""
import ctypes
from ctypes import wintypes
import itertools
import os
from pathlib import Path
import shutil
import struct
import tempfile
import threading
import time
import zlib

user = ctypes.WinDLL('user32', use_last_error=True)
kernel = ctypes.WinDLL('kernel32', use_last_error=True)
gdi = ctypes.WinDLL('gdi32', use_last_error=True)
HANDLE, HWND, DWORD, UINT, BOOL = wintypes.HANDLE, wintypes.HWND, wintypes.DWORD, wintypes.UINT, wintypes.BOOL
POINTER, INT, WPARAM, LPARAM, TEXT = ctypes.c_void_p, ctypes.c_int, wintypes.WPARAM, wintypes.LPARAM, wintypes.LPCWSTR
EACH = ctypes.WINFUNCTYPE(BOOL, HWND, LPARAM)
for library, name, result, *arguments in [
    (user, 'CreateDesktopW', HANDLE, TEXT, POINTER, POINTER, DWORD, DWORD, POINTER),
    (user, 'SetThreadDesktop', BOOL, HANDLE),
    (user, 'EnumDesktopWindows', BOOL, HANDLE, EACH, LPARAM),
    (user, 'EnumChildWindows', BOOL, HWND, EACH, LPARAM),
    (user, 'IsWindowVisible', BOOL, HWND),
    (user, 'IsWindowEnabled', BOOL, HWND),
    (user, 'GetWindowThreadProcessId', DWORD, HWND, POINTER),
    (user, 'GetClassNameW', INT, HWND, wintypes.LPWSTR, INT),
    (user, 'GetWindowLongW', wintypes.LONG, HWND, INT),
    (user, 'GetWindowRect', BOOL, HWND, POINTER),
    (user, 'PostMessageW', BOOL, HWND, UINT, WPARAM, LPARAM),
    (user, 'SendMessageTimeoutW', ctypes.c_ssize_t, HWND, UINT, WPARAM, POINTER, UINT, UINT, POINTER),
    (user, 'PrintWindow', BOOL, HWND, HANDLE, UINT),
    (user, 'GetDC', HANDLE, HWND),
    (user, 'ReleaseDC', INT, HWND, HANDLE),
    (gdi, 'CreateCompatibleDC', HANDLE, HANDLE),
    (gdi, 'CreateCompatibleBitmap', HANDLE, HANDLE, INT, INT),
    (gdi, 'SelectObject', HANDLE, HANDLE, HANDLE),
    (gdi, 'GetDIBits', INT, HANDLE, HANDLE, UINT, UINT, POINTER, POINTER, UINT),
    (gdi, 'DeleteObject', BOOL, HANDLE),
    (gdi, 'DeleteDC', BOOL, HANDLE),
    (kernel, 'OpenProcess', HANDLE, DWORD, BOOL, DWORD),
    (kernel, 'WaitForSingleObject', DWORD, HANDLE, DWORD),
    (kernel, 'GetExitCodeProcess', BOOL, HANDLE, POINTER),
    (kernel, 'TerminateProcess', BOOL, HANDLE, UINT),
    (kernel, 'CloseHandle', BOOL, HANDLE),
    (kernel, 'CreateProcessW', BOOL, TEXT, wintypes.LPWSTR, POINTER, POINTER, BOOL, DWORD, POINTER, TEXT, POINTER, POINTER),
]:
    function = getattr(library, name)
    function.restype, function.argtypes = result, arguments
DIALOG = '#32770'
numbers = itertools.count(1)


class Startup(ctypes.Structure):
    _fields_ = [('cb', DWORD), ('reserved', TEXT), ('desktop', wintypes.LPWSTR), ('title', TEXT),
                *[(f'n{i}', DWORD) for i in range(8)], ('show', wintypes.WORD), ('size', wintypes.WORD),
                ('data', POINTER), *[(f'h{i}', HANDLE) for i in range(3)]]


class Started(ctypes.Structure):
    _fields_ = [('process', HANDLE), ('thread', HANDLE), ('pid', DWORD), ('tid', DWORD)]


def check(value):
    if not value:
        raise ctypes.WinError(ctypes.get_last_error())
    return value


class Process:
    def __init__(self, pid, handle=None):
        self.pid = pid
        self.handle = handle or check(kernel.OpenProcess(0x101001, False, pid))  # wait, query, end

    def running(self):
        return kernel.WaitForSingleObject(self.handle, 0) == 258

    def wait(self, seconds=30):
        assert kernel.WaitForSingleObject(self.handle, int(seconds*1000)) == 0, 'The program is still running'
        code = DWORD()
        check(kernel.GetExitCodeProcess(self.handle, ctypes.byref(code)))
        return code.value

    def stop(self):
        if self.running():
            kernel.TerminateProcess(self.handle, 1)
            kernel.WaitForSingleObject(self.handle, 10000)


class Window:
    def __init__(self, handle):
        self.handle = handle
        pid = DWORD()
        user.GetWindowThreadProcessId(handle, ctypes.byref(pid))
        self.pid = pid.value
        self.kind = self.kind_of(handle)

    @staticmethod
    def kind_of(handle):
        name = ctypes.create_unicode_buffer(256)
        user.GetClassNameW(handle, name, 256)
        return name.value

    @staticmethod
    def text_of(handle):
        text, size = ctypes.create_unicode_buffer(1000), ctypes.c_size_t()
        user.SendMessageTimeoutW(handle, 0x000D, 1000, text, 2, 2000, ctypes.byref(size))  # WM_GETTEXT
        return text.value

    @property
    def title(self):
        return self.text_of(self.handle)

    @property
    def text(self):
        """What a plain message box says. Setup draws its own pages."""
        found = []

        @EACH
        def each(handle, _):
            if self.kind_of(handle) == 'Static':
                found.append(self.text_of(handle))
            return True
        user.EnumChildWindows(self.handle, each, 0)
        return '\n'.join(filter(None, found))

    def _buttons(self):
        found = []

        @EACH
        def each(handle, _):
            if self.kind_of(handle) == 'Button' and user.IsWindowVisible(handle):
                label = self.text_of(handle).replace('&', '').split('\n')[0]
                # Low style bits 1 and 15 mark the button that Enter presses.
                found.append((label, handle, user.GetWindowLongW(handle, -16) & 15 in (1, 15)))
            return True
        user.EnumChildWindows(self.handle, each, 0)
        return found

    @property
    def buttons(self):
        return [label for label, _, _ in self._buttons()]

    @property
    def enter(self):
        return next((label for label, _, default in self._buttons() if default), None)

    def press(self, label):
        handle = next((h for text, h, _ in self._buttons() if text == label), None)
        assert handle, f'No button {label!r}, only {self.buttons}'
        check(user.PostMessageW(handle, 0x00F5, 0, 0))  # BM_CLICK

    def close(self):
        user.PostMessageW(self.handle, 0x0010, 0, 0)  # WM_CLOSE, like the X

    def picture(self, path):
        box = wintypes.RECT()
        check(user.GetWindowRect(self.handle, ctypes.byref(box)))
        width, height = box.right-box.left, box.bottom-box.top
        screen = user.GetDC(None)
        canvas = gdi.CreateCompatibleDC(screen)
        bitmap = gdi.CreateCompatibleBitmap(screen, width, height)
        before = gdi.SelectObject(canvas, bitmap)
        user.PrintWindow(self.handle, canvas, 2)
        gdi.SelectObject(canvas, before)
        head = ctypes.create_string_buffer(struct.pack('<IiiHHIIiiII', 40, width, -height, 1, 32, 0, 0, 0, 0, 0, 0), 44)
        bits = ctypes.create_string_buffer(width*height*4)
        gdi.GetDIBits(canvas, bitmap, 0, height, bits, head, 0)
        gdi.DeleteObject(bitmap)
        gdi.DeleteDC(canvas)
        user.ReleaseDC(None, screen)
        rows = bytearray()
        for y in range(height):
            row = bits.raw[y*width*4:(y+1)*width*4]
            colors = bytearray(width*3)
            colors[0::3], colors[1::3], colors[2::3] = row[2::4], row[1::4], row[0::4]
            rows += b'\0'+colors

        def part(kind, data):
            return struct.pack('>I', len(data))+kind+data+struct.pack('>I', zlib.crc32(kind+data))
        with open(path, 'wb') as f:
            f.write(b'\x89PNG\r\n\x1a\n'+part(b'IHDR', struct.pack('>IIBBBBB', width, height, 8, 2, 0, 0, 0))
                    + part(b'IDAT', zlib.compress(bytes(rows), 9))+part(b'IEND', b''))


class Desktop:
    """Belongs to one thread. Use run() instead of creating it yourself."""
    def __init__(self):
        self.name = f'OffNetVaultTest-{os.getpid()}-{next(numbers)}'
        self.handle = check(user.CreateDesktopW(self.name, None, None, 0, 0x10000000, None))
        check(user.SetThreadDesktop(self.handle))
        self.processes = []

    def start(self, program, *arguments, env=None, cwd=None):
        startup = Startup(cb=ctypes.sizeof(Startup), desktop=self.name)
        started = Started()
        line = ctypes.create_unicode_buffer(' '.join(f'"{a}"' for a in (program, *arguments)))
        values = {**os.environ, **{k: str(v) for k, v in (env or {}).items()}}
        block = ctypes.create_unicode_buffer(
            ''.join(f'{k}={v}\0' for k, v in sorted(values.items(), key=lambda x: x[0].upper()))+'\0')
        check(kernel.CreateProcessW(str(program), line, None, None, False, 0x08000400, block,
                                    str(cwd) if cwd else None, ctypes.byref(startup), ctypes.byref(started)))
        kernel.CloseHandle(started.thread)
        self.processes.append(Process(started.pid, started.process))
        return self.processes[-1]

    def windows(self, kind=DIALOG):
        found = []

        @EACH
        def each(handle, _):
            if user.IsWindowVisible(handle) and Window.kind_of(handle) == kind:
                found.append(Window(handle))
            return True
        user.EnumDesktopWindows(self.handle, each, 0)
        return found

    def window(self, process=None, kind=DIALOG, after=None, seconds=30):
        """Wait for a window of this process, other than the one before it."""
        until = time.monotonic()+seconds
        while time.monotonic() < until:
            for w in self.windows(kind):
                if (process is None or w.pid == process.pid) and (after is None or w.handle != after.handle):
                    if kind != DIALOG or w.buttons:
                        return w
            assert process is None or process.running(), 'The program ended without showing a window'
            time.sleep(.03)
        raise AssertionError('No window appeared')

    def end(self):
        # Only programs on this invisible desktop, so never the person's own.
        for kind in (DIALOG, 'OffNetVault.Desktop', 'OffNetVault.Preview', 'OfflineVault.Desktop'):
            for w in self.windows(kind):
                Process(w.pid).stop()
        for process in self.processes:
            process.stop()


def run(*jobs):
    """Run each job(desktop, folder) at the same time, with its own empty folder."""
    problems = []

    def body(job):
        desktop = None
        folder = Path(tempfile.mkdtemp(prefix='ov-person-')).resolve()
        try:
            desktop = Desktop()
            job(desktop, folder)
        except BaseException as problem:
            problems.append((job.__name__, problem))
        finally:
            if desktop:
                desktop.end()
            # The app's browser part can hold a file for a moment longer.
            for _ in range(60):
                shutil.rmtree(folder, ignore_errors=True)
                if not folder.exists():
                    break
                time.sleep(.25)
            else:
                problems.append((job.__name__, AssertionError(f'Could not remove {folder}')))
    threads = [threading.Thread(target=body, args=(job,)) for job in jobs]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    for name, problem in problems[1:]:
        print(name, 'also failed:', repr(problem))
    if problems:
        raise problems[0][1]
