"""The loop that takes promises back, against a stand-in for Rattle."""

import unittest

from rox.check import MAY_PANIC, check
from rox.rattle import Goal, Problem, Result

FILE = b'fn low(a: u8) -> u8 { a - 1 }\nfn high(a: u8) -> u8 { low(a) }\nfn fine() {}\n'


def stand_in(text):
    """`low` always panics, and `high` only fails once `low` admits it."""
    lines = text.split('\n')
    if MAY_PANIC not in lines[1]:
        return Result(False, [Problem('`low` has goals', 2, 1, [Goal('sub-allowed', 2, '(args.a < 1) → (p)')])])
    if MAY_PANIC not in lines[2]:
        return Result(False, [Problem('`high` has goals', 3, 1, [Goal('low-allowed', 3, '(⟦⊤⟧) → (p)')])])
    return Result(True, [])


class Check(unittest.TestCase):
    def run_check(self, safe=Result(True, []), calm=stand_in):
        def build(crates):
            return {name: safe if kind == 'rs' else calm(text) for name, (kind, text) in crates.items()}
        return check('file.rs', FILE, build)

    def test_callers_of_an_open_function(self):
        report = self.run_check()
        self.assertEqual([v.panics for v in report.functions], ['may', 'may', 'never'])
        self.assertEqual([(r.line, r.message) for v in report.functions for r in v.reasons],
                         [(1, 'the subtraction may go below zero, when `a < 1`'), (2, 'calls `low`, which may panic')])
        self.assertEqual(report.builds, 3)

    def test_nothing_is_claimed_without_a_verdict(self):
        broken = lambda text: Result(False, [Problem('internal error', 2, 1)])
        self.assertEqual({v.panics for v in self.run_check(calm=broken).functions}, {'unknown'})

    def test_nothing_is_safe_without_a_verdict(self):
        goal = Problem('`low` has goals', 1, 1, [Goal('get_unchecked-requires', 1, 'p')])
        report = self.run_check(safe=Result(False, [goal]))
        self.assertEqual([v.safe for v in report.functions], ['no', 'unknown', 'unknown'])
        self.assertEqual({v.panics for v in report.functions}, {'unknown'})


if __name__ == '__main__':
    unittest.main()
