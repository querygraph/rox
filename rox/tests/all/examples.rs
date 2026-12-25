//! Inputs that make a function panic, found with the real rustc and without Rattle.

use crate::one_file;
use rox::examples::{find, outside, test_rules};
use rox::rules::{read, structs};
use rox::source::{Text, functions, text};

const CODE: &str = r#"pub struct Tank { pub level: u32, pub limit: u32 }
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
mod other;
"#;

#[test]
fn what_panics() {
    let files: Vec<(String, Text)> = vec![("file.rs".to_string(), text(CODE)), ("other.rs".to_string(), text("fn hidden(a: u8) -> u8 { a - 1 }\n"))];
    let all: Vec<_> = files.iter().flat_map(|(name, code)| functions(code).into_iter().map(move |f| (name.as_str(), f))).collect();
    let wanted: Vec<_> = all.iter().enumerate().map(|(key, (name, f))| (key, *name, f)).collect();
    let (mut found, note) = find(&one_file("/x", ""), &files, &wanted);
    assert_eq!(note, "");
    found.sort_by_key(|(key, _)| *key);
    let shown: Vec<_> = found.iter().map(|(key, e)| (all[*key].1.name.as_str(), e.call.as_str(), e.file.as_str(), e.line)).collect();
    let expected = [
        ("Tank::room", "Tank::room(&Tank { level: 1, limit: 0 })", "file.rs", 2),
        ("midpoint", "midpoint(1, 0)", "file.rs", 5),
        ("at", "at(&mut [], 0)", "file.rs", 6),
        ("parsed", "parsed(\"\")", "file.rs", 12),
        ("hidden", "hidden(0)", "other.rs", 1),
    ];
    assert_eq!(shown, expected);
    assert!(found[1].1.message.contains("subtract with overflow"));
}

#[test]
fn code_that_could_reach_outside_is_never_run() {
    let reaches = |code: &str| outside(&[("a.rs".to_string(), text(code))]);
    for code in [
        "use std::fs; fn f(a: u8) {}",
        "use std::{fs, io}; fn f() { fs::remove_file(\"x\"); }",
        "use std::process::Command;",
        "extern \"C\" { fn system(); }",
        "use std::os::unix as u;",
        "use std::{io, fs as f};",
        "use std::{self as s, process};",
        "include!(\"x.rs\");",
        "fn f() { std::r#fs::x() }",
        "fn f() { std::net::x() }",
    ] {
        assert!(reaches(code).is_some(), "{code}");
    }
    assert_eq!(reaches("extern crate alloc; fn process(env: u8) { process(env); } // std::fs"), None);
}

/// None of these panics on the values that are tried first.
const DEEPER: &str = r#"pub struct Order { pub count: u32, pub price: u32 }
pub fn total(order: &Order) -> u32 { if order.count == 77 { order.price - 500 } else { 0 } }
pub fn sum(items: &[u8]) -> u8 { if items.len() < 5 { return 0; } let mut all = 0; for i in items { all += i; } all }
pub fn below(a: i32) -> i32 { if a < -1000 && a > -5000 { [0][1 + (a & 0) as usize] } else { a } }
pub fn name(s: &str) -> char { if s.len() > 3 { s.chars().nth(9).unwrap() } else { 'a' } }
pub fn both(a: Option<u16>, b: [u16; 2]) -> u16 { match a { Some(n) if n > 40 => n - b[0] - b[1], _ => 0 } }
pub fn stuck(a: u64) -> u64 { if a == 7 || a < 90 { return 0; } if a < 100 { loop {} } if a > 200 && a < 300 { a - 300 } else { 0 } }
pub fn vast(v: &mut Vec<u8>) { if v.len() > 6 { v[6] = 1; v.remove(7); } }
pub fn wide(a: u128) -> u8 { if a > u64::MAX as u128 && a < u128::MAX - 5 { [0][1 + (a & 0) as usize] } else { 0 } }
pub fn fine(a: u8, b: u8) -> u8 { a / 2 + b / 2 }
"#;

#[test]
fn a_random_input_that_panics_is_made_small() {
    let files: Vec<(String, Text)> = vec![("file.rs".to_string(), text(DEEPER))];
    let all = functions(&files[0].1);
    let wanted: Vec<_> = all.iter().enumerate().map(|(key, f)| (key, "file.rs", f)).collect();
    let (mut found, note) = find(&one_file("/x", ""), &files, &wanted);
    assert_eq!(note, "");
    found.sort_by_key(|(key, _)| *key);
    let shown: Vec<_> = found.iter().map(|(key, e)| (all[*key].name.as_str(), e.call.as_str(), e.line)).collect();
    // How far `sum` and `vast` get depends on the time, so only their line is certain.
    let small = [
        ("total", "total(&Order { count: 77, price: 0 })", 2),
        ("below", "below(-1001)", 4),
        ("name", "name(\"aaaa\")", 5),
        ("both", "both(Some(41), [42, 0])", 6),
        ("stuck", "stuck(201)", 7),
        // Beyond 64 bits, which one number of the tape can't reach.
        ("wide", "wide(18446744073709551616)", 9),
    ];
    for each in small {
        assert!(shown.contains(&each), "{each:?} in {shown:#?}");
    }
    let lines: Vec<_> = shown.iter().map(|(name, _, line)| (*name, *line)).collect();
    assert_eq!(lines, [("total", 2), ("sum", 3), ("below", 4), ("name", 5), ("both", 6), ("stuck", 7), ("vast", 8), ("wide", 9)]);
}

#[test]
fn random_inputs_work_without_std_and_in_every_edition() {
    const CODE: &str =
        "#![no_std]\n#![deny(warnings)]\npub fn less(a: &[i64], b: f32, c: char) -> i64 { if a.len() == 6 && b < 5.0 && c != 'b' { a[6] } else { 0 } }\n";
    for edition in ["2015", "2018", "2021", "2024"] {
        let mut of = one_file("/x", "");
        of.edition = edition.to_string();
        let files: Vec<(String, Text)> = vec![("file.rs".to_string(), text(CODE))];
        let all = functions(&files[0].1);
        let (found, note) = find(&of, &files, &[(0, "file.rs", &all[0])]);
        assert_eq!((note.as_str(), found.len()), ("", 1), "{edition}");
        assert_eq!(found[0].1.call, "less(&[0, 0, 0, 0, 0, 0], 0.0, 'a')", "{edition}");
    }
}

const RULES: &str = r#"pub struct Tank { pub level: u32, pub limit: u32 }
//@ ensures result <= limit
pub fn capped(value: u8, limit: u8) -> u8 { if value > limit && value != 200 { limit } else { value } }
//@ ensures new(tank).level + amount == old(tank).level
pub fn drain(tank: &mut Tank, amount: u32) { tank.level = tank.level.saturating_sub(amount); }
//@ ensures forall|i| i < items.len() ==> items[i] <= result
pub fn largest(items: &[u8]) -> u8 { items.first().copied().unwrap_or(0) }
//@ ensures exists|i| i < items.len() && items[i] == result
pub fn some(items: &[u8]) -> u8 { items.first().copied().unwrap_or(0) }
//@ ensures result == a + b
pub fn sum(a: u32, b: u32) -> u32 { a + b }
//@ ensures result ==> !(a < 0) && a / 10 != 7
pub fn whole(a: u64) -> bool { a != 3 }
//@ ensures new(v).len() == old(v).len() + 1 && result == (a < -1000)
pub fn put(v: &mut Vec<i32>, a: i32) -> bool { v.push(a); a < -1000 }
"#;

#[test]
fn a_rule_is_tested_on_calls_that_return() {
    let files: Vec<(String, Text)> = vec![("file.rs".to_string(), text(RULES))];
    let all = functions(&files[0].1);
    let (rules, wrong) = read(&files[0].1, &all, &structs([files[0].1.as_slice()]));
    assert_eq!(wrong, []);
    let wanted: Vec<_> = all.iter().enumerate().map(|(key, f)| (key, "file.rs", f, rules[key][0].test.as_str())).collect();
    let (mut found, note) = test_rules(&one_file("/x", ""), &files, &wanted);
    assert_eq!(note, "");
    found.sort_by_key(|(key, _)| *key);
    let broken: Vec<_> = found.iter().filter_map(|(key, t)| Some((all[*key].name.as_str(), t.broken.as_deref()?))).collect();
    let expected =
        [("capped", "capped(200, 0)"), ("drain", "drain(&mut Tank { level: 0, limit: 0 }, 1)"), ("largest", "largest(&[0, 1])"), ("whole", "whole(70)")];
    assert_eq!(broken, expected);
    // An `exists` that finds nothing among the first numbers settles nothing, and a call that panics says nothing.
    let held: Vec<_> = found.iter().filter(|(_, t)| t.held.is_some_and(|n| n > 100)).map(|(key, _)| all[*key].name.as_str()).collect();
    assert_eq!(held, ["some", "sum", "put"]);
}
