"""Which program to test on this system, and how to start it without a console window."""
import os
from pathlib import Path
import re
import subprocess

PROJECT = Path(__file__).resolve().parents[1]
WINDOWS = os.name == "nt"
VERSION = re.search(r'^version = "(.+)"$', (PROJECT/"Cargo.toml").read_text(encoding="utf8"), re.M)[1]
EXE = PROJECT/"target/release"/("offnet-vault.exe" if WINDOWS else "offnet-vault")
# The same service in a finished package
KIT = PROJECT/"dist"/f"OffNet-Vault-{VERSION}-{'Windows' if WINDOWS else 'Linux'}-x64"/"App"
SERVICE = "OffNetVault.exe" if WINDOWS else "OffNetVault"
QUIET = {"creationflags": subprocess.CREATE_NO_WINDOW} if WINDOWS else {}


def drive(path):
    """The name of the drive that holds this path: a letter on Windows, a folder on Linux."""
    if WINDOWS:
        return path.drive[0].upper()
    return str(next(p for p in (path.resolve(), *path.resolve().parents) if p.is_mount()))
