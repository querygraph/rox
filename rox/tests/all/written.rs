//! What a glob brings, and what a macro's call holds.

use crate::without::{SERDE, left_of};
use rox::source::text;
use rox::without::Lost;
use rox::written::brought;

#[test]
fn all_that_a_glob_could_bring() {
    let names = |code: &str| brought(&[("a".to_string(), text(code))]).map(|names| names.into_iter().collect::<Vec<_>>().join(" "));
    let of = |code: &str| names(code).unwrap();
    assert_eq!(of("pub struct A { len: u8 } enum B { C } pub fn d(e: u8) { fn f() {} } pub static mut G: u8 = 0; pub const fn h() {}"), "A B G d h");
    // A method needs a value or a type, and those are lost by name.
    assert_eq!(of("impl A { pub fn len(&self) {} } pub trait T { fn get(&self); const N: u8; } mod m { pub type I = u8; }"), "I T m");
    assert_eq!(of("pub use std::fmt::Debug; use std::fmt::Display; pub(crate) use a::{B, c as D};"), "B D Debug");
    // Any word of a macro's call can become a name, and so can one in the macro.
    assert_eq!(of("macro_rules! make { ($a:ident) => { pub struct $a; pub struct Fixed; impl $a { fn len() {} } } } make!(Made, u8);"), "Fixed Made make");
    assert_eq!(of("#[proc_macro_derive(Loud, attributes(x))] pub fn loud(i: T) -> T {}"), "Loud loud");
    for code in ["paste! { struct [<A B>]; }", "paste::paste! { }", "include!(\"a.rs\");", "pub use std::io::*;", "pub use self::Kind::*;"] {
        assert_eq!(names(code), None, "{code}");
    }
}

fn left(code: &str) -> Option<(String, Vec<String>)> {
    left_of(code, Lost::default(), "serde", SERDE)
}

#[test]
fn a_glob_of_a_missing_crate() {
    let (made, asides) = left("use serde::*; fn f() { load() } fn g(x: &[u8]) { x.len(); } fn h(x: &[u8]) { x.first(); } struct A(Value);").unwrap();
    assert_eq!(made, "fn f() { load() } fn g(x: &[u8]) { x.len(); } fn h(x: &[u8]) { x.first(); }");
    assert_eq!(asides, ["f", "g"]);
    let code = "use serde::*; fn f() {}";
    assert_eq!(left_of(code, Lost::default(), "serde", "paste! { struct [<A B>]; }"), None);
}

#[test]
fn a_macro_that_only_wraps_items() {
    let wrap = "macro_rules! unix { ($($item:item)*) => { $( #[cfg(unix)] #[doc(cfg(unix))] $item )* } }";
    let (made, asides) = left(&format!("{wrap} unix! {{ use serde::Value; /// a\n fn f(v: Value) {{}} fn g() {{ serde::load() }} fn h() {{}} }}")).unwrap();
    assert_eq!(made, format!("{wrap} unix! {{ fn g() {{ serde::load() }} fn h() {{}} }}"));
    assert_eq!(asides, ["g"]);
    let feature = "macro_rules! only { (#![$meta:meta] $($item:item)*) => { $( #[cfg($meta)] $item )* }; }";
    assert_eq!(
        left(&format!("{feature} only! {{ #![any(a, b)] fn f(v: serde::Value) {{}} fn h() {{}} }}")).unwrap().0,
        format!("{feature} only! {{ #![any(a, b)] fn h() {{}} }}")
    );
    let off = "macro_rules! off { ($($item:item)*) => { $( )* } }";
    assert!(left(&format!("{off} off! {{ fn f(v: serde::Value) {{}} }}")).is_some());
    // These could write something of their own, so all goes, with that.
    for other in ["($($item:item)*) => { $( $item )* fn more() {} }", "($($item:item)*) => { mod a { $( $item )* } }"] {
        let found = left(&format!("macro_rules! odd {{ {other} }} odd! {{ fn f(v: serde::Value) {{}} fn h() {{}} }} fn g() {{ h() }}")).unwrap();
        assert!(!found.0.contains("odd!") && found.1 == ["g"], "{other}: {found:?}");
    }
    // This one can't, whatever it gets.
    let same = left("macro_rules! same { ($($item:tt)*) => { $( $item )* } } same! { fn f(v: serde::Value) {} fn h() {} } fn g() { h() }").unwrap();
    assert!(same.0.contains("same! { fn h() {} }") && same.1.is_empty(), "{same:?}");
}

#[test]
fn a_check_that_does_nothing_when_code_runs() {
    let code = "pub struct DetectDrop<T>(T); impl<T: Drop> Index<usize> for DetectDrop<T> { fn index(&self, _: usize) { serde::load() } type A = serde::Value; } fn f(a: DetectDrop<u8>) {}";
    assert_eq!(left(code).unwrap().0, "pub struct DetectDrop<T>(T); fn f(a: DetectDrop<u8>) {}");
    assert!(!left(&code.replace("DetectDrop", "Other")).unwrap().0.contains("Other"));
}

/// `pin_project!` writes the type that it is given, others by the names that it is told, and `project`.
#[test]
fn a_projected_type_can_go() {
    let code = |of: &str| {
        format!(
            "pin_project! {{ #[project = Seen] #[derive(Debug)] pub struct A<T> {{ #[pin] a: T, b: {of} }} }} impl<T> A<T> {{ fn poll(self) {{ self.project() }} }} fn f(a: A<u8>) {{}} fn g() {{ Seen }} fn h() {{}} fn i(b: B) {{ b.project() }}"
        )
    };
    let (made, asides) = left(&code("serde::Value")).unwrap();
    assert_eq!((made.as_str(), asides), ("fn g() { Seen } fn h() {} fn i(b: B) { b.project() }", vec!["g".to_string(), "i".to_string()]));
    assert_eq!(left(&code("u8")).unwrap(), (code("u8"), vec![]));
    assert_eq!(left(&code("serde::Value").replace("pin_project!", "other!")), None);
}

#[test]
fn a_macro_that_wraps_one_item() {
    let doc = "macro_rules! doc { ($it:item) => { #[doc = \"a\"] $it }; }";
    assert_eq!(left(&format!("{doc} doc! {{ macro_rules! pick {{ () => {{ serde::load() }} }} }} fn f() {{ pick!() }} fn g() {{}}")).unwrap().1, ["f"]);
}

/// Rox loses what a macro writes with a lost type, if the macro's rules show what that is.
#[test]
fn what_a_macro_writes_can_go() {
    let code = |body: &str, call: &str| {
        format!(
            "struct A(serde::Value); struct B; macro_rules! m {{ ($n:ident, $t:ty) => {{ {body} }}; }} m!({call}); fn f() {{ make() }} fn g(b: B) {{ b.go() }} fn h() {{}}"
        )
    };
    let asides = |body: &str, call: &str| left(&code(body, call)).map(|found| found.1);
    assert_eq!(asides("fn $n(a: $t) {}", "make, A").unwrap(), ["f"]);
    assert_eq!(asides("fn make(a: $t) { let x = 1; other!(x) }", "n, A").unwrap(), ["f"]);
    // `B` stays, but not with what the macro gave it.
    assert_eq!(asides("impl B { fn go(&self) {} }", "n, A").unwrap(), ["g"]);
    // It could write or bring in any name, or be for a type that stays.
    for body in ["other!($n);", "use $t::*;", "extern crate a;"] {
        assert_eq!(asides(body, "n, A"), None, "{body}");
    }
    // Only a value of the lost type could have found this one.
    assert!(asides("impl From<A> for $t {}", "n, u8").unwrap().is_empty());
}

/// Like the readers of numbers in tokio.
#[test]
fn a_macro_that_calls_itself_and_projects() {
    let rules = "macro_rules! m { ($n:ident) => { m!($n, serde::Value::<u8, u8>); }; ($n:ident, $t:ty) => { pin_project! { pub struct $n { a: $t } } impl $n { fn new() {} fn poll() {} } }; }";
    let (made, asides) =
        left(&format!("{rules} m!(One); fn f(a: One) {{}} m!(Two, u8); fn g() {{ B::new() }} fn h() {{ One::new() }} struct B; impl B {{ fn new() {{}} }}"))
            .unwrap();
    assert_eq!(asides, ["h"], "{made}");
    assert!(!made.contains("fn f") && made.contains("struct B"), "{made}");
}

#[test]
fn a_thread_local_can_go() {
    let after = "fn f() { A.with(|a| {}) } fn g() { B.with(|b| {}) } fn h() { a() }";
    let own = "macro_rules! mine { ($($t:tt)+) => { thread_local! { $($t)+ } } }";
    for call in ["thread_local!", "std::thread_local!", "mine!"] {
        let gone = left(&format!("{own} {call} {{ static A: Vec<serde::Value> = const {{ let x = 1; a() }}; pub static B: u8 = 1; }} {after}"));
        assert_eq!(gone.map(|found| found.1), Some(vec!["f".to_string(), "g".to_string()]), "{call}");
    }
}

#[test]
fn the_first_arguments_say_the_type() {
    let rules = "macro_rules! shown { ($t:path, $($a:ident :: $b:ident),+ $(,)*) => { impl Debug for $t { fn fmt() { $($a::$b)+ } } }; } struct A; struct B;";
    let (_, asides) = left(&format!("use serde::Value; {rules} shown!(A, Value::C, c::D); fn f() {{ A }} fn g() {{ B }}")).unwrap();
    assert_eq!(asides, ["f"]);
    assert_eq!(left(&format!("use serde::Value; {rules} shown!(u8, Value::C, c::D);")), None);
}

/// The call has brackets of its own, and a value with braces in them.
#[test]
fn a_call_with_round_brackets() {
    let rules = "macro_rules! m { ($($t:tt)+) => { ::std::thread_local! { $($t)+ } } }";
    let code = format!("{rules} m!(static A: B = const {{ B {{ c: serde::x(), d: 1, }} }}); struct B {{ c: serde::Value }} fn f() {{ A.with() }} fn g() {{}}");
    assert_eq!(left(&code).unwrap(), (format!("{rules} fn f() {{ A.with() }} fn g() {{}}"), vec!["f".to_string()]));
}

/// Only what a crate passes on counts, and not all that its own dependencies have.
#[test]
fn a_glob_reaches_other_crates() {
    let names = |code: &str| {
        let files = [("a", code), ("b", "pub struct B;"), ("odd", "include!(\"x.rs\");")].map(|(of, code)| (of.to_string(), text(code)));
        brought(&files).map(|names| names.into_iter().collect::<Vec<_>>().join(" "))
    };
    assert_eq!(names("pub struct A; use odd::*; pub use b::C;").unwrap(), "A C");
    assert_eq!(names("mod m { pub struct M; } pub use m::*; pub use b::*;").unwrap(), "B M m");
    for code in ["pub use b as c;", "pub use b::inner;", "pub use {b};"] {
        assert!(names(code).unwrap().contains('B'), "{code}");
    }
    for code in ["pub use odd::*;", "pub use odd;", "pub use renamed::*;"] {
        assert_eq!(names(code), None, "{code}");
    }
}
