"""Which functions end, against a stand-in for Rattle."""

import pathlib
import unittest

from rox.check import check
from rox.crate import Crate
from rox.rattle import Goal, Problem, Result
from rox.rules import likely_measure
from rox.source import functions, loops

FILE = 'fn slow() {}\nfn calls() { slow() }\nfn fine() {}\nfn may(a: u8) -> u8 { a - 1 }\n'


def stand_in(text):
    lines = text.split('\n')
    if '#[never_panics] fn may' in text:
        return Result(False, [Problem('goals', 'src/lib.rt', 4, 30, [Goal('sub-allowed', 4, '(args.a < 1) → (p)')])])
    for i, name in enumerate(['slow', 'calls']):
        if '#[total]' in lines[i]:
            return Result(False, [Problem('goals', 'src/lib.rt', i + 1, lines[i].index('fn ') + 1, [Goal(f'{name}-ends', i + 1, 'p → (slow-total_if x)')])])
    return Result(True, [])


class Ends(unittest.TestCase):
    def run_check(self, ends):
        def build(crates):
            return {n: stand_in(c.files['lib.rt']) if c.root == 'lib.rt' else Result(True, []) for n, c in crates.items()}
        return check(Crate(pathlib.Path('/x'), 'file.rs', {'file.rs': FILE}), build, ends)

    def test_a_caller_of_one_that_may_not_end(self):
        report = self.run_check(True)
        self.assertEqual([v.ends for v in report.functions], ['no', 'no', 'yes', 'unknown'])
        self.assertEqual([v.panics for v in report.functions], ['never', 'never', 'never', 'may'])
        self.assertEqual(report.functions[1].reasons[0].message, 'may not end: calls `slow`, which may not end')

    def test_nothing_is_said_unless_asked(self):
        self.assertEqual({v.ends for v in self.run_check(False).functions}, {'not asked'})


class Measures(unittest.TestCase):
    def test_what_a_condition_suggests(self):
        for condition, expected in [('low < high', '(now.high - now.low)'), ('b != 0', 'now.b'), ('i < v.len() && v[i] != 0', '((length now.v) - now.i)'),
                                    ('i <= 9', '((9 + 1) - now.i)'), ('n > 1', '(now.n - 1)'), ('next()', None), ('s < 9', None), ('let Some(x) = it', None)]:
            code = f'fn f(v: &mut [u8], s: i32) {{ while {condition} {{ }} }}'
            function, = functions(code)
            loop, = loops(code, function)
            self.assertEqual(likely_measure(loop, code, function, {}), expected, condition)


if __name__ == '__main__':
    unittest.main()
