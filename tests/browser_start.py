"""Run only temporary copies. No Explorer, existing profiles, or external URLs."""
import argparse
import ctypes
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import tomllib
import urllib.request
import _winapi

sys.path.insert(0,str(Path(__file__).resolve().parent))
from setup import EXE, PROJECT, service
from browser_access import credential
from desktop_session import local_client

VERSION = tomllib.loads((PROJECT/'Cargo.toml').read_text())['package']['version']
KIT = PROJECT/'dist'/f'Offline-Vault-{VERSION}-Windows-x64'
DLLS = [row.split()[1] for row in (PROJECT/'native/runtime.sha256').read_text().splitlines()]
OPEN, PREVIEW = 'Open Vault.cmd', 'Preview offline.cmd'
READER, EXPORT = 'Temporary reader.cmd', 'Export old favorites.cmd'


def run_script(directory, name, temp, console=None):
    assert name in (OPEN, PREVIEW, READER, EXPORT)
    # Use only a fixed script name. Do not forward arbitrary arguments.
    return subprocess.Popen([Path(os.environ['SystemRoot'])/'System32/cmd.exe',
                             '/d','/v:off','/c',name,'--open'],
                            cwd=directory,stdin=subprocess.DEVNULL,stdout=console or subprocess.PIPE,
                            stderr=subprocess.STDOUT,creationflags=0 if console else subprocess.CREATE_NO_WINDOW,
                            env=dict(os.environ,TEMP=str(temp),TMP=str(temp)))


def rejected(directory, name, temp, reason):
    with run_script(directory,name,temp) as p:
        output = p.communicate(timeout=12)[0]
        assert p.returncode == 1 and reason in output,(name,p.returncode,output[:650])


def check_busy_port(directory, binary, temp, exclusive):
    # A listener able to return a copied logo should see no TCP connection.
    with socket.socket() as other:
        if exclusive:
            other.setsockopt(socket.SOL_SOCKET,socket.SO_EXCLUSIVEADDRUSE,1)
        other.bind(('127.0.0.1',8747))
        other.listen()
        rejected(directory,OPEN,temp,b'Port 8747 is busy')
        for args in ([], ['--open']):
            run=subprocess.run([binary,*args],cwd=temp,stdin=subprocess.DEVNULL,
                capture_output=True,creationflags=subprocess.CREATE_NO_WINDOW,timeout=10)
            assert run.returncode==3 and b'No browser opened' in run.stderr,run
        other.setblocking(False)
        try:
            conn,_=other.accept()
        except BlockingIOError:
            pass
        else:
            conn.close()
            raise AssertionError('Contacted an unverified listener')
    assert not (binary.parent/'State').exists()


def refused_reopen(exe, temp, port, *args):
    result=subprocess.run([exe,'--open','--port',str(port),*args],cwd=temp,
        capture_output=True,stdin=subprocess.DEVNULL,creationflags=subprocess.CREATE_NO_WINDOW,timeout=10)
    assert result.returncode==3 and b'No browser opened' in result.stderr,result


def preview_client(p,origin):
    # The GUI launcher rejoins its parent's console. Its service writes to
    # that screen instead of cmd's redirected stdout. Attach only our own
    # newly created hidden fixture console, never the caller's console.
    import re
    import msvcrt
    assert p.fixture_console and p.poll() is None
    kernel = ctypes.WinDLL("kernel32",use_last_error=True)
    fd = os.open("CONOUT$",os.O_RDWR | os.O_BINARY)
    try:
        handle = ctypes.c_void_p(msvcrt.get_osfhandle(fd))
        size = 2048
        chars = ctypes.create_unicode_buffer(size+1)
        count = ctypes.c_ulong()
        for _ in range(150):
            assert p.poll() is None, "Preview closed before approval"
            if not kernel.ReadConsoleOutputCharacterW(handle,chars,size,0,ctypes.byref(count)):
                raise ctypes.WinError(ctypes.get_last_error())
            text = chars[:count.value]
            match = re.search(r"Browser password: ([a-z2-9]{16})",text)
            if match and origin in text:
                return local_client(origin,credential(match[1].encode("ascii")))
            time.sleep(.06)
    finally:
        os.close(fd)
    raise RuntimeError("Disposable console did not display the test prompt")


@contextmanager
def preview_process(directory, script, temp):
    # cmd.exe waits for the launcher, which waits for the preview child.
    # Keep a failed fixture from leaving either process open on the test port.
    assert script in (PREVIEW, READER) and directory.is_relative_to(PROJECT/"local")
    kernel = ctypes.WinDLL("kernel32",use_last_error=True)
    kernel.CreateJobObjectW.restype = ctypes.c_void_p
    job = ctypes.c_void_p(kernel.CreateJobObjectW(None,None))
    if not job: raise ctypes.WinError(ctypes.get_last_error())
    try:
        ids=(ctypes.c_ulong*2)()
        assert kernel.GetConsoleProcessList(ids,2)==1 and ids[0]==os.getpid()
        with open("CONOUT$","wb",buffering=0) as console:
            p=run_script(directory,script,temp,console)
        p.fixture_console=True
        if not kernel.AssignProcessToJobObject(job,ctypes.c_void_p(int(p._handle))):
            error=ctypes.get_last_error()
            p.terminate()
            raise ctypes.WinError(error)
        try:
            yield p
        finally:
            if p.poll() is None:
                kernel.TerminateJobObject(job,1)
                p.wait(timeout=10)
    finally:
        kernel.CloseHandle(job)


def exercise(directory, script, temp, root):
    temporary = script==READER
    port = 8749 if temporary else 8748
    origin = f'http://127.0.0.1:{port}'
    def get(route):
        with client.open(origin+'/api/'+route,timeout=4) as reply:
            return json.load(reply)
    with preview_process(directory,script,temp) as p:
        client=preview_client(p,origin)
        for _ in range(150):
            if p.poll() is not None:
                raise AssertionError("Test browser exited early")
            try:
                status = get('status')
                break
            except OSError:
                time.sleep(.08)
        else:
            raise RuntimeError('Fixture did not listen')
        assert status['preview'] and Path(status['root']).samefile(root)
        catalog = get('catalog')
        db = Path(catalog['settingsFile']).resolve()
        assert db.is_relative_to(temp if temporary else directory/'App/PreviewState')
        try:
            assert status['temporary']==temporary and status['mode']=='offline'
            assert not status['job']['active'] and not get('jobs')
            assert catalog['version']==VERSION and not catalog['desktop']
            assert not catalog['ui'].get('saved')
            # A different requested profile and a second installation of the
            # same release must both be refused. Neither may create state.
            other = root/('App' if directory!=root else 'Project/App')/'OfflineVault.exe'
            refused_reopen(directory/'App/OfflineVault.exe',temp,port,'--state',temp/'other')
            refused_reopen(other,temp,port,'--preview','--state',directory/'App/PreviewState')
            assert not (temp/'other').exists()
            # A second writer cannot replace the checked service or libraries.
            for name in ['OfflineVault.exe',*DLLS]:
                try:
                    with (directory/'App'/name).open('r+b'):
                        raise AssertionError('Unlocked '+name)
                except PermissionError:
                    pass
        finally:
            request = urllib.request.Request(origin+'/api/action',data=b'{"action":"quit"}',
                headers={'Origin':origin,'X-Vault':catalog['key'],'Content-Type':'application/json'})
            with client.open(request, timeout=6) as reply:
                assert reply.status==200
        output = p.communicate(timeout=15)[0]
        assert p.returncode==0,p.returncode
        assert db.exists()!=temporary


def run_preview(directory, script, temp, root):
    info=subprocess.STARTUPINFO()
    info.dwFlags |= subprocess.STARTF_USESHOWWINDOW
    info.wShowWindow = subprocess.SW_HIDE
    result=subprocess.run([sys.executable,"-I","-B",Path(__file__).resolve(),"--fixture-console",
                        directory,script,temp,root], cwd=PROJECT, startupinfo=info,
                        creationflags=subprocess.CREATE_NEW_CONSOLE, capture_output=True,timeout=70)
    if result.returncode:
        raise RuntimeError(result.stderr.decode(errors="replace")[-1200:])


def check(root, project, kit, staged):
    root.mkdir()
    temp=root/'Scratch'
    temp.mkdir()
    directory=root/'Project' if project else root
    app=directory/'App'
    app.mkdir(parents=True)
    scripts = [OPEN,PREVIEW]
    src = KIT if kit else PROJECT/'desktop'
    launcher = root/'Offline Vault.exe'
    shutil.copyfile(KIT/launcher.name if kit else PROJECT/'desktop/target/release/vault-desktop.exe',launcher)
    binary = app/'OfflineVault.exe'
    shutil.copyfile(KIT/'App'/binary.name if kit else EXE,binary)
    for name in DLLS:
        shutil.copyfile((KIT/'App' if kit else EXE.parent)/name,app/name)
    if project:
        scripts.extend([READER,EXPORT])
        src=PROJECT/'local'/f'browser-{VERSION.replace(".","")}' if staged else PROJECT
    for name in scripts:
        data=(src/name).read_bytes()
        assert b'App\\OfflineVault.exe' not in data and b'%*' not in data
        assert b'Offline Vault.exe" --' in data
        (directory/name).write_bytes(data)
    # Plant a disposable catalog before any invocation, even the refusal cases.
    (root/'Kit').mkdir()
    shutil.copyfile(PROJECT/'assets/catalog.json',root/'Kit/catalog.json')
    # Test lookup isolation with a valid service in the other layout.
    other = root/('App' if project else 'Project/App')
    shutil.copytree(app,other)
    held = root/'held'
    binary.rename(held)
    for name in scripts:
        rejected(directory,name,temp,b'OfflineVault.exe')
    held.rename(binary)
    launcher.rename(held)
    rejected(directory,OPEN,temp,b'Offline Vault.exe is missing')
    held.rename(launcher)
    for name in [binary.name,*DLLS]:
        path=app/name
        data=path.read_bytes()
        path.write_bytes(data+b'changed fixture')
        # Even a locally rewritten manifest cannot authorize modified bytes.
        (app/'SHA256SUMS.txt').write_text(hashlib.sha256(path.read_bytes()).hexdigest()+' '+name)
        for script in ([OPEN,PREVIEW] if name==binary.name else [PREVIEW]):
            rejected(directory,script,temp,b'does not match')
        path.write_bytes(data)
    dll=app/DLLS[0]
    dll.rename(held)
    rejected(directory,OPEN,temp,b'reader file is missing')
    # Also check the specific message with a directly redirected launcher.
    result=subprocess.run([launcher,'--project-browser' if project else '--browser'],
                          cwd=temp,creationflags=subprocess.CREATE_NO_WINDOW,
                          stdin=subprocess.DEVNULL,capture_output=True,timeout=12)
    assert result.returncode==2 and dll.name.encode() in result.stderr,result
    held.rename(dll)
    app.rename(held)
    _winapi.CreateJunction(str(other),str(app))
    try:
        rejected(directory,PREVIEW,temp,b'does not match')
        assert app.is_junction()
    finally:
        app.rmdir()
        held.rename(app)
    assert not any((d/n).exists() for d in (app,other) for n in ('State','PreviewState'))
    for exclusive in (False,True):
        check_busy_port(directory,binary,temp,exclusive)
    with service(root,'--root',root,exe=binary,default=True) as (call,origin):
        refused_reopen(binary,temp,int(origin.rsplit(':',1)[1]),'--root',root)
        cat=call('catalog')
        call('action',dict(action='save',key='saved',value=['wiki']),cat['key'])
        # Stop the regular script at the profile lock, before browser opening.
        rejected(directory,OPEN,temp,b'Check whether Vault is already open')
    regular = app/'State/vault.sqlite'
    before = regular.read_bytes()
    run_preview(directory,PREVIEW,temp,root)
    if project:
        run_preview(directory,READER,temp,root)
    assert regular.read_bytes()==before
    print(directory.name, 'busy port, profile and installation mismatch, fixed modes, file checks, profile lock, preview and shutdown passed.',flush=True)


if __name__=='__main__':
    if len(sys.argv)==6 and sys.argv[1]=="--fixture-console":
        directory,script,temp,root=Path(sys.argv[2]),sys.argv[3],Path(sys.argv[4]),Path(sys.argv[5])
        assert __debug__ and root.resolve()==root and root.parent.parent==PROJECT/"local"
        assert root.parent.name.startswith("ov-browser-") and temp==root/"Scratch"
        assert directory in (root,root/"Project") and script in (PREVIEW,READER)
        exercise(directory,script,temp,root)
        sys.exit(0)
    parser=argparse.ArgumentParser()
    parser.add_argument('--kit',action='store_true')
    options=parser.parse_args()
    assert __debug__ and os.name=='nt'
    # cmd cannot find a script in the current folder while this is set.
    os.environ.pop('NoDefaultCurrentDirectoryInExePath',None)
    (PROJECT/'local').mkdir(exist_ok=True)
    for port in (8747,8748,8749):
        with socket.socket() as listener:
            listener.bind(('127.0.0.1',port))
    with tempfile.TemporaryDirectory(prefix='ov-browser-',dir=PROJECT/'local') as tmp:
        check(Path(tmp)/'Standalone & !',False,options.kit,False)
