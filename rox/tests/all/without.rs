//! What is left out with a crate that Rattle can't read. What stays must mean what it meant.

use rox::source::{Text, functions, string, text};
use rox::without::{Lost, without};

const SERDE: &str =
    "pub trait Serialize { fn serialize(&self); } pub trait Shout { fn len(&self) -> usize; fn shout(&self); } pub struct Value; pub fn load() -> Value {} ";

/// The text without what is cut, and the names of the functions that are only set aside. None if we stop.
fn left_of(code: &str, before: Lost, name: &str, source: &str) -> Option<(String, Vec<String>)> {
    let mut made: Text = text(code);
    let missing = [(name.to_string(), vec![text(source)])];
    let found = without(&[("lib.rs", &made)], &missing, &[], before).ok()?;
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
    let before = Lost { names: ["gone".to_string()].into(), methods: ["odd".to_string()].into(), ..Lost::default() };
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
        "impl std::fmt::Display for u8 { fn a(x: serde::Value) {} }",
    ] {
        assert_eq!(left_of(code, Lost::default(), "serde", SERDE), None, "{code}");
    }
}

/// What is left of a file once we leave out the item at `§`, then ` -name` for each function that is set aside. None if Rox stops.
fn left(text: &str) -> Option<String> {
    let at = text.chars().position(|c| c == '§').unwrap();
    let mut made: Vec<char> = text.chars().filter(|c| *c != '§').collect();
    let found = without(&[("lib.rs", &made)], &[], &[("lib.rs".to_string(), at)], Lost::default()).ok()?;
    let whole: Vec<char> = made.clone();
    for (start, end) in found.cuts.iter().flat_map(|(_, cuts)| cuts) {
        made[*start..*end].fill(' ');
    }
    let aside: String =
        found.asides.iter().map(|(_, at)| format!(" -{}", whole[*at..].iter().take_while(|c| c.is_alphanumeric()).collect::<String>())).collect();
    Some(made.iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ") + &aside)
}

#[test]
fn a_refused_item_goes_with_what_needs_it() {
    // An impl takes its type along, since a call on that could now mean something else.
    let code = "struct W(u8); struct K; impl Deref for W { type Target = §str; } struct Has { w: W } fn makes() -> Has { loop {} } fn uses() { makes(); } impl K { fn fine(&self) {} }";
    assert_eq!(left(code).unwrap(), "struct K; fn uses() { makes(); } impl K { fn fine(&self) {} } -uses");
    // An impl for a built-in type takes the crate's own trait along, with all that calls its methods.
    let code = "trait Kebab { type O; fn kebab(&self) -> Self::O; } impl Kebab for str { type O = String; fn kebab(&self) -> §Self::O { loop {} } } fn a() { \"\".kebab(); } fn kebab() {} fn b() { kebab() }";
    assert_eq!(left(code).unwrap(), "fn a() { \"\".kebab(); } fn kebab() {} fn b() { kebab() } -a");
    // One header, one constant, and one method.
    assert_eq!(left("fn a(x: §str) {} fn b() { a() } fn c() {}").unwrap(), "fn b() { a() } fn c() {} -b");
    assert_eq!(left("const A: u8 = §1; const B: u8 = A; fn c() -> u8 { 2 }").unwrap(), "fn c() -> u8 { 2 }");
    assert_eq!(left("struct S; impl S { fn a(x: §str) {} fn b() { S::a() } fn c() {} }").unwrap(), "struct S; impl S { fn b() { S::a() } fn c() {} } -b");
    // `From` is no exception when its types stay.
    assert_eq!(
        left("struct A; struct B; impl From<A> for B { fn from(a: §A) -> B { B } } fn f(a: A) { g(a.into()) } fn h() {}").unwrap(),
        "struct A; fn f(a: A) { g(a.into()) } fn h() {}"
    );
}

/// A crate can pass on a type of `std`, and then a missing one still says that it is no trait.
#[test]
fn what_a_missing_crate_passes_on() {
    let of = |source: &str| left_of("use low::Span; fn f(s: Span) {} fn g() {}", Lost::default(), "low", source).map(|found| found.0);
    assert_eq!(of("pub use std::time::{Instant, Span};").unwrap(), "fn g() {}");
    for source in ["use std::time::Span;", "pub use std::io::Span;", "pub use other::Span;", "pub use std::time::*;"] {
        assert_eq!(of(source), None, "{source}");
    }
}

#[test]
fn a_default_body_is_set_aside() {
    let code = "const W: u8 = §1; trait T { fn a(&self) -> u8 { W } fn b(&self); } fn f(t: impl T) { t.a() }";
    assert_eq!(left(code).unwrap(), "trait T { fn a(&self) -> u8 { W } fn b(&self); } fn f(t: impl T) { t.a() } -a");
    let code = "struct W(§str); trait T { fn a(&self) -> &W { loop {} } } fn f(t: impl T) {} fn g() {}";
    assert_eq!(left(code).unwrap(), "fn g() {}");
}

/// Only a call of the method could mean something else, so the type stays.
#[test]
fn a_lost_way_to_make_or_walk_a_type() {
    let of = |what: &str, method: &str| {
        left(&format!("struct W(§str); struct K; impl {what} for K {{ type O = W; }} fn f(k: K) {{ k.{method}() }} fn g(k: K) {{}}"))
    };
    for (what, method) in [("IntoIterator", "into_iter"), ("Extend<u8>", "extend"), ("Default", "default"), ("core::iter::FromIterator<u8>", "from_iter")] {
        assert_eq!(of(what, method).unwrap(), format!("struct K; fn f(k: K) {{ k.{method}() }} fn g(k: K) {{}} -f"), "{what}");
    }
    // A bare number would turn into what is left, and a missing `clone` or `deref` finds one of another type.
    for what in ["Extend<i32>", "Clone", "Deref", "Iterator"] {
        assert_eq!(of(what, "x").unwrap(), "", "{what}");
    }
}

/// The impl comes first, and its trait goes too. So nothing can mean something else, and the type stays.
#[test]
fn an_impl_before_its_lost_trait() {
    let code = "struct K; impl T for K { fn a(&self) -> W { loop {} } fn b(&self) {} } fn f(k: K) { k.b() } fn g(k: K) {} trait T { fn a(&self) -> W; fn b(&self); } struct W(§str);";
    assert_eq!(left(code).unwrap(), "struct K; fn f(k: K) { k.b() } fn g(k: K) {} -f");
}

/// A macro that writes only impls goes with their types. Any other could have written something that stays in use.
#[test]
fn a_macro_for_a_lost_type() {
    let of = |body: &str| left(&format!("struct W(§str); macro_rules! all {{ ($($t:ty),*) => {{ $({body})* }}; }} all!(u8, u16); fn f() {{}}"));
    let gone = of("impl Index<$t> for W { fn index(&self) {} } impl<T> From<T> for &W where T: Copy {}").unwrap();
    assert!(gone.ends_with("}; } fn f() {}"), "{gone}");
    for body in ["impl From<W> for $t {}", "impl A for W {} impl A for $t {}", "impl A for W {} struct More;", "impl W { fn a() {} }", "const A: W = 1;"] {
        assert_eq!(of(body), None, "{body}");
    }
}

/// A comparison without its impl has no meaning, so the types can stay. A method of that name could find another impl.
#[test]
fn a_refused_comparison() {
    let rest = "fn f(a: B, b: [u8; 1]) -> bool { a == b[..] } fn g(a: B) { a.eq(&a) } fn h(a: B) { a.lt(&a) }";
    let of = |header: &str, more: &str| left(&format!("struct B; {more} {header} {{ fn eq(&self, other: §&[u8]) -> bool {{ true }} }} {rest}"));
    for header in ["impl PartialEq<[u8]> for B", "impl PartialEq<B> for [u8]", "impl core::cmp::PartialEq<B> for str", "impl PartialEq<Vec<u8>> for B"] {
        assert_eq!(of(header, "").unwrap(), format!("struct B; {rest} -g"), "{header}");
    }
    // These arguments can turn into another type, and another trait can have that name.
    for header in
        ["impl PartialEq<&[u8]> for B", "impl PartialEq<Box<u8>> for B", "impl<T> PartialEq<T> for B", "impl PartialEq<Alias> for B", "impl PartialEq for B"]
    {
        assert!(!of(header, "").is_some_and(|left| left.contains("struct B")), "{header}");
    }
    assert!(!of("impl PartialEq<[u8]> for B", "trait PartialEq<T: ?Sized> { fn eq(&self, other: &T) -> bool; }").is_some_and(|left| left.contains("struct B")));
}

#[test]
fn a_name_that_std_lacks() {
    let code = "use std::process::{§Command, Stdio}; fn a() { Command::new() } fn b(s: Stdio) {} fn c() {}";
    assert_eq!(left(code).unwrap(), "use std::process::{ Stdio}; fn a() { Command::new() } fn b(s: Stdio) {} fn c() {} -a");
    // A `*` from `core::arch` brings in only names that begin in a few ways, and none of a trait.
    let code = "use std::arch::x86_64::§*; fn a() { _mm_pause() } fn b(v: __m128i) {} fn c() {}";
    assert_eq!(left(code).unwrap(), "fn a() { _mm_pause() } fn c() {} -a");
    // These could be traits, or more than one name.
    for code in ["use std::process::§Termination; fn c() {}", "use std::io::§Seek; fn c() {}", "use std::process::§*; fn c() {}"] {
        assert_eq!(left(code).unwrap(), code.replace('§', ""));
    }
}

#[test]
fn rox_stops_where_a_refused_item_could_be_missed() {
    let of = |before: &str| left(&format!("{before} trait T {{ fn m(&self); }} impl T for str {{ fn m(§&self) {{ x }} }}"));
    assert_eq!(of("").unwrap(), "");
    assert_eq!(of("mod own; pub use own::T;").unwrap(), "mod own;");
    // Another trait may have the same name, and a macro may write anything.
    for before in ["use other::T;", "use std::fmt::*;", "use crate::x::Y as T;", "mod x { trait T {} }"] {
        assert_eq!(of(before), None, "{before}");
    }
    assert_eq!(left("impl std::fmt::Display for str { fn fmt(§&self) { x } }"), None);
    assert_eq!(left("make!(§a);"), None);
}

/// A call that stays would find another method of that name.
#[test]
fn a_lost_trait_takes_its_methods_along() {
    let code = "const N: u8 = §1; trait T { const M: u8 = N; fn m(&self) {} } impl T for u8 {} trait U { fn m(&self) {} } impl U for u8 {} fn f() { 1u8.m() }";
    assert_eq!(left(code).unwrap(), "trait U { fn m(&self) {} } impl U for u8 {} fn f() { 1u8.m() } -f");
}

/// The functions that are set aside or cut, in a crate of two files that lacks `serde`.
fn lost_in(one: &str, other: &str) -> Vec<String> {
    let files = [("one.rs", text(one)), ("other.rs", text(other))];
    let refs: Vec<(&str, &[char])> = files.iter().map(|(name, code)| (*name, code.as_slice())).collect();
    let found = without(&refs, &[("serde".to_string(), vec![text(SERDE)])], &[], Lost::default()).unwrap();
    let mut names = vec![];
    for ((name, code), (_, cuts)) in files.iter().zip(&found.cuts) {
        let is_lost = |at: usize| found.asides.contains(&(name.to_string(), at)) || cuts.iter().any(|(start, end)| (*start..*end).contains(&at));
        names.extend(functions(code).into_iter().filter(|f| is_lost(f.name_at)).map(|f| f.name));
    }
    names
}

/// `error` from a logging crate has nothing to do with `std::error`, and only files that import a trait can call its methods.
#[test]
fn a_private_import_is_lost_only_in_its_file() {
    let other = "fn a(v: Value) {} fn b(x: &[u8]) -> usize { x.len() } fn c() { std::load::x() }";
    assert_eq!(lost_in("use serde::{Value, Shout, load}; fn f() { load() }", other), ["f"]);
    // Each of these can bring it here after all.
    assert_eq!(lost_in("mod one; pub use serde::{Value, Shout, load};", other), ["a", "b"]);
    assert_eq!(lost_in("mod one; use serde::{Value, Shout};", &format!("use super::*; {other}")), ["a", "b"]);
    assert_eq!(lost_in("mod one; use serde::Value;", &format!("use crate::one::Value; {other}")), ["a"]);
    assert_eq!(lost_in("mod one; use serde::Value;", "fn a(v: super::Value) {} fn b(v: one::Value) {}"), ["a", "b"]);
}

/// `B::new` can't mean the `new` of `A`, unless `B` is another name for it. A method call doesn't say.
#[test]
fn a_lost_method_belongs_to_its_type() {
    let one = "struct A; struct B; impl A { fn new(v: serde::Value) {} } impl B { fn new() {} fn own() { Self::new() } } trait T { fn t() { Self::new() } }";
    assert_eq!(lost_in(one, "fn f() { A::new() } fn g() { B::new() } fn h(b: B) { b.new() }"), ["A::new", "T::t", "f", "h"]);
    assert_eq!(lost_in(one, "type C = A; use one::B as D; fn f() { C::new() } fn g() { D::new() }"), ["A::new", "T::t", "f", "g"]);
}

/// Only what is in braces is a name. The rest is a message.
#[test]
fn names_in_a_format_string() {
    let code = |text: &str| format!("use serde::load; fn f(v: u8) {{ format!(\"{text}\") }}");
    for text in ["load of {v}", "{v:?} load", "{{v}} load"] {
        assert_eq!(asides(&code(text)), [""; 0], "{text}");
    }
    for text in ["{load}", "{v} {load:?}", "{v:load$}", "{v:>1$.load$}"] {
        assert_eq!(asides(&code(text)), ["f"], "{text}");
    }
}

#[test]
fn the_word_that_made_a_function_go() {
    let code = text("fn g() { serde::load(); } struct A(serde::Value); fn free() {} fn f() { let a = A; }");
    let found = without(&[("lib.rs", &code)], &[("serde".to_string(), vec![text(SERDE)])], &[], Lost::default()).unwrap();
    assert_eq!(found.words.into_values().collect::<Vec<_>>(), ["serde", "A"]);
}

/// A name that `low` lost is another `new` than ours, unless a path or a `use` leads there.
#[test]
fn a_name_that_another_crate_lost_needs_a_path() {
    let gone = |code: &str| {
        let before = Lost { outside: [("low".to_string(), ["new".to_string(), "Gone".to_string()].into())].into(), ..Lost::default() };
        left_of(code, before, "none", "").unwrap().1
    };
    assert_eq!(
        gone("struct A; impl A { fn new() {} } fn new() {} fn f() { new(); A::new() } fn g() { low::fine() } fn h() { low::new() } fn i() { low::a::new() }"),
        ["h", "i"]
    );
    for lead in [
        "use low::part;",
        "use low::a::part;",
        "use low::a::part::{self, b};",
        "use low::a as part;",
        "use low::a; use a::b as part;",
        "extern crate low as part;",
    ] {
        assert_eq!(gone(&format!("{lead} fn f() {{ part::new() }} fn g() {{ part::fine() }}")), ["f"], "{lead}");
    }
    assert_eq!(gone("use low::*; fn f() { new() } fn g() {}"), ["f"]);
    assert_eq!(gone("fn f() { use low::{fine, Gone}; Gone } fn g() { use low::{fine}; fine() }"), ["f"]);
    assert_eq!(gone("use low::Gone as Other; fn f() { let x = Other; }"), ["f"]);
}

/// Whatever needs an impl of a trait without methods has no meaning when it is gone. So its type can stay.
#[test]
fn an_impl_of_a_trait_with_only_constants() {
    let of = |header: &str, more: &str| {
        left(&format!("trait Zero {{ const ZERO: Self; }} struct B; {more} {header} {{ const ZERO: Self = §; }} fn f(b: B) {{}}")).unwrap_or_default()
    };
    assert_eq!(of("impl Zero for B", ""), "trait Zero { const ZERO: Self; } struct B; fn f(b: B) {}");
    assert!(of("impl<T: Zero> Zero for Wrapping<T>", "").contains("fn f(b: B)"));
    // Another impl can turn on it, and a bare number could become another type.
    assert!(!of("impl Zero for B", "trait Loud { fn len(&self); } impl<T: Zero> Loud for T { fn len(&self) {} }").contains("struct B"));
    assert!(!of("impl Zero for Wrapping<i32>", "fn g(w: Wrapping<u8>) {}").contains("fn g"));
    assert!(of("impl Zero for Wrapping<u8>", "fn g(w: Wrapping<u8>) {}").contains("fn g"));
    assert!(!of("impl Zero for B", "trait Zero { const ZERO: Self; fn len(&self); }").contains("struct B"));
}
