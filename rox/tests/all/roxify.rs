use rox::report::Place;
use rox::roxify::{checked, is_open, lenient, only_impls, removable, with_records};
use rox::source::{string, text};

fn twin(code: &str) -> String {
    string(&checked(&text(code), &[]).0)
}

#[test]
fn unchecked_operations() {
    for (from, to) in [
        ("unsafe { a.get_unchecked(i + 1) }", "unsafe { a.get(i + 1).unwrap() }"),
        ("*a.get_unchecked_mut(b.get_unchecked(0).c)", "*a.get_mut(b.get(0).unwrap().c).unwrap()"),
        ("x.unwrap_unchecked()", "x.unwrap()"),
        ("core::hint::unreachable_unchecked()", "unreachable!()"),
        ("std::str::from_utf8_unchecked(&b[..n])", "std::str::from_utf8(&b[..n]).unwrap()"),
        ("NonNull::new_unchecked(p)", "NonNull::new(p).unwrap()"),
        // These have no checked twin, or aren't calls of what we know.
        ("Pin::new_unchecked(p)", "Pin::new_unchecked(p)"),
        ("use core::hint::unreachable_unchecked;", "use core::hint::unreachable_unchecked;"),
        ("fn unreachable_unchecked() {}", "fn unreachable_unchecked() {}"),
        ("\"a.get_unchecked(1)\" // a.get_unchecked(1)", "\"a.get_unchecked(1)\" // a.get_unchecked(1)"),
    ] {
        assert_eq!(twin(from), to);
    }
    assert_eq!(checked(&text("a\n.get_unchecked(1);\nb.get_unchecked(2)"), &[]).1, [2, 3]);
}

/// A crate's own `get_unchecked` can mean anything, so it stays.
#[test]
fn a_function_of_its_own() {
    let code = "a.get_unchecked(1)";
    assert_eq!(string(&checked(&text(code), &["get_unchecked".to_string()]).0), code);
}

#[test]
fn licences() {
    for open in ["MIT", "MIT OR Apache-2.0", "MIT/Apache-2.0", "(MIT OR Apache-2.0) AND Unicode-3.0", "Apache-2.0 WITH LLVM-exception", "GPL-3.0 OR MIT"] {
        assert!(is_open(open), "{open}");
    }
    for closed in ["", "LicenseRef-Mine", "MIT AND LicenseRef-Mine"] {
        assert!(!is_open(closed), "{closed}");
    }
}

#[test]
fn warnings_stay_quiet() {
    assert_eq!(
        string(&lenient(&text("#![deny(warnings)]\nfn a() {}"), true)).split_whitespace().collect::<Vec<_>>().join(" "),
        "#![allow(warnings)] fn a() {}"
    );
    assert_eq!(string(&lenient(&text("#![crate_name = \"a\"]\nfn a() {}"), false)).trim(), "fn a() {}");
    assert_eq!(string(&lenient(&text("#![no_std]"), false)), "#![no_std]");
}

/// What goes for a problem at a line.
fn gone(code: &str, line: usize, message: &str) -> Option<String> {
    let place = Place { file: "lib.rs".into(), line, message: message.into() };
    removable(&text(code), &place, &["list".to_string()]).map(|(part, _)| string(&text(code)[part]).trim().to_string())
}

#[test]
fn the_least_that_can_go() {
    let code = "use a::{b};\nconst N: S = S { a: 1 };\nstruct S<const M: usize> { a: u8 }\nimpl S {\n    fn one() {}\n    /// Two.\n    #[inline]\n    fn two() {}\n}\nimpl for_trait::T for S {\n    fn a() {}\n    fn b() {}\n}\nlist!(a, b);\nmod inner {\n    impl T for u8 {}\n}\nfn free() {}\nstruct Last;\n";
    let two = "/// Two.\n    #[inline]\n    fn two() {}";
    assert_eq!(gone(code, 8, "x").as_deref(), Some(two));
    assert_eq!(gone(code, 7, "x").as_deref(), Some(two)); // an attribute's line
    assert_eq!(gone(code, 12, "delete this override: it is final").as_deref(), Some("fn b() {}"));
    assert_eq!(gone(code, 12, "x").as_deref(), Some("impl for_trait::T for S {\n    fn a() {}\n    fn b() {}\n}"));
    assert_eq!(gone(code, 14, "x").as_deref(), Some("list!(a, b);"));
    assert_eq!(gone(code, 16, "x").as_deref(), Some("impl T for u8 {}"));
    assert_eq!(gone(code, 18, "x").as_deref(), Some("fn free() {}"));
    for line in [1, 2, 3, 19, 40] {
        assert_eq!(gone(code, line, "x"), None, "{line}");
    }
}

/// Without a `Drop`, a value would quietly stop doing what it does at its end. Without `!Send`, threads could share it.
#[test]
fn what_never_goes() {
    for code in [
        "impl Drop for S { fn drop(&mut self) {} }",
        "impl !Send for S {}",
        "dropping!(S);",
        "list!(pub struct A);",
        "unsafe impl<T> Drop for S<T> { fn drop(&mut self) {} }",
    ] {
        assert_eq!(gone(code, 1, "x"), None, "{code}");
    }
}

/// `serde` writes most of what it exports with `crate_root!()`. A copy without that call builds, and is of no use to anybody.
#[test]
fn a_macro_that_may_go_writes_only_impls() {
    let code = "macro_rules! ours { ($t:ty) => { impl Index<$t> for S { fn index(&self) -> &u8 { panic!() } } } }
        macro_rules! dropping { ($t:ty) => { impl Drop for $t {} } }
        macro_rules! crate_root { () => { mod a; pub use a::*; impl T for u8 {} } }
        macro_rules! through { ($t:ty) => { impl T for $t {} crate_root!(); } }
        macro_rules! nothing { () => { fn f() {} } }
        macro_rules! twice { () => { impl T for u8 {} } }
        macro_rules! pick { ($v:ident) => { $v.get() } }
        macro_rules! with { ($t:ty) => { impl T for $t { fn f(v: V) -> u8 { pick!(v) } } } }";
    let files = [code, "macro_rules! twice { () => { pub struct A; } }"].map(|code| rox::source::tokens(&text(code)));
    // `with` calls a macro, but one that writes no item.
    assert_eq!(only_impls(&files), ["ours", "with"]);
}

#[test]
fn a_package_of_the_copy_keeps_its_records() {
    let made = with_records("[package]\nname = \"a\"\ninclude = [\n    \"src/**\",\n]\n[features]\nincluded = [\"b\"]\n");
    let read: toml::Table = made.parse().unwrap();
    assert_eq!(read["package"]["include"].to_string(), "[\"/ROXIFIED.md\", \"/roxified.json\", \"src/**\"]");
    assert_eq!(read["features"]["included"].to_string(), "[\"b\"]");
    assert_eq!(with_records(&made), made);
    assert_eq!(with_records("[package]\nname = \"a\"\n"), "[package]\nname = \"a\"\n");
}
