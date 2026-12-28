"""Exercise only browser services started here, with generated setup folders."""
from contextlib import contextmanager
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request

sys.path.insert(0, str(Path(__file__).resolve().parent))
from desktop_session import local_client
from browser_access import read_prompt, credential
from setup import EXE, PROJECT, choice, confirm

HEADER = "X-Vault-Session"
PROGRAM = PROJECT/"dist/Offline-Vault-0.46.22-Windows-x64/App/OfflineVault.exe" if "--kit" in sys.argv else EXE


def reader_boundaries(client, origin):
    with client.open(origin+"/", timeout=8) as response:
        assert f"frame-src {origin}/book/;" in response.headers["Content-Security-Policy"]
    for dest in ("frame", "iframe"):
        req = urllib.request.Request(origin+"/api/status", headers={"Sec-Fetch-Dest": dest})
        try:
            client.open(req, timeout=8)
            raise AssertionError("Private data returned to reader frame")
        except urllib.error.HTTPError as error:
            assert error.code == 403 and not error.read()
    # The empty sample library has no archive. The real response must still
    # restrict the frame and use only the requested book for media and CSS.
    req = urllib.request.Request(origin+"/book/books/A/sample", headers={"Sec-Fetch-Dest":"iframe"})
    try:
        client.open(req, timeout=8)
        raise AssertionError("Unexpected sample archive")
    except urllib.error.HTTPError as error:
        assert error.code == 404 and error.headers["X-DNS-Prefetch-Control"] == "off"
        policy = error.headers["Content-Security-Policy"]
        assert policy.count(origin+"/book/books/") == 4
        assert "sandbox allow-same-origin;" in policy and "frame-src 'none';" in policy


@contextmanager
def browser(temp, *args, port=0):
    with subprocess.Popen([PROGRAM, "--state", temp/"state", "--port", str(port), *args],
                          cwd=temp, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          creationflags=subprocess.CREATE_NO_WINDOW) as child:
        try:
            origin, password = read_prompt(child)
            assert re.fullmatch(r"http://127\.0\.0\.1:[0-9]+",origin)
            client = local_client(origin, credential(password))
            public = local_client(origin, {})
            # The approval page carries no profile or setup data.
            try:
                public.open(origin+"/",timeout=8)
                raise AssertionError("Unexpected public page")
            except urllib.error.HTTPError as error:
                assert error.code == 401 and error.headers.get("WWW-Authenticate","").startswith("Basic ")
                assert "no-store" in error.headers["Cache-Control"]
                assert password not in error.read() and password not in bytes(error.headers)
            if "--setup" not in args:
                reader_boundaries(client, origin)
                with public.open(origin+"/guide", timeout=8) as response:
                    assert response.read() == (PROJECT/"assets/guide.txt").read_bytes()
            for route in ("/api/setup","/api/catalog","/api/status","/api/covers/sample","/session.js","/guide?extra"):
                try:
                    public.open(origin+route, timeout=8)
                    raise AssertionError("Private content without browser approval")
                except urllib.error.HTTPError as error:
                    assert error.code == 403 and not error.read() and not error.headers.get(HEADER)
            if port:
                assert origin.endswith(":"+str(port))

            def send(route, payload=None, *, key=None, session=None, site="same-origin", code=200):
                headers = {"Sec-Fetch-Site": site}
                if session:
                    headers[HEADER] = session
                if key:
                    headers["X-Vault"] = key
                data = None
                if payload is not None:
                    headers.update({"Origin": origin, "Content-Type":"application/json"})
                    data = json.dumps(payload).encode()
                req = urllib.request.Request(origin+route, data=data, headers=headers)
                try:
                    with client.open(req, timeout=10) as resp:
                        assert resp.status == code, route
                        value = json.load(resp) if route.startswith("/api/") else resp.read()
                        return value, resp.headers.get(HEADER)
                except urllib.error.HTTPError as error:
                    assert error.code == code, (route,error.code)
                    if code in (403,409):
                        assert not error.read()
                    if code == 409:
                        assert not error.headers.get(HEADER)
            yield send, int(origin.rsplit(":",1)[1]), password
            assert child.wait(timeout=12) == 0
        finally:
            # Only this test's own disposable child can be left after failure.
            if child.poll() is None:
                child.terminate()
                child.wait(timeout=12)


def exercise(temp):
    setup, action, quit = "/api/setup", "/api/action", {"action":"quit"}
    vault = temp/"sample"

    def stop(send, route, key, marker):
        # The tab accepts a stop acknowledgement only from its own session.
        # The browser() context separately waits for actual process exit.
        result, reply_marker = send(route, quit, key=key, session=marker)
        assert result["ok"] and reply_marker == marker

    # Windows must refuse file output before creating a profile or printing a password.
    redirected = temp/"output.txt"
    state = temp/"redirected-state"
    with redirected.open("xb") as out:
        failed = subprocess.run([PROGRAM, "--setup", "--port", "0", "--state", state],
                                cwd=temp, stdin=subprocess.DEVNULL, stdout=out,
                                stderr=subprocess.PIPE, timeout=12,
                                creationflags=subprocess.CREATE_NO_WINDOW)
    assert failed.returncode and b"without redirecting output" in failed.stderr
    assert not redirected.stat().st_size and not state.exists()
    with browser(temp, "--setup") as (send, port, first):
        config, old = send(setup)
        assert not config["desktop"] and re.fullmatch(r"[0-9a-f]{32}", old)
        assert config["key"] != old
        for name in ("session.css","session.js"):
            assert send("/"+name)[0] == (PROJECT/"frontend"/name).read_bytes()
        send(setup, quit, session=old, code=403)
        send(setup, dict(quit, approved=True), session=old, key=config["key"], code=400)
        send(setup, choice(vault), session=old, key=config["key"])
        stop(send, setup, config["key"], old)
    assert not vault.exists()
    with browser(temp, "--setup", port=port) as (send, _, fresh):
        assert fresh != first
        addr=f"http://127.0.0.1:{port}"
        with_old = local_client(addr, credential(first))
        try:
            with_old.open(addr+setup,timeout=8)
            raise AssertionError("Previous session still authorized")
        except urllib.error.HTTPError as err:
            assert err.code == 403 and not err.read()
        send(setup, session=old, code=409)
        config, marker = send(setup)
        assert marker != old
        for site in ("same-site", "cross-site"):
            send(setup, site=site, code=403)
        key = config["key"]
        plan, _ = send(setup, choice(vault), session=marker, key=key)
        send(setup, confirm(plan["token"],True), session=marker, key=key)
        catalog, active = send("/api/catalog", session=marker)
        assert active == marker and not catalog["desktop"]
        assert send("/api/status",session=marker)[0]["mode"] == "offline"
        assert send("/guide")[0] == (PROJECT/"assets/guide.txt").read_bytes()
        send(action, quit, key=key, session=marker, code=403)
        send(action, quit, key=catalog["key"], session=old, code=409)
        send(action, {"action":"save","key":"saved","value":["wiki"]}, key=catalog["key"], session=marker)
        stop(send, action, catalog["key"], marker)
    with browser(temp, port=port) as (send, _, reopened):
        assert reopened not in (first, fresh)
        send("/api/progress", session=marker, code=409)
        catalog, active = send("/api/catalog")
        assert re.fullmatch(r"[0-9a-f]{32}", active) and active not in (old, marker)
        assert catalog["ui"]["saved"] == ["wiki"]
        assert send("/api/status", session=active)[0]["mode"] == "offline"
        send("/api/status", site="cross-site",code=403)
        stop(send, action, catalog["key"], active)
    print("Public guide, reader boundaries, protected APIs and expired previous browser access passed.")
    print("Browser setup stop, no creation from review, session changes on the same port, activation, favorites and shutdown passed.")


if __name__ == "__main__":
    assert __debug__
    with tempfile.TemporaryDirectory(prefix="ov-tab-") as d:
        exercise(Path(d).resolve())
