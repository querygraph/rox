"""What a person approves, and what an editor asks for."""

import json
import pathlib
import unittest

from rox import crate
from rox.check import _Check, outline

PATH = pathlib.Path('/nowhere/a.rs')


def promises(text):
    return {v.id: v.promise for v in _Check(crate.find(PATH, {str(PATH): text}), None).report.functions}


class Promise(unittest.TestCase):
    code = 'struct In { x: u8 }\nstruct Out { i: In }\n//@ ensures result == o.i.x\nfn f(o: &Out) -> u8 { o.i.x }\nfn g() {}'

    def test_it_covers_the_types_that_it_leads_to(self):
        first = promises(self.code)
        self.assertEqual(list(first['f']['types']), ['In', 'Out'])
        self.assertIsNone(first['g'])
        for old, new in [('{ x: u8 }', '{ x: u8, y: u8 }'), ('== o.i.x', '<= o.i.x'), ('fn f(o', 'pub fn f(o')]:
            self.assertNotEqual(promises(self.code.replace(old, new, 1))['f']['digest'], first['f']['digest'], new)

    def test_the_body_and_layout_are_free(self):
        changed = self.code.replace('{ o.i.x }', '{ let a = o.i.x; a }').replace('fn f(o', 'fn  f( o')
        self.assertEqual(promises(changed)['f'], promises(self.code)['f'])


class Outline(unittest.TestCase):
    def test_places_are_bytes_and_ids_differ(self):
        text = '// é\nimpl A { fn f() {} }\nimpl B<u8> { fn f() {} }\nimpl B<u16> { fn f() {} }\n'
        found = outline(crate.find(PATH, {str(PATH): text}), 'a.rs')
        self.assertEqual([f['id'] for f in found['functions']], ['A::f', 'B::f', 'B::f#2'])
        for f in found['functions']:
            self.assertEqual(text.encode()[slice(*f['nameBytes'])], b'f')
            self.assertEqual(text.encode()[slice(*f['bytes'])], b'fn f() {}')
        json.dumps(found)


if __name__ == '__main__':
    unittest.main()
