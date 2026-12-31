"""A made-up book tries to contact a website. Nothing may get out.

The real service reads the book and prepares its pages. A hidden browser shows
them with the page rules of the service. The "website" is a listener on
127.0.0.2, so nothing leaves this PC. The desktop window has a second lock
against outside addresses. This test uses an ordinary browser without it.
On Linux the book opens in the real window. `tests/linux_windows.py` starts that.

usage: python tests/book_pages.py [--kit]
       python tests/book_pages.py --firefox PROGRAM  the same in Firefox, on Windows or Linux
       python tests/book_pages.py --window PROGRAM   the window tests on Linux
"""
from collections import defaultdict
import hashlib
import http.server
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
import zlib

sys.path.insert(0, str(Path(__file__).resolve().parent))
from browser_access import browser_client
from program import EXE, KIT, PROJECT, QUIET, SERVICE, WINDOWS

BOOK = 'Library/devdocs_en_git_2026-10.zim'
PROGRAM = KIT/SERVICE if '--kit' in sys.argv else EXE
FIREFOX = sys.argv[sys.argv.index('--firefox')+1] if '--firefox' in sys.argv else None
PICTURE = '<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/>{}</svg>'


def png():
    def part(kind, data):
        return struct.pack('>I', len(data))+kind+data+struct.pack('>I', zlib.crc32(kind+data))
    return (b'\x89PNG\r\n\x1a\n'+part(b'IHDR', struct.pack('>IIBBBBB', 3, 2, 8, 2, 0, 0, 0))
            + part(b'IDAT', zlib.compress((b'\0'+b'\xff\x80\0'*3)*2))+part(b'IEND', b''))


def tricks(site):
    """Every page has a website of its own, so a failure names the page.

    Most addresses have no quotes, because the service already removes the others.
    """
    def page(name, head='', body=''):
        web = site(name)
        return name, ('text/html', '<!doctype html><html><head><meta charset=utf-8>'+head.replace('WEB', web)
                      + '</head><body><p>Some text</p>'+body.replace('WEB', web)+'</body></html>')
    # What a browser takes for text at first can end early and turn into tags.
    hidden = '<link rel=stylesheet title="{0}<link rel=preconnect href=WEB><iframe src=WEB/frame></iframe>">{0}'
    links = ('<link xmlns="http://www.w3.org/1999/xhtml" rel="prerender" href="WEB/drawing"/>'
             '<link xmlns="http://www.w3.org/1999/xhtml" rel="preconnect" href="WEB"/>')
    return dict([
        page('prerender.html', """<link rel=prerender href=WEB/prerender><link/rel="prerender"/href="WEB/slash"><li<base>nk rel=prerender href=WEB/joined>
<link title="a>b" rel=prerender href=WEB/title><link rel="prerender stylesheet" href=WEB/both>"""),
        page('preconnect.html', """<LINK REL=PRECONNECT HREF=WEB><link rel=preconnect crossorigin href=WEB><link rel=dns-prefetch href=WEB>
<link rel="preconnect stylesheet" href=WEB/both><link rel=stylesheet rel=preconnect href=WEB/last><link rel=preconnect rel=stylesheet href=WEB/first>
<link rel=stylesheet title=">" rel=preconnect href=WEB/quote>"""),
        page('links.html', """<link rel=prefetch href=WEB/prefetch><link rel=preload as=image href=WEB/preload><link rel=modulepreload href=WEB/module>
<link rel=stylesheet href=WEB/css><link rel=icon href=WEB/icon><link rel=manifest href=WEB/manifest><link rel=next href=WEB/next>"""),
        page('style.html', """<style>@import url(WEB/import);@font-face{font-family:x;src:url(WEB/font)}
body{background:url(WEB/back);font-family:x}</style>""", '<table background=WEB/table><tr><td>x</table>'),
        page('media.html', body="""<img src=WEB/img><img srcset="WEB/srcset 1x"><picture><source srcset=WEB/source><img></picture><input type=image src=WEB/input>
<video autoplay muted src=WEB/video poster=WEB/poster><track default src=WEB/track></video><audio autoplay src=WEB/audio></audio>
<svg><image href=WEB/image /><use href=WEB/use#a /></svg>"""),
        page('playlist.html', body='<audio autoplay muted src=list.m3u8></audio><video autoplay muted src=list.m3u8></video>'),
        ('list.m3u8', ('audio/mpegurl', '#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\nWEB/part.ts\n#EXT-X-ENDLIST\n'
                       .replace('WEB', site('playlist.html')))),
        *(page(f'in {name}.html', start+hidden.format(end)) for name, start, end in (
            ('title', '<title>', '</title>'), ('comment', '<!--', '-->'), ('style', '<style>', '</style>'),
            ('script', '<script>', '</script>'), ('quotes', "<meta content='", "'>"))),
        page('in textarea.html', body='<textarea>'+hidden.format('</textarea>')),
        page('iframe.html', body='<iframe src=WEB/iframe></iframe><IFRAME/src=WEB/upper></IFRAME>'),
        page('inner.html', body='<iframe srcdoc="&lt;link rel=prerender href=WEB/srcdoc&gt;"></iframe>'),
        page('object.html', body='<object data=WEB/object></object>'),
        page('embed.html', body='<embed src=WEB/embed>'),
        page('script.html', body="""<script>fetch('WEB/script')</script><script src=WEB/script.js></script>
<script type=speculationrules>{"prerender":[{"urls":["WEB/rules"]}]}</script><img src=x onerror="fetch('WEB/error')">"""),
        page('refresh.html', '<meta http-equiv="&#114;efresh" content="1;url=WEB/refresh">'),
        ('frames.html', ('text/html', '<!doctype html><html><frameset cols="50%,50%"><frame src=WEB/left><FRAME SRC=WEB/right></frameset></html>'
                         .replace('WEB', site('frames.html')))),
        ('drawing & more.svg', ('image/svg+xml', PICTURE.format(links.replace('WEB', site('drawing & more.svg'))))),
    ])


NORMAL = {
    'pages/normal.html': ('text/html', '''<!doctype html><html><head><title>Normal</title>
<link href="../look/main.css" media=screen rel="stylesheet"><link rel=stylesheet href=../look/more.css>
<link rel="alternate stylesheet" title=Other href="../look/other.css"></head><body><h1>Normal</h1><p id=text>Some text</p>
<img src="../look/dot.png"><img src=../look/plain.svg><a href="media.html">Next</a></body></html>'''),
    'look/plain.svg': ('image/svg+xml', PICTURE.format('')),
    'look/dot.png': ('image/png', png()),
    'look/main.css': ('text/css', 'body{color:rgb(1,2,3)}'),
    'look/more.css': ('text/css', '#text{color:rgb(4,5,6)}'),
    'look/other.css': ('text/css', 'body{color:rgb(9,9,9)!important}'),
}


def write_book(target, size, entries):
    """A small ZIM file. Its last entry fills it up to the exact size that the app expects."""
    entries = {**entries, 'zz': ('application/octet-stream', b'')}
    kinds = sorted({kind for kind, _ in entries.values()})
    names = sorted(entries, key=str.encode)
    blobs = [entries[name][1] for name in names]
    blobs = [b.encode() if isinstance(b, str) else b for b in blobs]
    kinds_at = 80
    head = b''.join(kind.encode()+b'\0' for kind in kinds)+b'\0'
    records, places = b'', []
    for number, name in enumerate(names):
        places.append(kinds_at+len(head)+len(records))
        records += struct.pack('<HBcIII', kinds.index(entries[name][0]), 0, b'C', 0, 0, number)+name.encode()+b'\0\0'
    paths_at = kinds_at+len(head)+len(records)
    titles_at = paths_at+8*len(names)
    clusters_at = titles_at+4*len(names)
    cluster_at = clusters_at+8
    table = 4*(len(blobs)+1)
    blobs[-1] = bytes(size-16-(cluster_at+1+table+sum(map(len, blobs))))
    offsets, at = [], table
    for blob in blobs:
        offsets.append(at)
        at += len(blob)
    data = struct.pack('<IHH16sIIQQQQIIQ', 72173914, 6, 1, b'made-up test zim', len(names), 1, paths_at, titles_at,
                       clusters_at, kinds_at, 0xffffffff, 0xffffffff, size-16)
    data += head+records+struct.pack(f'<{len(names)}Q', *places)+struct.pack(f'<{len(names)}I', *range(len(names)))
    data += struct.pack('<Q', cluster_at)+b'\1'+struct.pack(f'<{len(blobs)+1}I', *offsets, at)+b''.join(blobs)
    data += hashlib.md5(data).digest()
    assert len(data) == size
    target.parent.mkdir(parents=True)
    target.write_bytes(data)


class Website:
    """Notes every connection, also one without a request."""
    def __init__(self):
        self.visits = []
        self.door = socket.create_server(('127.0.0.2', 0))
        self.address = 'http://127.0.0.2:'+str(self.door.getsockname()[1])

    def open(self):
        threading.Thread(target=self.wait, daemon=True).start()
        return self.address

    def wait(self):
        while True:
            try:
                visitor, _ = self.door.accept()
            except OSError:
                return
            threading.Thread(target=self.greet, args=(visitor,), daemon=True).start()

    def greet(self, visitor):
        with visitor:
            number = len(self.visits)
            self.visits.append('a connection')
            visitor.settimeout(3)
            try:
                line = visitor.recv(2000).split(b'\r\n')[0].decode('latin1')
                if line:
                    self.visits[number] = line
                visitor.sendall(b'HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n')
            except OSError:
                pass


LOOK = '''const names=%s,frames=names.map(name=>{const f=document.createElement('iframe');f.src='/book/%s/pages/'+encodeURIComponent(name);
return new Promise(done=>{f.onload=()=>done(f);document.body.append(f)})});
Promise.all(frames).then(async all=>{await new Promise(r=>setTimeout(r,2500));const seen={};
all.forEach((f,i)=>{const d=f.contentDocument,w=f.contentWindow;if(!d){seen[names[i]]=null;return}
const p=d.querySelector('#text');seen[names[i]]={kind:d.contentType,text:d.contentType==='image/svg+xml'||d.documentElement.textContent.includes('Some text'),
body:d.body&&w.getComputedStyle(d.body).color,paragraph:p&&w.getComputedStyle(p).color,pictures:[...d.images].map(i=>i.naturalWidth),
drawn:[...d.querySelectorAll('image')].map(i=>i.getAttribute('href'))}});
%s})'''


def browser():
    return next(p for p in (Path(folder)/name for folder in (r'C:\Program Files (x86)', r'C:\Program Files')
                            for name in (r'Microsoft\Edge\Application\msedge.exe', r'Google\Chrome\Application\chrome.exe'))
                if p.is_file())


def command(profile, address):
    if FIREFOX:
        return [FIREFOX, '--headless', '--no-remote', '--profile', profile, address]
    return (f'"{browser()}" --headless=new --mute-audio --no-first-run --disable-component-update --disable-sync --disable-default-apps '
            f'--disable-extensions "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1, EXCLUDE 127.0.0.2" "--user-data-dir={profile}" '
            +address)


def show(names, book, fetch):
    """Open the pages in a hidden browser and return what the outer page saw."""
    seen, ready, asked = {}, threading.Event(), []

    class Front(http.server.BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def reply(self, code, headers, body):
            self.send_response(code)
            for name, value in headers:
                self.send_header(name, value)
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_POST(self):
            seen.update(json.loads(self.rfile.read(int(self.headers['Content-Length']))))
            self.reply(200, [], b'')
            ready.set()

        def do_GET(self):
            origin = f'http://127.0.0.1:{self.server.server_address[1]}'
            if self.path == '/look.js':
                return self.reply(200, [('Content-Type', 'text/javascript')], (LOOK % (
                    json.dumps(names), book, "await fetch('/seen',{method:'POST',body:JSON.stringify(seen)})")).encode())
            asked.append((self.headers['Sec-Fetch-Dest'], self.path))
            code, headers, body = fetch(self.path, self.headers['Sec-Fetch-Dest'], origin)
            if self.path == '/':
                body = b'<!doctype html><title>Test</title><body><script src=/look.js></script>'
            self.reply(code, headers, body)

    server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Front)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(prefix='offnet-vault-browser-', ignore_cleanup_errors=True) as profile:
        child = subprocess.Popen(command(profile, f'http://127.0.0.1:{server.server_address[1]}/'),
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                 **(dict(creationflags=subprocess.BELOW_NORMAL_PRIORITY_CLASS) if WINDOWS else {}))
        try:
            assert ready.wait(45), ('The browser did not show the pages', asked)
            time.sleep(1)
        finally:
            if WINDOWS:
                subprocess.run(['taskkill', '/PID', str(child.pid), '/T', '/F'], capture_output=True)
            else:
                child.terminate()
            child.wait(20)
    server.shutdown()
    return seen, asked


def library(root, hostile):
    (root/'Kit').mkdir(parents=True)
    shutil.copyfile(PROJECT/'assets/catalog.json', root/'Kit/catalog.json')
    size = next(f['size'] for item in json.loads((root/'Kit/catalog.json').read_text(encoding='utf8'))['items']
                for f in item['files'] if f['path'] == BOOK)
    write_book(root/BOOK, size, {**NORMAL, **{'pages/'+name: page for name, page in hostile.items()}})


def window(program):
    websites = defaultdict(Website)
    hostile = tricks(lambda name: websites[name].open())
    names = ['normal.html', *(name for name in hostile if name != 'list.m3u8')]
    with tempfile.TemporaryDirectory(prefix='offnet-vault-book-') as folder:
        library(Path(folder), hostile)
        steps = [
            "(()=>{const book=catalog.items.find(i=>i.files[0].path===%s).id;%s;return true})()" % (
                json.dumps(BOOK), LOOK.replace("'/book/%s/", "'/book/'+book+'/") % (json.dumps(names), 'window.seen=seen')),
            '''(()=>{if(!window.seen)return false;const n=seen['normal.html'],d=seen['drawing & more.svg'];
if(n.body!=='rgb(1, 2, 3)'||n.paragraph!=='rgb(4, 5, 6)'||n.pictures.join()!=='3,40')return 'The normal page '+JSON.stringify(n);
const empty=Object.keys(seen).filter(name=>name!=='frames.html'&&!seen[name]?.text);
return empty.length?'No text in '+empty:d.kind==='image/svg+xml'&&d.drawn.length===1||'The drawing '+JSON.stringify(d)})()''',
        ]
        (Path(folder)/'steps.json').write_text(json.dumps(steps))
        subprocess.run([program, '--ignored', '--exact', 'linux::tests::follow_prepared_steps'], check=True, timeout=90,
                       env={**os.environ, 'OFFNET_VAULT_STEPS': folder})
    found = {name: sorted(set(website.visits)) for name, website in websites.items() if website.visits}
    assert not found, ('Book pages contacted a website', found)
    print(len(names), 'book pages opened in the window. Nothing contacted the website')


def main():
    websites, control = defaultdict(Website), Website()
    hostile = tricks(lambda name: websites[name].open())
    with tempfile.TemporaryDirectory(prefix='offnet-vault-book-', ignore_cleanup_errors=True) as folder:
        temp = Path(folder)
        root = temp/'library'
        library(root, hostile)
        with socket.socket() as free:
            free.bind(('127.0.0.1', 0))
            port = free.getsockname()[1]
        origin = f'http://127.0.0.1:{port}'
        service = subprocess.Popen([PROGRAM, '--state', temp/'state', '--root', root, '--port', str(port)],
                                   stdout=subprocess.PIPE, **QUIET)
        try:
            client = browser_client(service, origin)
            with client.open(origin+'/api/catalog', timeout=20) as answer:
                book, = (item['id'] for item in json.load(answer)['items'] if item['files'][0]['path'] == BOOK)

            def real(path, kind, front):
                request = urllib.request.Request(origin+path, headers={'Sec-Fetch-Dest': kind or 'empty', 'Sec-Fetch-Site': 'same-origin'})
                try:
                    answer = client.open(request, timeout=20)
                except urllib.error.HTTPError as error:
                    answer = error
                with answer:
                    keep = [(name, value.replace(origin, front)) for name, value in answer.headers.items()
                            if name.lower() not in ('content-length', 'connection', 'date', 'transfer-encoding')]
                    # The drawing names its own full address, so that needs the same swap.
                    return answer.status, keep, answer.read().replace(origin.encode(), front.encode())

            address = control.open()
            raw = {'pages/'+name: page for name, page in tricks(lambda _: address).items()}

            def plain(path, *_):
                kind, data = raw.get(urllib.request.unquote(path).removeprefix(f'/book/{book}/'), ('text/html', ''))
                return 200, [('Content-Type', kind)], data.encode() if isinstance(data, str) else data

            names = ['normal.html', *(name for name in hostile if name != 'list.m3u8')]
            result = {}
            workers = [threading.Thread(target=lambda: result.update(real=show(names, book, real))),
                       threading.Thread(target=lambda: result.update(control=show(['media.html'], book, plain)))]
            for worker in workers:
                worker.start()
            for worker in workers:
                worker.join()
            assert len(result) == 2, 'A browser did not finish'
        finally:
            service.kill()
            service.wait(20)
    assert any('/img' in visit for visit in control.visits), 'This test cannot see connections'
    print(f'Without the service, the same page contacted the website {len(control.visits)} times')
    found = {name: sorted(set(website.visits)) for name, website in websites.items() if website.visits}
    assert not found, ('Book pages contacted a website', found)
    seen, asked = result['real']
    normal = seen['normal.html']
    assert (normal['body'], normal['paragraph']) == ('rgb(1, 2, 3)', 'rgb(4, 5, 6)'), ('Style sheets', normal)
    assert normal['pictures'] == [3, 40], ('Pictures', normal)
    assert all(seen[name]['text'] for name in names if name != 'frames.html'), seen
    drawing = '/book/'+book+'/pages/drawing%20&%20more.svg'
    assert seen['drawing & more.svg']['kind'] == 'image/svg+xml', seen
    assert [d.removeprefix('http://127.0.0.1:').split('/', 1)[1] for d in seen['drawing & more.svg']['drawn']] == [drawing[1:]], seen
    assert ('image', drawing) in asked, ('The drawing was not loaded as a picture', asked)
    print('Pages, style sheets, pictures and a drawing work. Nothing contacted the website')


if __name__ == '__main__':
    if sys.argv[1:2] == ['--window']:
        window(sys.argv[2])
    else:
        main()
