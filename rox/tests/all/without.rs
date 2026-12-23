//! What is left out with a crate that Rattle can't read. What stays must mean what it meant.

use rox::source::{Text, functions, string, text};
use rox::without::{Lost, without};

const SERDE: &str =
    "pub trait Serialize { fn serialize(&self); } pub trait Shout { fn len(&self) -> usize; fn shout(&self); } pub struct Value; pub fn load() -> Value {} ";

/// The text without what is cut, and the names of the functions that are only set aside. None if we stop.
fn left_of(code: &str, before: Lost, name: &str, source: &str) -> Option<(String, Vec<String>)> {
    let mut made: Text = text(code);
    let missing = [(name.to_string(), vec![text(source)])];
    let found = without(&[("lib.rs", &made)], &missing, before).ok()?;
    let names: Vec<String> = functions(&made).into_iter().filter(|f| found.asides.contains(&("lib.rs".to_string(), f.name_at))).map(|f| f.name).collect();
    for (start, end) in &found.cuts[0].1 {
        made[*start..*end].fill(' ');
    }
    let made = string(&made);
    let kept = names.into_iter().filter(|name| made.contains(&format!("fn {}", name.rsplit("::").next().unwrap()))).collect();
    Some((made.split_whitespace().collect::<Vec<_>>().join(" "), kept))
}

fn check(code: &str, expected: &str, asides: &[&str]) {
    check_with("serde", SERDE, code, expected, asides);
}

fn check_with(name: &str, source: &str, code: &str, expected: &str, asides: &[&str]) {
    let (made, kept) = left_of(code, Lost::default(), name, source).expect(code);
    assert_eq!((made.as_str(), kept), (expected, asides.iter().map(|a| a.to_string()).collect()));
}

fn asides(code: &str) -> Vec<String> {
    left_of(code, Lost::default(), "serde", SERDE).expect(code).1
}

#[test]
fn a_body_is_set_aside_and_a_header_is_cut_with_all_that_needs_it() {
    check(
        "use serde::Value; fn free(a: u8) -> u8 { a } fn body() -> u8 { serde::load(); 1 } fn header(v: Value) {} fn caller() { header(serde_free()) } fn far() { caller() }",
        "fn free(a: u8) -> u8 { a } fn body() -> u8 { serde::load(); 1 } fn caller() { header(serde_free()) } fn far() { caller() }",
        &["body", "caller"],
    );
}

#[test]
fn types_that_hold_a_lost_one_go_too() {
    check(
        "struct A(serde::Value); struct B { a: A } enum C { X(B) } struct D; impl B { fn new() {} } fn f() -> C { todo() } fn g(d: D) {} fn h() { f(); }",
        "struct D; fn g(d: D) {} fn h() { f(); }",
        &["h"],
    );
}

#[test]
fn derives() {
    check(
        "use serde::Serialize; #[derive(Clone, Serialize, Debug)] #[serde(rename_all = \"x\")] struct A { #[serde(default)] x: u8 } fn f(a: A) -> u8 { a.x }",
        "#[derive(Clone, Debug)] struct A { x: u8 } fn f(a: A) -> u8 { a.x }",
        &[],
    );
    check("#[derive(Clone, serde::Serialize)] struct A;", "#[derive(Clone, )] struct A;", &[]);
    check_with("clap", "pub trait Parser {}", "#[derive(clap::Parser)] struct A; fn f(a: &A) {} fn g() {}", "fn g() {}", &[]);
}

/// Without the trait, `x.len()` would still build, and call the slice's.
#[test]
fn a_method_that_could_quietly_become_another() {
    assert_eq!(asides("use serde::Shout; fn f(x: &[u8]) -> usize { x.len() } fn g(x: &[u8]) -> usize { x.iter().count() }"), ["f"]);
    assert_eq!(asides("use serde::Shout as _; fn f(x: &[u8]) -> usize { x.len() }"), ["f"]);
    // The same for an inherent method that is cut, or a whole impl.
    check(
        "struct A(Vec<u8>); impl A { fn first(&self) -> serde::Value {} fn ok(&self) {} } fn f(a: A) { a.first(); } fn g(a: A) { a.ok() }",
        "struct A(Vec<u8>); impl A { fn ok(&self) {} } fn f(a: A) { a.first(); } fn g(a: A) { a.ok() }",
        &["f"],
    );
    check(
        "struct A(Vec<u8>); struct B; impl Iterator for A { type Item = serde::Value; fn next(&mut self) {} } fn f(a: A) { a.next(); } fn g(b: B) {}",
        "struct B; fn g(b: B) {}",
        &[],
    );
    check(
        "struct A<T>(T); struct T2; impl<T: Copy> Iterator for A<T> { type Item = serde::Value; fn next(&mut self) {} } fn f<T>(t: T) {}",
        "struct T2; fn f<T>(t: T) {}",
        &[],
    );
}

#[test]
fn impls_that_a_lost_value_has_to_reach() {
    check(
        "enum E { X } impl From<serde::Value> for E { fn from(e: serde::Value) -> E { E::X } } impl serde::Serialize for E { fn serialize(&self) {} } fn f(e: E) {}",
        "enum E { X } fn f(e: E) {}",
        &[],
    );
}

#[test]
fn part_of_a_use() {
    check(
        "mod e { pub struct Bad(serde::Value); pub struct Good; } use crate::e::{Bad as Worse, Good}; use e::Bad; fn f(g: Good) {} fn h(w: Worse) {}",
        "mod e { pub struct Good; } use crate::e::{ Good}; fn f(g: Good) {}",
        &[],
    );
}

#[test]
fn macros_and_attributes() {
    assert_eq!(asides("macro_rules! put { () => { serde::load() } } fn f() { put!() } fn g() {}"), ["f"]);
    assert_eq!(asides("use serde::load; fn f(x: u8) { println!(\"{load}\") } fn g() {}"), ["f"]);
    check_with("tokio", "", "#[tokio::main] async fn main() {} fn f() {}", "fn f() {}", &[]);
    let code = "use tracing::instrument; #[instrument] fn a() {} #[inline] fn f() {}";
    check_with("tracing", "pub fn instrument() {}", code, "#[inline] fn f() {}", &[]);
    check_with("magic", "", "use magic::magic; #[magic] fn a() {} #[magic] struct A; fn f() {}", "fn f() {}", &[]);
    check("#![no_std] use serde::Value; fn f() {}", "#![no_std] fn f() {}", &[]);
}

#[test]
fn what_another_crate_lost() {
    let before = Lost { names: ["gone".to_string()].into(), methods: ["odd".to_string()].into() };
    let found = left_of("fn f() { low::gone() } fn g(x: u8) { x.odd() } fn h() {}", before, "none", "").unwrap();
    assert_eq!(found.1, ["f", "g"]);
}

#[test]
fn where_we_stop() {
    for code in [
        "use serde::*; fn f() {}",
        "use serde::prelude::*;",
        "serde::items! { a } fn f() {}",
        "use serde::Unheard;",
        "trait T {} impl T for u8 { fn a(x: serde::Value) {} }",
    ] {
        assert_eq!(left_of(code, Lost::default(), "serde", SERDE), None, "{code}");
    }
}
