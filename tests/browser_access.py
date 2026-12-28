"""Use only the dedicated stdout pipe of a locally spawned browser fixture."""
import base64
import queue
import re
import threading

from desktop_session import local_client


def read_prompt(proc):
    result = queue.Queue(maxsize=1)

    def read():
        address = None
        notice = False
        for _ in range(16):
            line = proc.stdout.readline()
            if not line:
                break
            if line.startswith(b"Offline Vault - browser edition - "):
                address = line.split()[-1].decode("ascii")
            if line.startswith(b"Closing a browser tab leaves Vault running"):
                notice = True
            if line.startswith(b"Browser password: ") and address and notice:
                code = line.split()[-1]
                if re.fullmatch(b"[a-z2-9]{16}", code):
                    result.put((address, code))
                    return
        result.put(None)

    threading.Thread(target=read, daemon=True).start()
    found = result.get(timeout=18)
    if not found:
        raise RuntimeError("Missing browser prompt from disposable test process")
    return found


def credential(code):
    value = base64.b64encode(b"vault:" + code).decode("ascii")
    return {"Authorization": "Basic " + value}


def browser_client(proc, origin):
    address, code = read_prompt(proc)
    assert address == origin
    return local_client(origin, credential(code))
