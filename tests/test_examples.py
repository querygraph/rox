"""Inputs that make a function panic, found with the real rustc and without Rattle."""

import pathlib
import shutil
import unittest

from rox import examples
from rox.crate import Crate
from rox.source import functions

CODE = '''pub struct Tank { pub level: u32, pub limit: u32 }
impl Tank { pub fn room(&self) -> u32 { self.limit - self.level } }
pub struct Kept { inside: u32 }
impl Kept { pub fn less(&self) -> u32 { self.inside - 1 } }
pub fn midpoint(low: usize, high: usize) -> usize { low + (high - low) / 2 }
pub fn at(items: &mut [u8], i: usize) -> u8 { items[i] }
pub fn fine(a: u8) -> u8 { a / 2 }
pub fn forever(a: u8) { while a < 10 {} }
pub fn grows(a: u8) -> usize { let mut v = vec![a]; loop { v.extend_from_within(..); } }
pub fn prints(a: u8) { loop { println!("{a}"); } }
pub fn opaque(a: impl Fn() -> u8) -> u8 { a() - 1 }
pub fn parsed(s: &str) -> u32 { s.parse().unwrap() }
'''


def find(files, root='lib.rs'):
    wanted = {f.name: (name, f) for name, text in files.items() for f in functions(text)}
    return examples.find(Crate(pathlib.Path('/x'), root, files), files, wanted)


@unittest.skipUnless(shutil.which('rustc'), 'needs rustc')
class Examples(unittest.TestCase):
    def test_what_panics(self):
        found, note = find({'lib.rs': CODE + 'mod other;\n', 'other.rs': 'fn hidden(a: u8) -> u8 { a - 1 }\n'})
        self.assertEqual(note, '')
        self.assertEqual({name: (e['call'], e['file'], e['line']) for name, e in found.items()}, {
            'Tank::room': ('Tank::room(&Tank { level: 1, limit: 0 })', 'lib.rs', 2), 'midpoint': ('midpoint(1, 0)', 'lib.rs', 5),
            'at': ('at(&mut [], 0)', 'lib.rs', 6), 'parsed': ('parsed("")', 'lib.rs', 12), 'hidden': ('hidden(0)', 'other.rs', 1)})
        self.assertIn('subtract with overflow', found['midpoint']['message'])


class Refusals(unittest.TestCase):
    def test_code_that_could_reach_outside_is_never_run(self):
        for code in ('use std::fs; fn f(a: u8) {}', 'use std::{fs, io}; fn f() { fs::remove_file("x"); }', 'use std::process::Command;',
                     'extern "C" { fn system(); }', 'use std::os::unix as u;', 'use std::{io, fs as f};', 'use std::{self as s, process};', 'include!("x.rs");', 'fn f() { std::r#fs::x() }', 'fn f() { std::net::x() }'):
            self.assertIsNotNone(examples.outside({'a.rs': code}), code)
        self.assertIsNone(examples.outside({'a.rs': 'extern crate alloc; fn process(env: u8) { process(env); } // std::fs'}))


if __name__ == '__main__':
    unittest.main()
