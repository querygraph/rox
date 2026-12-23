"""What is left out with a crate that Rattle can't read. What stays must mean what it meant."""

import unittest

from rox.source import functions
from rox.without import Lost, Stop, without

SERDE = 'pub trait Serialize { fn serialize(&self); } pub trait Shout { fn len(&self) -> usize; fn shout(&self); } pub struct Value; pub fn load() -> Value {} '


def left(text, before=None, **missing):
    """The text without what is cut, and the names of the functions that are only set aside."""
    found = without({'lib.rs': text}, missing or {'serde': [SERDE]}, before)
    names = [f.name for f in functions(text) if ('lib.rs', f.name_at) in found.asides]
    for start, end in found.cuts['lib.rs']:
        text = text[:start] + ' ' * (end - start) + text[end:]
    return ' '.join(text.split()), [name for name in names if f'fn {name.split("::")[-1]}' in text]


class Without(unittest.TestCase):
    def test_a_body_is_set_aside_and_a_header_is_cut_with_all_that_needs_it(self):
        text = ('use serde::Value; fn free(a: u8) -> u8 { a } fn body() -> u8 { serde::load(); 1 } fn header(v: Value) {} '
                'fn caller() { header(serde_free()) } fn far() { caller() }')
        self.assertEqual(left(text), ('fn free(a: u8) -> u8 { a } fn body() -> u8 { serde::load(); 1 } fn caller() { header(serde_free()) } fn far() { caller() }', ['body', 'caller']))

    def test_types_that_hold_a_lost_one_go_too(self):
        text = 'struct A(serde::Value); struct B { a: A } enum C { X(B) } struct D; impl B { fn new() {} } fn f() -> C { todo() } fn g(d: D) {} fn h() { f(); }'
        self.assertEqual(left(text), ('struct D; fn g(d: D) {} fn h() { f(); }', ['h']))

    def test_a_derive_that_writes_only_its_own_impl(self):
        text = 'use serde::Serialize; #[derive(Clone, Serialize, Debug)] #[serde(rename_all = "x")] struct A { #[serde(default)] x: u8 } fn f(a: A) -> u8 { a.x }'
        self.assertEqual(left(text), ('#[derive(Clone, Debug)] struct A { x: u8 } fn f(a: A) -> u8 { a.x }', []))
        self.assertEqual(left('#[derive(Clone, serde::Serialize)] struct A;'), ('#[derive(Clone, )] struct A;', []))

    def test_another_derive_loses_its_type(self):
        self.assertEqual(left('#[derive(clap::Parser)] struct A; fn f(a: &A) {} fn g() {}', clap=['pub trait Parser {}']), ('fn g() {}', []))

    def test_a_method_that_could_quietly_become_another(self):
        # Without the trait, `x.len()` would still build, and call the slice's.
        text = 'use serde::Shout; fn f(x: &[u8]) -> usize { x.len() } fn g(x: &[u8]) -> usize { x.iter().count() }'
        self.assertEqual(left(text)[1], ['f'])
        self.assertEqual(left('use serde::Shout as _; fn f(x: &[u8]) -> usize { x.len() }')[1], ['f'])
        # The same for an inherent method that is cut, or a whole impl.
        text = 'struct A(Vec<u8>); impl A { fn first(&self) -> serde::Value {} fn ok(&self) {} } fn f(a: A) { a.first(); } fn g(a: A) { a.ok() }'
        self.assertEqual(left(text), ('struct A(Vec<u8>); impl A { fn ok(&self) {} } fn f(a: A) { a.first(); } fn g(a: A) { a.ok() }', ['f']))
        text = 'struct A(Vec<u8>); struct B; impl Iterator for A { type Item = serde::Value; fn next(&mut self) {} } fn f(a: A) { a.next(); } fn g(b: B) {}'
        self.assertEqual(left(text), ('struct B; fn g(b: B) {}', []))
        text = 'struct A<T>(T); struct T2; impl<T: Copy> Iterator for A<T> { type Item = serde::Value; fn next(&mut self) {} } fn f<T>(t: T) {}'
        self.assertEqual(left(text), ('struct T2; fn f<T>(t: T) {}', []))

    def test_impls_that_a_lost_value_has_to_reach(self):
        text = 'enum E { X } impl From<serde::Value> for E { fn from(e: serde::Value) -> E { E::X } } impl serde::Serialize for E { fn serialize(&self) {} } fn f(e: E) {}'
        self.assertEqual(left(text), ('enum E { X } fn f(e: E) {}', []))

    def test_part_of_a_use(self):
        text = 'mod e { pub struct Bad(serde::Value); pub struct Good; } use crate::e::{Bad as Worse, Good}; use e::Bad; fn f(g: Good) {} fn h(w: Worse) {}'
        self.assertEqual(left(text), ('mod e { pub struct Good; } use crate::e::{ Good}; fn f(g: Good) {}', []))

    def test_a_macro_of_our_own(self):
        text = 'macro_rules! put { () => { serde::load() } } fn f() { put!() } fn g() {}'
        self.assertEqual(left(text)[1], ['f'])
        self.assertEqual(left('use serde::load; fn f(x: u8) { println!("{load}") } fn g() {}')[1], ['f'])

    def test_an_attribute_that_rewrites_a_function(self):
        self.assertEqual(left('#[tokio::main] async fn main() {} fn f() {}', tokio=['']), ('fn f() {}', []))
        self.assertEqual(left('use tracing::instrument; #[instrument] fn a() {} #[inline] fn f() {}', tracing=['pub fn instrument() {}']), ('#[inline] fn f() {}', []))
        self.assertEqual(left('use magic::magic; #[magic] fn a() {} #[magic] struct A; fn f() {}', magic=['']), ('fn f() {}', []))

    def test_what_another_crate_lost(self):
        self.assertEqual(left('fn f() { low::gone() } fn g(x: u8) { x.odd() } fn h() {}', Lost({'gone'}, {'odd'}), none=[''])[1], ['f', 'g'])

    def test_where_we_stop(self):
        for text in ('use serde::*; fn f() {}', 'use serde::prelude::*;', 'serde::items! { a } fn f() {}', 'use serde::Unheard;', 'trait T {} impl T for u8 { fn a(x: serde::Value) {} }'):
            with self.assertRaises(Stop, msg=text):
                left(text)

    def test_the_attributes_of_the_file_stay(self):
        self.assertEqual(left('#![no_std] use serde::Value; fn f() {}'), ('#![no_std] fn f() {}', []))


if __name__ == '__main__':
    unittest.main()
