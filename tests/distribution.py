"""Exercise packaging checks on a disposable kit with synthetic bytes only."""
from pathlib import Path
import sys
import tempfile
import unittest
import warnings
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]/'maintenance'))
import distribution as audit
import runtime_imports


class KitTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix='vault-review-')
        self.addCleanup(tmp.cleanup)
        self.dist = Path(tmp.name).resolve()
        self.prefix = 'Sample'
        self.folder = self.dist/self.prefix
        (self.folder/'App').mkdir(parents=True)
        self.files = {n: ('Sample '+n).encode() for n in audit.INPUTS}
        self.hashes = {n: audit.digest(data) for n, data in self.files.items()}
        self.files[audit.MANIFEST] = ''.join(h+' '+n[4:]+'\r\n' for n, h in self.hashes.items()
                                              if n == audit.SERVICE or n.endswith('.dll')).encode()
        for n, data in self.files.items():
            (self.folder/n).write_bytes(data)

    def check(self, extra=None, comment=b''):
        package = self.dist/(self.prefix+'.zip')
        with zipfile.ZipFile(package, 'w') as z:
            for n, data in self.files.items():
                z.writestr(self.prefix+'/'+n, data)
            if extra:
                with warnings.catch_warnings():
                    warnings.simplefilter('ignore', UserWarning)
                    z.writestr(self.prefix+'/'+extra, b'example')
            z.comment = comment
        (self.dist/(package.name+'.sha256')).write_text(
            audit.digest(package.read_bytes()).upper()+'  '+package.name+'\n', encoding='ascii')
        audit.check_kit(self.dist, self.prefix, self.hashes)

    def test_expected(self):
        self.check()

    def test_unexpected_entries_and_metadata(self):
        for name in ('App/State/vault.sqlite', 'App/PreviewState/vault.sqlite', 'settings.json',
                     'run.log', 'manual.part', 'test.pdb', 'App/OfflineVault.exe', 'README'):
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.check(extra=name)
        with self.assertRaises(ValueError):
            self.check(comment=b'sample')

    def test_changed_or_hidden_data(self):
        self.files[audit.LAUNCHER] = b'other'
        with self.assertRaises(ValueError):
            self.check()
        (self.folder/audit.LAUNCHER).write_bytes(b'other')
        with self.assertRaises(ValueError):
            self.check()
        (self.folder/'App'/'State').mkdir()
        with self.assertRaisesRegex(ValueError, 'Unexpected staged files'):
            self.check()

    def test_manifest(self):
        rows = self.files[audit.MANIFEST].splitlines()
        with self.assertRaises(ValueError):
            audit.check_manifest(b'\n'.join(rows[:-1]+rows[:1]), self.hashes)

    def test_windows_imports(self):
        core = b'    KERNEL32.dll\r\n'
        full = core+b'    MSVCP140.dll\r\n    vcruntime140.DLL\r\n    VCRUNTIME140_1.dll\r\n'
        self.assertEqual(runtime_imports.check_names('Setup', core), [])
        self.assertEqual(runtime_imports.check_names(audit.SERVICE, full), sorted(runtime_imports.CRT))
        for name, data in [('Setup', full), (audit.LAUNCHER, full), ('Setup', b''),
                           (audit.LAUNCHER, core+b'    WebView2Loader.dll\n'),
                           (audit.SERVICE, core), ('App/zim-9.dll', full+b'    VCRUNTIME140D.dll\n')]:
            with self.subTest(name=name), self.assertRaises(ValueError):
                runtime_imports.check_names(name, data)

    def test_markers(self):
        for encoding in ('utf8', 'utf-16le'):
            for text in [r'C:\Users\Sample\src', 'C:/USERS/Sample/test', 'SQLite format 3\x00',
                         '-----BEGIN PRIVATE KEY-----', str(audit.PROJECT)]:
                self.assertTrue(audit.markers(text.encode(encoding)))
        self.assertFalse(audit.markers(b'Offline Vault - choose a folder'))


if __name__ == '__main__':
    unittest.main()
