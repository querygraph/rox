import unittest

from rox.conditions import as_module, settled


class Conditions(unittest.TestCase):
    def settle(self, text, features=()):
        found = settled(text, features)
        self.assertEqual([len(line) for line in found.split('\n')], [len(line) for line in text.split('\n')])
        return ' '.join(found.split())

    def test_items(self):
        self.assertEqual(self.settle('#[cfg(windows)]\n#[inline] pub fn a() { x; }\n#[cfg(not(windows))] pub fn a() {}'), 'pub fn a() {}')
        self.assertEqual(self.settle('#[cfg(feature = "std")] use std::{a, b}; #[cfg(all(unix, any(feature = "x", target_pointer_width = "32")))] mod m;', ['std']),
                         'use std::{a, b};')
        self.assertEqual(self.settle('#[cfg(docsrs)] const A: [u8; 2] = { [1; 2] }; const B: u8 = 1;'), 'const B: u8 = 1;')

    def test_attributes(self):
        self.assertEqual(self.settle('#[cfg_attr(feature = "p", no_panic)] fn a() {}'), 'fn a() {}')
        self.assertEqual(self.settle('#[cfg_attr(unix, derive(Clone, Copy))] struct A;'), '#[ derive(Clone, Copy) ] struct A;')

    def test_what_stays(self):
        for text in ('struct A { #[cfg(windows)] x: u8, y: u8 }', 'macro_rules! m { ($w:literal) => { #[cfg(target_os = $w)] fn a() {} } }', 'm!(u8 #[cfg(unix)]);', '#![cfg(windows)] fn a() {}'):
            self.assertEqual(self.settle(text), text)

    def test_names(self):
        self.assertEqual(as_module('#![no_std] extern crate alloc; use core::fmt; fn f(x: ::core::u8) { a::core::b(); alloc::vec![] }', True).split(),
                         'use std ::fmt; fn f(x: ::std ::u8) { a::core::b(); std ::vec![] }'.split())
        self.assertEqual(as_module('#[rustfmt::skip] mod a;', False).split(), ['mod', 'a;'])
        self.assertEqual(as_module('mod core; use core::x;', False), 'mod core; use core::x;')


if __name__ == '__main__':
    unittest.main()
