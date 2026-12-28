"""Private test pipe for disposable desktop children. Older kits predate it."""
import re
import secrets
import urllib.request


def begin(proc, version=None):
    if version and tuple(map(int, version.split('+')[0].split('.'))) < (0, 46, 10):
        return {}
    key = secrets.token_hex(32)
    # Text-mode streams on Windows would expand LF to CRLF.
    pipe = proc.stdin.buffer
    pipe.write(f"WINDOW {key}\n".encode("ascii"))
    pipe.flush()
    return {"X-Vault-Window": key}


def local_client(origin, headers):
    if not re.fullmatch(r'http://127\.0\.0\.1:[0-9]+', origin):
        raise ValueError("Expected an isolated Vault service")

    class LocalOnly(urllib.request.BaseHandler):
        def http_request(self, request):
            if not request.full_url.startswith(origin + "/"):
                raise ValueError("Unexpected destination")
            for name, value in headers.items():
                request.add_unredirected_header(name, value)
            return request

        https_request = http_request

    class NoRedirect(urllib.request.HTTPRedirectHandler):
        def redirect_request(self, *args):
            raise RuntimeError("Unexpected redirect")

    return urllib.request.build_opener(urllib.request.ProxyHandler({}), LocalOnly(), NoRedirect())
