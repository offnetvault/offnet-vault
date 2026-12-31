"""Linux only: Vault must refuse a website with a wrong certificate. No internet.

On Linux Vault brings its own code for secure connections and uses the
certificate list of the system. This makes a few certificates with the openssl
command, serves them on 127.0.0.1 and lets the real client ask each server.
The list of the system stays as it is.
"""
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import json
import os
import ssl
import subprocess
import tempfile
import threading

ROOT = Path(__file__).resolve().parents[1]
NAMES = 'subjectAltName=DNS:huggingface.co\n'
TEST = 'net::tests::secure_link'


def openssl(folder, *arguments):
    done = subprocess.run(['openssl', *arguments], cwd=folder, capture_output=True, text=True)
    assert done.returncode == 0, done.stderr


def certificates(folder):
    """Two authorities, and four certificates for the servers."""
    for name in ('trusted', 'stranger'):
        openssl(folder, 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '30', '-subj', f'/CN=Test {name}',
                '-keyout', name+'.key', '-out', name+'.crt')
    # The end date of a finished one needs the "ca" command and its small register.
    (folder/'index').touch()
    (folder/'ca.cnf').write_text('[ca]\ndefault_ca=own\n[own]\ndatabase=index\nrand_serial=yes\nnew_certs_dir=.\n'
                                 'default_md=sha256\npolicy=any\nunique_subject=no\n[any]\ncommonName=supplied\n')
    for name, authority, names, dates in [
            ('good', 'trusted', NAMES, ['-days', '20']),
            ('other website', 'trusted', NAMES.replace('huggingface.co', 'example.com'), ['-days', '20']),
            ('expired', 'trusted', NAMES, ['-startdate', '20200101000000Z', '-enddate', '20200201000000Z']),
            ('unknown authority', 'stranger', NAMES, ['-days', '20'])]:
        (folder/'names').write_text(names+'basicConstraints=CA:FALSE\nextendedKeyUsage=serverAuth\n')
        openssl(folder, 'req', '-newkey', 'rsa:2048', '-nodes', '-subj', '/CN='+name, '-keyout', name+'.key',
                '-out', name+'.csr')
        openssl(folder, 'ca', '-batch', '-notext', '-config', 'ca.cnf', '-cert', authority+'.crt', '-keyfile',
                authority+'.key', '-extfile', 'names', '-in', name+'.csr', '-out', name+'.crt', *dates)
        yield name


class Site(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        self.server.asked.append(self.headers['Host'])
        body = b'hello over '+self.connection.version().encode()
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def serve(folder, name):
    server = ThreadingHTTPServer(('127.0.0.1', 0), Site)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(folder/(name+'.crt'), folder/(name+'.key'))
    # A refused connection is what this test wants, not an error to print.
    server.handle_error = lambda *_: None
    server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    server.asked = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def program():
    built = subprocess.run(['cargo', 'test', '--offline', '--locked', '--no-run', '--message-format', 'json'], cwd=ROOT,
                           stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True, text=True).stdout
    rows = [json.loads(line) for line in built.splitlines() if line.startswith('{')]
    return next(r['executable'] for r in rows if r.get('executable') and r['profile']['test'])


def main():
    with tempfile.TemporaryDirectory(prefix='vault-links-') as temporary:
        folder = Path(temporary)
        servers = {name: serve(folder, name) for name in certificates(folder)}
        (folder/'empty.crt').touch()
        tester = program()

        def ask(case):
            name, known = case
            system = {k: v for k, v in os.environ.items() if k not in ('SSL_CERT_FILE', 'SSL_CERT_DIR')}
            if known:
                system['SSL_CERT_FILE'] = str(folder/known)
            done = subprocess.run([tester, '--exact', TEST, '--ignored', '--nocapture'], capture_output=True, text=True,
                                  timeout=60, env=system | {'OFFNET_VAULT_TEST_PORT': str(servers[name].server_port)})
            assert done.returncode == 0, done.stdout+done.stderr
            return next(line for line in done.stdout.splitlines() if line.startswith(('ANSWER ', 'REFUSED ')))

        # Only the first pair is a normal website. The last two do not know the test authority.
        cases = [(name, 'trusted.crt') for name in servers] + [('good', None), ('good', 'empty.crt')]
        with ThreadPoolExecutor(3) as pool:
            for case, answer in zip(cases, pool.map(ask, cases)):
                print(f"{case[0]}, {case[1] or 'list of the system'}: {answer}")
                assert answer.startswith('ANSWER hello over TLSv1.3' if case == cases[0] else 'REFUSED '), case
                assert case == cases[0] or 'certificate' in answer, answer
        # Nothing was sent to a server that could not prove who it is.
        assert {name: server.asked for name, server in servers.items()} == {
            name: ['huggingface.co'] if name == 'good' else [] for name in servers}
        for server in servers.values():
            server.shutdown()
    print('Vault only talked to the server with a valid certificate from a known authority.')


if __name__ == '__main__':
    main()
