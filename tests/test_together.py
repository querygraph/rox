"""Many checks that share each build."""

import pathlib
import unittest

from rox.crate import Crate
from rox.rattle import Result, Unavailable
from rox.together import check_all
from tests.test_check import FILE, stand_in


class Together(unittest.TestCase):
    def crates(self):
        texts = [FILE, '\n\nfn fine() {}\n', FILE.replace('fine', 'good')]
        return [Crate(pathlib.Path(f'/{i}'), 'file.rs', {'file.rs': text}) for i, text in enumerate(texts)]

    def test_each_keeps_its_own_answer(self):
        sizes = []

        def build(crates):
            sizes.append(len(crates))
            return {n: stand_in(c.files['lib.rt']) if c.root == 'lib.rt' else Result(True, []) for n, c in crates.items()}
        reports = check_all(self.crates(), build)
        self.assertEqual([[v.panics for v in r.functions] for r in reports],
                         [['may', 'may', 'never'], ['never'], ['may', 'may', 'never']])
        self.assertEqual(sizes, [6, 2, 2])

    def test_a_build_that_fails_stops_them_all(self):
        def build(crates):
            raise Unavailable('no')
        self.assertEqual([type(r) for r in check_all(self.crates(), build)], [Unavailable] * 3)


if __name__ == '__main__':
    unittest.main()
