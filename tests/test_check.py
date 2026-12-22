"""The loop that takes promises back, against a stand-in for Rattle."""

import pathlib
import unittest

from rox.check import check
from rox.crate import Crate
from rox.rattle import Goal, Problem, Result

FILE = 'fn low(a: u8) -> u8 { a - 1 }\nfn high(a: u8) -> u8 { low(a) }\nfn fine() {}\n'


def stand_in(text):
    """`low` always panics, and `high` only fails once `low` admits it."""
    lines = text.split('\n')
    if '#[never_panics]' in lines[0]:
        return Result(False, [Problem('`low` has goals', 'src/lib.rt', 1, lines[0].index('fn') + 1, [Goal('sub-allowed', 1, '(args.a < 1) → (p)')])])
    if '#[never_panics]' in lines[1]:
        return Result(False, [Problem('`high` has goals', 'src/lib.rt', 2, 17, [Goal('low-allowed', 2, '(low-panics_only_if this-call args.a) → (p)')])])
    return Result(True, [])


class Check(unittest.TestCase):
    def run_check(self, safe=Result(True, []), calm=stand_in):
        def build(crates):
            return {name: calm(c.files['lib.rt']) if c.root == 'lib.rt' else safe for name, c in crates.items()}
        return check(Crate(pathlib.Path('/x'), 'file.rs', {'file.rs': FILE}), build)

    def test_callers_of_an_open_function(self):
        report = self.run_check()
        self.assertEqual([v.panics for v in report.functions], ['may', 'may', 'never'])
        self.assertEqual([(r.line, r.message) for v in report.functions for r in v.reasons],
                         [(1, 'the subtraction may go below zero, when `a < 1`'), (2, 'calls `low`, which may panic')])
        self.assertEqual(report.builds, 3)

    def test_nothing_is_claimed_without_a_verdict(self):
        broken = lambda text: Result(False, [Problem('internal error', '', 2, 1)])
        self.assertEqual({v.panics for v in self.run_check(calm=broken).functions}, {'unknown'})

    def test_nothing_is_safe_without_a_verdict(self):
        goal = Problem('`low` has goals', 'src/file.rs', 1, 1, [Goal('get_unchecked-requires', 1, 'p')])
        report = self.run_check(safe=Result(False, [goal]))
        self.assertEqual([v.safe for v in report.functions], ['no', 'unknown', 'unknown'])
        self.assertEqual({v.panics for v in report.functions}, {'unknown'})


if __name__ == '__main__':
    unittest.main()
