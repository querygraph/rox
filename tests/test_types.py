"""Types and functions that Rattle takes only without a promise."""

import pathlib
import unittest

from rox.check import check
from rox.crate import Crate
from rox.rattle import Goal, Problem, Result


def verdicts(text, answer):
    def build(crates):
        return {n: answer(c.files['lib.rt']) if c.root == 'lib.rt' else Result(True, []) for n, c in crates.items()}
    return check(Crate(pathlib.Path('/x'), 'file.rs', {'file.rs': text}), build)


class Types(unittest.TestCase):
    def test_a_derive_that_may_panic_costs_no_function_its_mark(self):
        def answer(text):
            exempt = '#[partial] pub struct' in text
            return Result(exempt, [] if exempt else [Problem('`T-impl-Clone-clone` has goals', 'src/lib.rt', 2, 1, [Goal('add-allowed', 2, 'p')])])
        report = verdicts('\n#[derive(Clone)] #[repr(C)] pub struct T(u8);\nstruct U;\nfn f() {}\n', answer)
        self.assertEqual(([v.panics for v in report.functions], report.builds), (['never'], 2))

    def test_types_that_hold_themselves_and_have_no_derive(self):
        """Neither takes a mark, so the crate's has to go, and the third type gets its own."""
        def answer(text):
            if '#![total(derives)]' in text:
                return Result(False, [Problem('it needs a size', 'src/lib.rt', line, 1) for line in (2, 3)])
            return Result('#[never_panics] struct V' in text and '] struct T' not in text, [])
        report = verdicts('\nstruct T(Option<Box<T>>);\nstruct U(Option<Box<U>>);\n\n\n\n\n#[derive(Clone)] struct V;\nfn f() {}\n', answer)
        self.assertEqual(([v.panics for v in report.functions], report.builds), (['never'], 2))

    def test_a_function_that_cannot_be_marked_costs_only_itself(self):
        def answer(text):
            marked = '#[never_panics] fn f' in text
            return Result(not marked, [Problem('no', 'src/lib.rt', 2, 20)] if marked else [])
        report = verdicts('\nfn f() {}\nfn g() {}\n', answer)
        self.assertEqual([v.panics for v in report.functions], ['unknown', 'never'])


if __name__ == '__main__':
    unittest.main()
