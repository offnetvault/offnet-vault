"""Check desktop request boundaries with only locally spawned test profiles."""
from pathlib import Path
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
from desktop_session import begin, local_client
from setup import EXE, PROJECT, choice, confirm, service


def refused(client, url, **kwargs):
    request = urllib.request.Request(url, **kwargs)
    try:
        with client.open(request, timeout=8):
            raise AssertionError("Private response accepted without both checks")
    except urllib.error.HTTPError as error:
        assert error.code == 403 and not error.read()


def check_open(call, origin, access):
    catalog = call("catalog")
    assert catalog["desktop"] and call("status")["mode"] == "offline"
    for headers in ({}, access, {"X-Vault-Window": catalog["key"]}):
        other = local_client(origin, headers)
        for path in ("/", "/api/catalog", "/api/status", "/api/library", "/api/jobs",
                     "/api/setup", "/book/wiki/A/sample", "/library.js", "/guide?x"):
            refused(other, origin + path)
        refused(other, origin + "/api/action", data=b'{"action":"storeInfo"}',
                headers={"X-Vault": catalog["key"], "Origin": origin, "Content-Type": "application/json"})
    with local_client(origin, {}).open(origin + "/guide", timeout=8) as guide:
        assert guide.headers.get_content_type() == "text/plain"
        assert guide.read() == (PROJECT / "assets/guide.txt").read_bytes()
    call("action", {"action": "storeInfo"}, status=403)
    assert "reserve" in call("action", {"action": "storeInfo"}, catalog["key"])


def exercise(temp, exe):
    previous = temp / "other"
    previous.mkdir()
    with subprocess.Popen([exe, "--desktop-host", "--state", previous],
            cwd=temp, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
            creationflags=subprocess.CREATE_NO_WINDOW) as proc:
        try:
            access = begin(proc)
            line = proc.stdout.readline()
            assert access["X-Vault-Window"] not in line
            tag, version, origin = line.split()
            assert tag == "VAULT_READY" and version == "0.46.23"
            with local_client(origin, access).open(origin + "/api/setup", timeout=8) as reply:
                assert access["X-Vault-Window"] not in str(reply.headers)
                assert access["X-Vault-Window"] not in reply.read().decode()
            refused(local_client(origin, {}), origin + "/api/setup")
            library = temp / "library"
            with service(temp, exe=exe) as (call, url):
                refused(local_client(url, access), url + "/api/setup")
                token = call("setup")["key"]
                review = call("setup", choice(library), token)
                call("setup", confirm(review["token"], True), token)
                check_open(call, url, access)
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=12) == 0
    with service(temp, exe=exe) as (call, url):
        check_open(call, url, access)
    with service(temp, "--root", library, "--preview", exe=exe) as (call, url):
        assert call("status")["preview"]
        check_open(call, url, access)
    assert all(access["X-Vault-Window"].encode() not in f.read_bytes()
               for f in temp.rglob("*") if f.is_file())
    print("Setup, activation, restart and preview passed. Unrelated and missing window keys denied.")
    print("Separate POST checks, static guide and disposable profile contents passed.")


if __name__ == "__main__":
    assert __debug__
    exe = PROJECT / "dist/Offline-Vault-0.46.23-Windows-x64/App/OfflineVault.exe" if "--kit" in sys.argv else EXE
    with tempfile.TemporaryDirectory(prefix="vault-access-") as tmp:
        exercise(Path(tmp).resolve(), exe)
