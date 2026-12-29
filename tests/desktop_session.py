"""Private test pipe for disposable desktop children. Older kits predate it."""
import http.client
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


class OnePiece(http.client.HTTPConnection):
    """Send the header and body of a request together.

    The service refuses some requests before it reads the body. If the body
    came a moment later, Windows could drop the connection before the test
    had read the refusal.
    """
    def send(self, data):
        if self.sock is None:
            self.connect()
        self.unsent = getattr(self, "unsent", b"") + data

    def getresponse(self):
        data, self.unsent = self.unsent, b""
        self.sock.sendall(data)
        return super().getresponse()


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

    class Together(urllib.request.HTTPHandler):
        def http_open(self, request):
            return self.do_open(OnePiece, request)

    return urllib.request.build_opener(urllib.request.ProxyHandler({}), LocalOnly(), NoRedirect(), Together())
