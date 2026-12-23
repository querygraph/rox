"""What Rox remembers, and what it must ask again."""

import pathlib
import tempfile
import unittest

from rox.memory import remembering
from rox.rattle import Goal, Package, Problem, Result


class Memory(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder, self.asked = pathlib.Path(folder.name), []

    def ask(self, text, answer, version='1'):
        def build(crates):
            self.asked.append(text)
            return {name: answer for name in crates}
        return remembering(build, self.folder, lambda: version)({'a': Package('lib.rt', {'lib.rt': text})})['a']

    def test_the_same_files_are_asked_once(self):
        failure = Result(False, [Problem('m', 'src/lib.rt', 1, 2, [Goal('g', 1, 't')])])
        self.assertEqual([self.ask('x', failure), self.ask('x', None)], [failure, failure])
        self.assertEqual(self.ask('y', Result(True, [])), Result(True, []))
        self.assertEqual(self.asked, ['x', 'y'])

    def test_another_rattle_is_asked_again(self):
        self.ask('x', Result(True, []))
        self.ask('x', Result(True, []), version='2')
        self.ask('x', Result(True, []), version=None)
        self.assertEqual(len(self.asked), 3)

    def test_a_failure_without_a_place_is_asked_again(self):
        for answer in (Result(False, []), Result(False, [Problem('crash')])):
            self.ask('x', answer)
        self.assertEqual(len(self.asked), 2)


if __name__ == '__main__':
    unittest.main()
