"""Rules that were approved on another machine."""

import json
import pathlib
import tempfile
import unittest

from rox import approvals, crate
from rox.check import _Check

CODE = '//@ panics only when a == 0\nfn f(a: u8) -> u8 { a - 1 }\n'


class Approved(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = pathlib.Path(folder.name).resolve()
        (self.folder / 'src').mkdir()
        (self.folder / 'other.rs').write_text('')
        self.digest = self.promise(CODE)['digest']

    def crate(self, code):
        (self.folder / 'src/lib.rs').write_bytes(code.encode())
        found = crate.find(self.folder)
        return found, _Check(found, None).report.functions

    def promise(self, code):
        return self.crate(code)[1][0].promise

    def stand(self, code, **change):
        rule = {'file': 'src/lib.rs', 'function': 'f', 'digest': self.digest} | change
        path = self.folder / 'rox-approvals.json'
        path.write_text(json.dumps({'format': 'approved-rules-1', 'tool': 'rox', 'rules': [rule]}))
        return approvals.compare(path, *self.crate(code))[0]['standing']

    def test_standing(self):
        self.assertEqual(self.stand(CODE), 'approved')
        self.assertEqual(self.stand(CODE.replace('a - 1', 'a.wrapping_sub(1)')), 'approved')
        self.assertEqual(self.stand(CODE.replace('a == 0', 'a <= 9')), 'changed')
        self.assertEqual(self.stand(CODE.split('\n', 1)[1]), 'gone')
        self.assertEqual(self.stand(CODE, function='g'), 'gone')
        self.assertEqual(self.stand(CODE, file='lost.rs'), 'gone')
        self.assertEqual(self.stand(CODE, file='other.rs'), 'not checked')

    def test_line_endings_and_folders_change_nothing(self):
        self.assertEqual(self.promise(CODE.replace('\n', '\r\n')), self.promise(CODE))

    def test_what_is_not_portable_is_refused(self):
        for file in ('/etc/a.rs', '../src/lib.rs', 'src\\lib.rs'):
            with self.assertRaises(ValueError):
                self.stand(CODE, file=file)


if __name__ == '__main__':
    unittest.main()
