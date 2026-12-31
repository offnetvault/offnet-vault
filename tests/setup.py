"""Exercise the real first-run service with local, disposable folders only."""
import json
import shutil
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from contextlib import contextmanager
from pathlib import Path

TESTS = str(Path(__file__).resolve().parent)
if TESTS not in sys.path:
    sys.path.insert(0, TESTS)
from desktop_session import begin, local_client
from program import EXE, KIT, PROJECT, QUIET, SERVICE, VERSION, WINDOWS


@contextmanager
def service(temp, *extra, exe=EXE, default=False, errors=None, expected=VERSION):
    state=[] if default else ["--state",temp/"profiles"]
    with subprocess.Popen([exe, "--desktop-host", *state, *extra],
            cwd=temp, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errors, text=True, **QUIET) as proc:
        try:
            access = begin(proc, expected)
            ready = proc.stdout.readline().strip().split()
            assert ready[:2] == ["VAULT_READY", expected], ready
            origin = ready[2]
            assert origin.startswith("http://127.0.0.1:")
            client = local_client(origin, access)
            def request(endpoint, data=None, token=None, status=200):
                req = urllib.request.Request(origin+"/api/"+endpoint)
                if data is not None:
                    req.data = json.dumps(data).encode()
                    req.add_header("Origin", origin)
                    req.add_header("Content-Type", "application/json")
                    if token:
                        req.add_header("X-Vault", token)
                try:
                    with client.open(req, timeout=15) as resp:
                        value = json.load(resp)
                        assert resp.status == status, (endpoint, resp.status)
                        return value
                except urllib.error.HTTPError as e:
                    note = e.read()
                    assert e.code == status, (endpoint, e.code, note[:300])
                    return note
            request.client = client
            yield request, origin
        finally:
            if proc.poll() is None:
                proc.stdin.write("CLOSE\n")
                proc.stdin.flush()
                assert proc.stdout.readline().strip() == "VAULT_CLOSING"
            assert proc.wait(timeout=15) == 0


def choice(path,op="create"):
    return dict(action="review",choice=dict(op=op,path=str(path)))


def confirm(token,auto=False):
    return dict(action="confirm",token=token,approved=True,automatic=auto)


def run(temp,exe=EXE):
    first = temp/"My library ☀"
    second = temp/"Restore here"
    other = temp/"Taken"
    other.mkdir()
    original = other/"keep.txt"
    original.write_bytes(b"Keep me")
    with service(temp,exe=exe) as (call,_):
        initial = call("setup")
        assert initial["desktop"]
        key = initial["key"]
        call("setup", {"action": "quit"}, key, 400)
        call("status",status=404)
        call("setup",choice(first),status=403)
        assert not first.exists()
        assert other.name in call("setup",dict(action="browse",path=str(temp)),key)["folders"]
        if WINDOWS:
            unusual=[temp.drive+"\\",r"\\invalid\share\bad",str(temp)+"\\bad.",temp/"nested:stream"]
        else:
            (temp/"elsewhere").symlink_to(temp/"Taken")
            unusual=["/","relative/folder","//"+str(temp)+"/bad",f"{temp}/./bad",f"{temp}/bad/",f"{temp}/bad\nname",
                     temp/"elsewhere"/"new","/proc/bad","/dev/shm/bad","/var/../bad"]
        for path in [other, temp/"profiles"/"new",temp/"OffNetVault-Backup",temp/"OfflineVault-Backup",
                     temp/".."/"unsafe",temp/"nonexistent"/"new",*unusual]:
            call("setup",choice(path),key,400)
        call("setup",choice(other,"open"),key,400)
        # Nobody should empty a folder because of this message.
        assert b"Keep them" in call("setup",choice(other),key,400)
        review=call("setup",choice(first),key)
        assert review["op"]=="create" and not review["existing"] and not review["known"]
        token=review["token"]
        assert not first.exists()
        first.mkdir()
        call("setup",confirm(token),key,400)
        call("setup",confirm(token),key,400)
        token=call("setup",choice(first),key)["token"]
        call("setup",dict(confirm(token),approved=False),key,400)
        assert not list(first.iterdir())
        token=call("setup",choice(first),key)["token"]
        assert not call("setup",confirm(token,True),key)["restore"]
        call("setup",status=404)
        call("action",dict(action="settings",mode="online"),key,403)
        cat=call("catalog")
        assert cat["independent"] and len(cat["items"])==91 and cat["desktop"]
        status=call("status")
        assert status["mode"]=="offline" and not status["job"]["active"] and status["summary"]["present"]==0
        assert not call("jobs") and not call("library")["rows"]
        assert (first/"Kit/catalog.json").read_bytes()==(PROJECT/"assets/catalog.json").read_bytes()
        assert [p.name for p in first.iterdir()]==["Kit"]
        assert not (temp/"profiles/vault.sqlite").exists()
        another=temp/"second app"
        another.mkdir()
        with service(another,exe=exe) as (second_call,_):
            other_key=second_call("setup")["key"]
            for op in ("open","create"):
                checked=second_call("setup",choice(first,op),other_key)
                assert checked["op"]=="open" and not checked["known"]
                second_call("setup",confirm(checked["token"]),other_key,400)
        first_profile=cat["settingsFile"]
        assert "firstTour" not in cat["ui"]
        call("action",dict(action="save",key="firstTour",value="skipped"),cat["key"])
        assert call("catalog")["ui"]["firstTour"]=="skipped"
        call("action",dict(action="save",key="firstTour",value=True),cat["key"],400)
        call("action",dict(action="save",key="firstTour",value="completed"),cat["key"])
        call("action",dict(action="save",key="startPage",value="store"),cat["key"])
        call("action",dict(action="save",key="startPage",value="wrong"),cat["key"],400)
        call("action",dict(action="save",key="saved",value=["wiki"]),cat["key"])
    with service(temp,exe=exe) as (call,_):
        assert call("catalog")["ui"]["saved"]==["wiki"]
        assert call("catalog")["ui"]["startPage"]=="store"
        assert call("catalog")["ui"]["firstTour"]=="completed"
    with service(temp,"--setup",exe=exe) as (call,_):
        key=call("setup")["key"]
        call("setup",choice(first/"inside"),key,400)
        assert b"Nothing has to be deleted" in call("setup",choice(first,"restore"),key,400)
        # Create on an existing Vault reviews the same thing as Open a Vault.
        offered,opened=(call("setup",choice(first,op),key) for op in ("create","open"))
        assert offered.pop("token")!=opened.pop("token") and offered.pop("free") and opened.pop("free")
        assert offered==opened and offered["op"]=="open" and offered["existing"] and offered["known"]
        review=call("setup",choice(second,"restore"),key)
        assert call("setup",confirm(review["token"]),key)["restore"]
        assert call("catalog")["settingsFile"]!=first_profile and not call("catalog")["ui"].get("saved")
        assert "startPage" not in call("catalog")["ui"]
        assert "firstTour" not in call("catalog")["ui"]
        assert not call("jobs")
        assert [p.name for p in second.iterdir()]==["Kit"]
    files=lambda folder:{p:(p.stat().st_size,p.stat().st_mtime_ns) for p in folder.rglob("*") if p.is_file()}
    before=files(first)
    with service(temp,exe=exe) as (call,_):
        config=call("setup")
        assert Path(config["last"])==second
        key=config["key"]
        # Choosing Create by mistake brings back the same library and settings.
        review=call("setup",choice(first),key)
        assert files(first)==before and not call("setup",confirm(review["token"],True),key)["restore"]
        assert call("catalog")["settingsFile"]==first_profile
        assert call("catalog")["ui"]["saved"]==["wiki"]
        assert call("catalog")["ui"]["startPage"]=="store"
        assert call("catalog")["ui"]["firstTour"]=="completed"
    assert files(first)==before
    another_app=temp/"third app"
    another_app.mkdir()
    with service(another_app,exe=exe) as (call,_):
        key=call("setup")["key"]
        token=call("setup",choice(first),key)["token"]
        first.rename(temp/"disconnected")
        call("setup",confirm(token),key,400)
        assert not first.exists()
        # Another folder that took its place is not the reviewed one.
        token=call("setup",choice(temp/"disconnected"),key)["token"]
        (temp/"disconnected").rename(first)
        shutil.copytree(first,temp/"disconnected")
        call("setup",confirm(token),key,400)
        call("status",status=404)
    shutil.rmtree(temp/"disconnected")
    first.rename(temp/"disconnected")
    first.mkdir()
    (first/"Kit").mkdir()
    (first/"Kit/catalog.json").write_bytes((PROJECT/"assets/catalog.json").read_bytes())
    with service(temp,exe=exe) as (call,_):
        assert call("setup")["unavailable"]
        call("status",status=404)
    (first/"Kit/catalog.json").write_bytes(b"invalid catalog")
    with service(temp,exe=exe) as (call,_):
        key=call("setup")["key"]
        call("setup",choice(first,"open"),key,400)
        for op in ("create","restore"):
            assert b"Keep them" in call("setup",choice(first,op),key,400)
    assert (first/"Kit/catalog.json").read_bytes()==b"invalid catalog"
    assert original.read_bytes()==b"Keep me" and len(list(other.iterdir()))==1
    print("Welcome, folder changes, an existing Vault, approval, isolated settings, reopen, restore handoff and drive replacement passed.")


if __name__=="__main__":
    with tempfile.TemporaryDirectory(prefix="vault-first-") as folder:
        temp=Path(folder).resolve()
        if "--kit" in sys.argv:
            shutil.copytree(KIT,temp/"App")
            exe=temp/"App"/SERVICE
            vault=temp/"OffNetVault"
            with service(temp,exe=exe,default=True) as (call,_):
                key=call("setup")["key"]
                review=call("setup",choice(vault),key)
                call("setup",confirm(review["token"],True),key)
                assert Path(call("status")["root"])==vault
                profile=call("catalog")["settingsFile"]
                app_key=call("catalog")["key"]
                call("action",dict(action="appSignatures",path="other.exe"),app_key,400)
                result=call("action",dict(action="appSignatures"),app_key)
                # Only Windows can say more about a publisher.
                assert result["service"]["status"]==("no-signature" if WINDOWS else "unsupported"),result
                assert result["launcher"]["status"]=="missing",result
            with service(temp,exe=exe,default=True) as (call,_):
                assert call("catalog")["settingsFile"]==profile
                assert call("status")["mode"]=="offline"
            with service(temp,"--preview",exe=exe,default=True) as (call,_):
                s=call("status")
                assert s["preview"] and s["mode"]=="offline" and Path(s["root"])==vault
                assert call("catalog")["settingsFile"]!=profile
            print("Packaged default startup, automatic reopen and isolated preview passed.")
            run(temp,exe)
        else:
            run(temp)
