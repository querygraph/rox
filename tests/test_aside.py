"""Functions that are set aside, against a stand-in for Rattle."""

import pathlib
import unittest

from rox.check import check
from rox.crate import Crate
from rox.rattle import Goal, Problem, Result

FILE = 'fn odd() -> u8 { strange!() }\nfn raw() -> u8 { unsafe { x } }\nfn fine() {}\n'


def run(text, plain):
    seen = []

    def build(crates):
        found = {}
        for name, crate in crates.items():
            marked = crate.root == 'lib.rt'
            seen.append((marked, crate.files[crate.root]))
            found[name] = Result(True, []) if marked else plain(crate.files[crate.root])
        return found
    return check(Crate(pathlib.Path('/x'), 'file.rs', {'file.rs': text}), build), seen


class Aside(unittest.TestCase):
    def test_the_rest_is_checked_and_says_what_it_assumes(self):
        def plain(text):
            if 'strange' in text:
                return Result(False, [Problem('no such macro', 'src/file.rs', 1, 18)])
            if 'unsafe' in text:
                return Result(False, [Problem('`raw` has goals', 'src/file.rs', 2, 4, [Goal('x-requires', 2, 'p')])])
            return Result(True, [])
        report, seen = run(FILE, plain)
        self.assertEqual([(v.safe, v.panics) for v in report.functions], [('unknown', 'unknown'), ('no', 'unknown'), ('yes, if', 'never')])
        self.assertEqual([a['id'] for a in report.aside], ['odd', 'raw'])
        self.assertIn('assumes that `odd` and `raw` are safe', report.notes[-1])
        self.assertEqual(seen[-1][1].split('\n')[2], '#[never_panics] fn fine() {}')
        self.assertNotIn('never_panics', seen[-1][1].split('\n')[0] + seen[-1][1].split('\n')[1])

    def test_a_problem_outside_every_body_stops_the_check(self):
        report, _ = run(FILE, lambda text: Result(False, [Problem('no such type', 'src/file.rs', 1, 13)]))
        self.assertEqual({v.safe for v in report.functions}, {'unknown'})
        self.assertEqual([p.message for p in report.refused], ['no such type'])
        self.assertEqual(report.aside, [])

    def test_a_function_that_a_macro_writes(self):
        text = 'macro_rules! make { ($t:ty) => { impl T for $t { fn raw(self) -> u8 { unsafe { x } } fn ok() {} } }; }\nmake!(u8);\nfn fine() {}\n'

        def plain(text):
            if 'unsafe' in text:
                return Result(False, [Problem('`impl-T-for-u8-raw` has goals that its tactic doesn\'t prove', 'src/file.rs', 2, 1, [Goal('x-requires', 2, 'p')])])
            return Result(True, [])
        report, seen = run(text, plain)
        self.assertEqual([(v.id, v.safe) for v in report.functions], [('fine', 'yes, if'), ('make!::raw', 'no')])
        self.assertEqual([a['id'] for a in report.aside], ['make!::raw'])
        self.assertIn('fn ok() {}', seen[-1][1])
        self.assertIn('loop {}', seen[-1][1])

    def test_a_macro_that_still_fails_stops_the_check(self):
        text = 'macro_rules! make { () => { fn odd(x: Odd) {} } }\nmake!();\nfn fine() {}\n'
        report, _ = run(text, lambda text: Result(False, [Problem('no such type', 'src/file.rs', 2, 1)]))
        self.assertEqual({v.safe for v in report.functions}, {'unknown'})
        self.assertEqual([p.message for p in report.refused], ['no such type'])

    def test_an_impl_of_sync(self):
        text = 'struct S<T>(T);\nunsafe impl<T> Sync for S<T> where T: Sync {}\nfn fine() {}\n'

        def plain(text):
            return Result('Sync' not in text, [Problem('this impl would let another thread', 'src/file.rs', 2, 1)] if 'Sync' in text else [])
        report, seen = run(text, plain)
        self.assertEqual([v.safe for v in report.functions], ['yes, if'])
        self.assertEqual(report.aside, [{'file': 'file.rs', 'id': 'unsafe impl Sync for S', 'line': 2}])
        self.assertNotIn('Sync', seen[-1][1])


if __name__ == '__main__':
    unittest.main()
