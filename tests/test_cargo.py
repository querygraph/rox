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
        self.assertEqual([len(each) for each in seen], [2, 4, 2], 'the two in the middle share a build')
        top = rattle._place('app', seen[-1][next(name for name in seen[-1] if name.endswith('_calm'))], {})
        self.assertEqual([each.name for each in top.below()], ['low', 'left', 'right'])
        self.assertEqual(top._words('typing')[-7:], [w for each in top.below() for w in ('--contracts', f'work/{each.hash}/{each.name}.contracts')] + [f'work/{top.hash}/app.theorem'])
        self.assertNotIn('low.rti', ' '.join(top._words('theorem')), 'a crate sees only those that it names')
        self.assertIn('Checked together with left 0.1.0, low 0.1.0, right 0.1.0.', report.notes)

    def test_what_needs_a_crate_that_rattle_refuses_is_left_out(self):
        self.package('low', 'pub fn a(x: Odd) {}')
        self.package('app', 'pub fn b() {}\npub fn c() { low::a(1) }', low='path = "../low"')
        glob = self.package('glob', 'use low::*;\npub fn b() {}', low='path = "../low"')

        def build(crates):
            return {name: rattle.Result('Odd' not in str(each), [rattle.Problem('no such type', 'src/lib.rs', 1, 11)] if 'Odd' in str(each) else []) for name, each in crates.items()}
        for folder in (self.top / 'app', glob):
            self.lock(folder)
        report = check(crate.find(self.top / 'app'), build)
        self.assertEqual([(v.safe, v.panics) for v in report.functions], [('yes, if', 'never'), ('unknown', 'unknown')])
        self.assertEqual(report.notes[:2], ['Rattle gives no verdict on low 0.1.0. lib.rs line 1: no such type.', 'Rox left out what needs `low`, and checked the rest.'])
        report = check(crate.find(glob), build)
        self.assertEqual([v.safe for v in report.functions], ['unknown'])
        self.assertIn('could bring in any name', report.refused[0].message)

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
        self.assertIn('rename', crate.find(renamed).uses['other'].unread)

    def test_an_optional_crate_counts_only_if_it_is_on(self):
        manifest = {'dependencies': {'a': {'optional': True}}, 'features': {'x': ['dep:a']}}
        self.assertEqual([cargo.uses_others(manifest, f) for f in ((), ('x',), ('a',))], [False, True, True])
        self.assertTrue(cargo.uses_others({'target': {'cfg(unix)': {'dependencies': {'b': '1'}}}}, ()))


if __name__ == '__main__':
    unittest.main()
