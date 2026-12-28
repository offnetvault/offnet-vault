"""Two fresh Windows Vaults under one app. Only disposable data and loopback."""
from pathlib import Path
import sys
import tempfile
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
from setup import choice, confirm, service


def configure(call, directory, operation):
    key = call("setup")["key"]
    review = call("setup", choice(directory, operation), key)
    call("setup", confirm(review["token"]), key)
    catalog = call("catalog")
    assert catalog["independent"] and catalog["desktop"]
    profile = Path(catalog["settingsFile"]).resolve()
    assert profile.is_relative_to(directory.parent / "profiles" / "Vaults")
    state = call("status")
    assert Path(state["root"]).resolve() == directory
    assert state["mode"] == "offline" and not state["job"]["active"]
    return catalog, profile


def check_blank(call, catalog):
    assert all(not catalog["ui"].get(k) for k in ("saved", "pick", "lastQueue"))
    assert not call("jobs") and not call("library")["rows"]
    report = call("audit")
    assert not report["checks"]["dates"] and not report["checks"]["recent"]
    assert all(v["state"] == "missing" and not v.get("previouslyVerified") for v in report["files"])
    assert not any(report["summary"]["library"].values())
    assert all(not report["summary"][k] for k in ("saved", "present", "verified", "partial", "conflict"))


def seed(call, directory, catalog, saved, damaged, partial, pick, prefix):
    # Both profiles have the same two complete, synthetic files. Mark a
    # different one as failed in each. No document is opened or executed.
    assets = {x["id"]: x["files"][0] for x in catalog["items"] if len(x["files"]) == 1}
    for item in (saved, damaged, partial):
        asset = assets[item]
        target = (directory / asset["path"]).resolve()
        assert target.is_relative_to(directory) and target.suffix == ".zim"
        assert 0 < asset["size"] < 10_000_000
        target.parent.mkdir(parents=True, exist_ok=True)
        if item == partial:
            target = target.with_name(target.name + "." + asset["digest"][:12] + ".part")
        with target.open("xb") as f:
            f.write(prefix if item == partial else bytes(asset["size"]))
    prefs = {"pick": [pick], "saved": [saved], "lastQueue": [partial]}
    for k, value in prefs.items():
        call("action", dict(action="save", key=k, value=value), catalog["key"])
    call("action", dict(action="verify", ids=[damaged]), catalog["key"])
    deadline = time.monotonic() + 15
    while call("status")["job"]["active"]:
        if time.monotonic() >= deadline:
            raise TimeoutError("Local verification did not finish")
        time.sleep(.05)
    return prefs, {
        saved: ("present", assets[saved]["size"]),
        damaged: ("conflict", 0),
        partial: ("partial", len(prefix)),
    }, damaged, assets[damaged]["path"]


def check_records(call, expected):
    prefs, files, failed_id, failed_path = expected
    ui = call("catalog")["ui"]
    assert {k: ui[k] for k in prefs} == prefs
    jobs = call("jobs")
    assert [(j["kind"], j["ids"], j["state"]) for j in jobs] == [("verify", [failed_id], "error")]
    report = call("audit")
    assert {r["id"]: (r["state"], r["saved"]) for r in report["files"]
            if r["state"] != "missing"} == files
    assert report["summary"]["saved"] == sum(n for _, n in files.values())
    personal = report["summary"]["library"]
    assert personal["verified"] == personal["missing"] == 0
    assert personal["unchecked"] == personal["conflicts"] == personal["partial"] == 1
    assert personal["bytes"] == sum(n for kind, n in files.values() if kind == "present")
    dates = report["checks"]["dates"]
    assert list(dates) == [failed_path] and dates[failed_path]["ok"] is False
    assert [(r["path"], r["ok"]) for r in report["checks"]["recent"]] == [(failed_path, False)]


def run(temp):
    profiles = {}
    for name, args in (
        ("Atlas", ("devdocs-3", "devdocs-5", "devdocs-2", "q8b", b"partial")),
        ("Birch", ("devdocs-5", "devdocs-3", "devdocs-0", "q4b", b"")),
    ):
        directory = temp / name
        with service(temp, "--setup") as (call, _):
            catalog, profile = configure(call, directory, "create")
            check_blank(call, catalog)
            expected = seed(call, directory, catalog, *args)
            check_records(call, expected)
            profiles[directory] = (profile, expected)
    assert len({profile for profile, _ in profiles.values()}) == 2
    for directory, (profile, expected) in profiles.items():
        with service(temp, "--setup") as (call, _):
            _, current = configure(call, directory, "open")
            assert current == profile
            check_records(call, expected)
    print("Two fresh Vaults kept separate favorites, draft queues, history, partials and failed checks after switching.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="vault-switch-") as work:
        run(Path(work).resolve())
