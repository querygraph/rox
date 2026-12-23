//! Inputs that make a function panic, found with the real rustc and without Rattle.

use crate::one_file;
use rox::examples::{find, outside};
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
