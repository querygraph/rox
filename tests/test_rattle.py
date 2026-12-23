"""What Rox asks Rattle to do, and what it makes of the answer."""

import unittest

from rox import rattle
from rox.rattle import Package


class Steps(unittest.TestCase):
    def place(self, **more):
        return rattle._place('mine', Package('lib.rt', {'lib.rt': 'fn a() {}'}, **more), {})

    def test_every_word_of_the_sample_is_replaced(self):
        for step in ('interface', 'contracts', 'theorem', 'typing'):
            self.assertNotIn(rattle.PROVER['sample'], ' '.join(self.place(invariants='x')._words(step)))

    def test_a_place_changes_with_all_that_goes_in(self):
        low = Package('lib.rs', {'lib.rs': ''})
        places = [self.place(), self.place(edition='2018'), self.place(features=('a',)), self.place(invariants='x'), self.place(const_eval=True),
                  self.place(uses={'low': low}), self.place(uses={'low': Package('lib.rs', {'lib.rs': ' '})}), self.place(called='other')]
        self.assertEqual(len({place.hash for place in places}), len(places))
        self.assertEqual(self.place().hash, self.place().hash)

    def test_only_constants_need_the_codegen_interfaces(self):
        self.assertNotIn('--codegen-interface', self.place()._words('theorem'))
        self.assertIn('--codegen-interface', self.place(const_eval=True)._words('theorem'))

    def test_errors_of_another_crate_are_not_ours(self):
        log = 'error: `a` has goals that its tactic doesn\'t prove\n  --> work/abc/src/lib.rs:3:4\n   goal a-requires, line 5 : p\nerror: odd\n --> work/xyz/src/lib.rs:1:1\n'
        found = rattle.problems(log, 'abc')
        self.assertEqual([(p.file, p.line, p.goals[0].line) for p in found], [('src/lib.rs', 3, 5)])


if __name__ == '__main__':
    unittest.main()
