"""Crates that use other crates, as Cargo names them. This needs Cargo, and no network."""

import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

from rox import cargo, crate, rattle
from rox.check import check, outline

USES = pathlib.Path(__file__).parent / 'files/uses'


@unittest.skipUnless(shutil.which('cargo'), 'needs Cargo')
class Uses(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.top = pathlib.Path(folder.name).resolve()

    def package(self, name, code='', **uses):
        folder = self.top / name
        (folder / 'src').mkdir(parents=True)
        lines = ''.join(f'{each.replace("_", "-")} = {{ {how} }}\n' for each, how in uses.items())
        (folder / 'Cargo.toml').write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n{lines}')
        (folder / 'src/lib.rs').write_text(code)
        return folder

    def lock(self, folder):
        subprocess.run(['cargo', 'generate-lockfile', '--offline'], cwd=folder, check=True, capture_output=True)

    def files(self):
        return {p: p.read_bytes() for p in self.top.rglob('*') if p.is_file()}

    def test_a_crate_that_two_others_use_is_there_once(self):
        self.package('low', 'pub fn a() {}')
        self.package('left', '', low='path = "../low"')
        self.package('right', '', low='path = "../low"')
        app = self.package('app', '', left='path = "../left"', right='path = "../right"')
        self.lock(app)
        before = self.files()
        found = crate.find(app)
        self.assertIs(found.uses['left'].uses['low'], found.uses['right'].uses['low'])
        self.assertEqual(self.files(), before)
        self.assertIn('../../low/src/lib.rs', found.beside)
        self.assertIn('../Cargo.lock', outline(found, 'lib.rs')['files'])
        seen = []

        def build(crates):
            seen.append(crates)
            return {name: rattle.Result(True, []) for name in crates}
        report = check(found, build)
        self.assertEqual(len(seen), 4)
        places = [place.split('/', 1)[1] for place, *_ in rattle._places(seen[-1]) if '/' in place and '_calm' in place]
        self.assertEqual(sorted(places), ['deps/left', 'deps/low', 'deps/right'])
        self.assertIn('Checked together with left 0.1.0, low 0.1.0, right 0.1.0.', report.notes)

    def test_a_crate_that_rattle_refuses_stops_the_ones_that_use_it(self):
        self.package('low', 'pub fn a(x: Odd) {}')
        app = self.package('app', 'pub fn b() {}', low='path = "../low"')
        self.lock(app)
        report = check(crate.find(app), lambda crates: {name: rattle.Result(False, [rattle.Problem('no such type', 'src/lib.rs', 1, 11)]) for name in crates})
        self.assertEqual([v.safe for v in report.functions], ['unknown'])
        self.assertEqual(report.notes, ['Rattle gives no verdict on the crate low 0.1.0, which this one uses, so nothing here is confirmed. lib.rs line 1: no such type.'])

    def test_what_is_refused(self):
        self.package('low')
        app = self.package('app', '', low='path = "../low"')
        before = self.files()
        with self.assertRaisesRegex(ValueError, 'cargo fetch'):
            crate.find(app)
        self.assertEqual(self.files(), before, 'Rox wrote a lock file')
        self.lock(app)
        with self.assertRaisesRegex(ValueError, 'Save Cargo.toml first'):
            crate.find(app, {str(app / 'Cargo.toml'): '[package]\nname = "app"'})
        renamed = self.package('renamed', '', other='path = "../low", package = "low"')
        self.lock(renamed)
        with self.assertRaisesRegex(ValueError, 'rename'):
            crate.find(renamed)

    def test_an_optional_crate_counts_only_if_it_is_on(self):
        manifest = {'dependencies': {'a': {'optional': True}}, 'features': {'x': ['dep:a']}}
        self.assertEqual([cargo.uses_others(manifest, f) for f in ((), ('x',), ('a',))], [False, True, True])
        self.assertTrue(cargo.uses_others({'target': {'cfg(unix)': {'dependencies': {'b': '1'}}}}, ()))


if __name__ == '__main__':
    unittest.main()
