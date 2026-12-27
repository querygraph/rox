//! What is left out with a crate that Rattle can't read. What stays must mean what it meant.

use rox::check::foreign;
use rox::source::{Text, functions, string, text};
use rox::without::{Lost, without, without_from};

pub const SERDE: &str =
    "pub trait Serialize { fn serialize(&self); } pub trait Shout { fn len(&self) -> usize; fn shout(&self); } pub struct Value; pub fn load() -> Value {} ";

/// The text without what is cut, and the names of the functions that are only set aside. None if we stop.
pub fn left_of(code: &str, before: Lost, name: &str, source: &str) -> Option<(String, Vec<String>)> {
    let mut made: Text = text(code);
    let missing = [(name.to_string(), vec![(name.to_string(), text(source))])];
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
    // This one only rewrites the body, so who calls `a` can stay. With `impl` in its type, the function needs its body.
    let code = "use tracing::instrument; #[instrument(skip(x))] fn a(x: u8) {} fn b() { a(1) } #[tracing::instrument] fn c() -> impl Iterator { [].iter() }";
    check_with("tracing", "", code, "fn a(x: u8) {} fn b() { a(1) }", &["a"]);
    check_with("other", "", "use other::instrument; #[instrument] fn a() {} fn f() {}", "fn f() {}", &[]);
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
    for code in ["serde::items! { a } fn f() {}", "use serde::Unheard;", "impl std::fmt::Display for u8 { fn a(x: serde::Value) {} }"] {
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
    // One for a built-in type takes all that calls its methods, which could find another.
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
    assert_eq!(of("pub use std::io::Span;").unwrap(), "fn g() {}");
    for source in ["use std::time::Span;", "pub use other::Span;", "pub use std::time::*;"] {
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
    assert_eq!(of("impl A for W {} impl A for $t {}"), None);
    // Only a value of the lost type could have found this one.
    assert!(of("impl From<W> for $t {}").unwrap().ends_with("}; } fn f() {}"));
    assert!(of("impl A for W {} struct More;").unwrap().ends_with("}; } fn f() {}"));
    assert!(of("impl W { fn a() {} }").unwrap().ends_with("}; } fn f() {}"));
    assert!(of("const A: W = 1;").unwrap().ends_with("}; } fn f() {}"));
}

/// A comparison without its impl has no meaning, so the types can stay. A method of that name could find another impl.
#[test]
fn a_refused_comparison() {
    let rest = "fn f(a: B, b: [u8; 1]) -> bool { a == b[..] } fn g(a: B) { a.eq(&a) } fn h(a: B) { a.lt(&a) }";
    let of = |header: &str, more: &str| left(&format!("struct B; {more} {header} {{ fn eq(&self, other: §&[u8]) -> bool {{ true }} }} {rest}"));
    for header in [
        "impl PartialEq<[u8]> for B",
        "impl PartialEq<B> for [u8]",
        "impl core::cmp::PartialEq<B> for str",
        "impl PartialEq<Vec<u8>> for B",
        "impl PartialEq<&[u8]> for B",
    ] {
        assert_eq!(of(header, "").unwrap(), format!("struct B; {rest} -g"), "{header}");
    }
    // These arguments can turn into another type, and another trait can have that name.
    for header in [
        "impl PartialEq<&mut [u8]> for B",
        "impl PartialEq<Box<u8>> for B",
        "impl<T> PartialEq<T> for B",
        "impl PartialEq<Alias> for B",
        "impl PartialEq for B",
    ] {
        assert!(!of(header, "").is_some_and(|left| left.contains("struct B")), "{header}");
    }
    assert!(
        !of("impl PartialEq<[u8]> for B", "trait PartialEq<T: ?Sized> { fn eq(&self, other: &T) -> bool; } impl PartialEq<u8> for B {}")
            .is_some_and(|left| left.contains("struct B"))
    );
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
    // This one could decide what a bare number is, so the trait goes.
    let of = |before: &str| left(&format!("{before} trait T {{ fn m(&self); }} impl T for i32 {{ fn m(§&self) {{ x }} }}"));
    assert_eq!(of("").unwrap(), "");
    assert_eq!(of("mod own; pub use own::T;").unwrap(), "mod own;");
    // The trait here hides one that a `*` brings in, but not in a file that has only the `*`.
    assert_eq!(of("use std::fmt::*;").unwrap(), "use std::fmt::*;");
    // If the crate has two, both go.
    assert_eq!(of("mod x { trait T {} }").unwrap(), "mod x { }");
    // Another trait may have the same name, and a macro may write anything.
    for before in ["use other::T;", "use crate::x::Y as T;"] {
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
    let found = without(&refs, &[("serde".to_string(), vec![("serde".to_string(), text(SERDE))])], &[], Lost::default()).unwrap();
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
    assert_eq!(lost_in("mod one; pub use serde::{Value, Shout, load};", other), ["b"]);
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
    let found = without(&[("lib.rs", &code)], &[("serde".to_string(), vec![("serde".to_string(), text(SERDE))])], &[], Lost::default()).unwrap();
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
    // Another impl can turn on it.
    assert!(!of("impl Zero for B", "trait Loud { fn len(&self); } impl<T: Zero> Loud for T { fn len(&self) {} } impl<T> Loud for &&T {}").contains("struct B"));
    // A bare number could become another type, unless the trait goes too.
    let gone = of("impl Zero for Wrapping<i32>", "fn g(w: Wrapping<u8>) {}");
    assert!(gone.contains("fn g") && !gone.contains("trait Zero"));
    assert!(of("impl Zero for Wrapping<u8>", "fn g(w: Wrapping<u8>) {}").contains("fn g"));
    assert!(!of("impl Zero for B", "trait Zero { const ZERO: Self; fn len(&self); } impl<T> Zero for &T {}").contains("struct B"));
}

/// `#[cfg(test)]` has nothing to do with a lost `test`, and `x.load()` can't be the function.
#[test]
fn words_that_name_something_else() {
    let of = |body: &str| asides(&format!("use serde::load; fn f(x: Vec<u8>) {{ {body} }}"));
    for body in [
        "#[cfg(load)] x()",
        "#[cfg_attr(all(a, load), inline)] x()",
        "#[doc(load)] x()",
        "cfg!(load)",
        "x.load()",
        "x.load",
        "macro_rules! m { ($load:expr) => { $load } }",
    ] {
        assert_eq!(of(body), [""; 0], "{body}");
    }
    for body in ["x(load)", "0..load()", "#[cfg_attr(a, load)] x()", "#[doc = load!()] x()", "x. y(load)"] {
        assert_eq!(of(body), ["f"], "{body}");
    }
}

/// Two modules can each have a `Pipe`. Only a `use`, a path or a macro gets at the one that goes.
#[test]
fn an_item_is_lost_only_where_a_name_leads_to_it() {
    let one = "pub struct Pipe(serde::Value); pub fn take(p: Pipe) {}";
    let lost = |other: &str| lost_in(one, other).into_iter().filter(|name| name != "take").collect::<Vec<_>>();
    assert_eq!(lost("struct Pipe; fn f(p: Pipe) {} fn g(p: super::Pipe) {} fn h(p: super::two::Pipe) {}"), ["g"], "`super` could be any");
    assert_eq!(lost("struct Pipe; fn f(p: crate::two::Pipe) {} fn g(p: two::sub::Pipe) {}"), [""; 0]);
    for lead in ["use crate::one::Pipe;", "use crate::{two::X, one::{Pipe}};", "use crate::one::*;", "use super::*;", "use crate::one::Pipe as Pipe;"] {
        assert_eq!(lost(&format!("{lead} fn f(p: Pipe) {{}}")), ["f"], "{lead}");
    }
    for path in ["one::Pipe", "crate::one::Pipe", "super::one::Pipe", "o::Pipe"] {
        assert_eq!(lost(&format!("use crate::one as o; fn f(p: {path}) {{}}")), ["f"], "{path}");
    }
    // What a macro is given, or has in its body, can come to stand elsewhere.
    assert_eq!(lost("macro_rules! m { ($a:ident) => { $crate::one::$a } } fn f() { m!(Pipe) } fn g() { println!(\"Pipe\", Pipe) }"), ["f"]);
    assert_eq!(lost("use crate::one::Pipe; macro_rules! m { () => { Pipe } } fn f() { m!() } fn g() {}"), ["f"]);
    // Another module passes it on.
    let through = "mod mid { pub use crate::one::Pipe; } fn f(p: crate::mid::Pipe) {} fn g(p: crate::far::Pipe) {}";
    assert_eq!(lost(through), ["f"]);
    assert_eq!(lost("mod mid { pub use crate::one::*; } fn f(p: crate::mid::Pipe) {}"), ["f"]);
}

/// With `use other::*`, a trait of this crate is known only where the file says its name.
#[test]
fn a_star_could_bring_another_trait_of_the_same_name() {
    let stops = |first: &str| {
        let texts = [text("pub trait T { fn m(&self); }"), text(&format!("{first} impl T for str {{ fn m(&self) {{}} fn n(a: serde::Value) {{}} }}"))];
        let files: Vec<(&str, &[char])> = ["lib.rs", "a.rs"].into_iter().zip(texts.iter().map(Vec::as_slice)).collect();
        without(&files, &[("serde".to_string(), vec![("serde".to_string(), text(SERDE))])], &[], Lost::default()).is_err()
    };
    assert!(stops("use std::fmt::*;"));
    assert!(!stops("use std::fmt::*; use crate::{T};"));
    assert!(!stops("use super::*;"));
}

#[test]
fn macros_that_need_no_path() {
    let of = |code: &str| {
        left_of(code, Lost::default(), "guard", "#[macro_export] macro_rules! defer { () => {} } #[macro_export] macro_rules! other { () => {} }").unwrap().1
    };
    assert_eq!(of("#[macro_use(defer)] extern crate guard; fn f() { defer!() } fn g(defer: u8) { defer }"), ["f"]);
    assert_eq!(of("#[macro_use] extern crate guard; fn f() { other!() } fn g() {}"), ["f"]);
}

/// Another crate lost a trait with a `next`. That says nothing about an iterator where the trait can't be in scope.
#[test]
fn a_trait_that_another_crate_lost() {
    let before = || Lost {
        traits: [("Steps".to_string(), ["next".to_string()].into())].into(),
        outside: [("steps".to_string(), ["Steps".to_string()].into())].into(),
        ..Lost::default()
    };
    let asides = |first: &str| {
        let texts = [text(&format!("{first} fn f(i: std::str::Chars) {{ i.next(); }}")), text("fn g(i: std::str::Chars) { i.next(); }")];
        let files: Vec<(&str, &[char])> = ["lib.rs", "a.rs"].into_iter().zip(texts.iter().map(Vec::as_slice)).collect();
        without(&files, &[], &[], before()).unwrap().asides.into_iter().map(|(file, _)| file).collect::<Vec<_>>()
    };
    assert_eq!(asides(""), [""; 0]);
    for first in ["use steps::Steps;", "use steps::Steps as _;", "use steps::*;", "use crate::prelude::*;", "use steps::Steps as Other; use Other as More;"] {
        assert_eq!(asides(first), ["lib.rs"], "{first}");
    }
}

#[test]
fn a_lost_default_is_only_for_its_type() {
    let code = "struct A(u8); impl Default for A where serde::Value: Copy { fn default() -> A { A(0) } } type B = A; fn f() { A::default(); } fn g() { B::default(); } fn h(c: String) { String::default(); } fn i<T>() { T::default(); }";
    let (_, asides) = left_of(code, Lost::default(), "serde", SERDE).unwrap();
    // Whoever takes `A` for `T` no longer builds.
    assert_eq!(asides, ["f", "g"]);
}

/// A macro of a crate that we do have can write items with one that we don't.
#[test]
fn a_macro_of_another_crate() {
    let rules = "#[macro_export] macro_rules! show { ($t:ty) => { impl $crate::Show for $t { fn show(&self) {} } $crate::more!($t); }; } #[macro_export] macro_rules! more { ($t:ty) => { pub fn made(a: $t) {} }; }";
    let others = |name: &str| if name == "show" { vec![("show".to_string(), text(rules))] } else { vec![] };
    let of = |first: &str, call: &str| {
        let code = text(&format!("{first} struct A(serde::Value); {call}!(A); fn f() {{ made() }} fn g() {{}}"));
        let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
        without_from(&[("lib.rs", &code)], &missing, &[], Lost::default(), &others).map(|found| found.asides.len()).ok()
    };
    assert_eq!(of("", "show::show"), Some(1));
    assert_eq!(of("use show::show;", "show"), Some(1));
    assert_eq!(of("use show::show as other;", "other"), Some(1));
    assert_eq!(of("macro_rules! __own { ($t:ty) => { pub fn made(a: $t) {} } } use crate::__own as own;", "own"), Some(1));
    assert_eq!(of("#[macro_use] extern crate show;", "show"), Some(1));
    assert_eq!(of("extern crate show;", "show"), None);
    // `safe` is only a keyword before `fn` and the like.
    assert_eq!(of("macro_rules! safe { ($t:ty) => { pub fn made(a: $t) {} } }", "safe"), Some(1));
    // One that calls itself for each type.
    let many = "macro_rules! each { () => {}; ($t:ident $($more:ident)*) => { pub fn made(a: $t) {} each!{$($more)*} } } each!{A A A A A A A A A A A A A A A A A A A A A A A A A}";
    assert_eq!(of(many, "each"), Some(1));
    assert_eq!(of("", "unknown::show"), None);
}

#[test]
fn foreign_functions_go_as_a_block() {
    let code = "extern \"C\" { fn put(v: serde::Value); static mut SEEN: u8; } extern \"C\" { fn get() -> u8; } fn f() { unsafe { put() } } fn g() { unsafe { SEEN } } fn h() { unsafe { get() } }";
    assert_eq!(left_of(code, Lost::default(), "serde", SERDE).unwrap().1, ["f", "g"]);
}

/// `2 * span` finds this impl by both types, and without it means nothing.
#[test]
fn an_operator_of_a_built_in_type() {
    let of = |code: &str| left(&format!("struct Span(u8); impl Mul<Span> for u32 {{ fn mul(self, §&s: Span) {{}} }} {code} fn f(s: Span) {{}}"));
    assert_eq!(of("").unwrap(), "struct Span(u8);  fn f(s: Span) {}".replace("  ", " "));
    // Unless a span turns into something else by itself, or the crate has its own `Mul`.
    assert_eq!(of("trait Mul<T> {} trait Mul<T> { fn x(); }").map(|left| left.contains("trait")), Some(false));
}

#[test]
fn a_module_that_a_macro_writes() {
    let code = "macro_rules! m { ($n:ident, $t:ty) => { pub mod $n { use super::*; pub fn make(a: $t) {} impl Kept { pub fn go(&self) {} } } }; } m!(inner, serde::Value); struct Kept; fn f() { inner::make() } fn g(k: Kept) { k.go() } fn h() {}";
    assert_eq!(left_of(code, Lost::default(), "serde", SERDE).unwrap().1, ["f", "g"]);
    assert!(left_of(&code.replace("use super", "pub use super"), Lost::default(), "serde", SERDE).is_none());
}

#[test]
fn a_group_of_imports_goes_with_its_path() {
    let of = |code: &str| left_of(code, Lost::default(), "serde", "pub fn a() {} pub fn b() {} pub mod c { pub fn d() {} }").unwrap().0;
    assert_eq!(of("use { serde::{a, b}, std::fmt }; fn f() {}"), "use { std::fmt }; fn f() {}");
    assert_eq!(of("use std::{fmt, io}; use { std::fs, serde::{a, c::{d}} }; fn f() {}"), "use std::{fmt, io}; use { std::fs, }; fn f() {}");
    assert_eq!(of("use { serde::{a, b} }; fn f() {}"), "fn f() {}");
}

#[test]
fn documentation_from_a_missing_macro() {
    let of = |code: &str| left_of(code, Lost::default(), "serde", "").unwrap().0;
    assert_eq!(of("#![doc = serde::docs!()] #![no_std] #[doc = serde::docs!()] #[inline] fn f() {}"), "#![no_std] #[inline] fn f() {}");
}

/// Only the file with the call has to have the trait in scope.
#[test]
fn a_macro_calls_a_method_for_another_file() {
    let rules = text("macro_rules! step { ($s:ident) => { $s.next_u32() } } macro_rules! jump { ($s:ident) => { step!($s) } }");
    let one = text("use serde::Rng; fn f(a: A) { jump!(a) } fn g() {}");
    let other = text("fn h(a: A) { jump!(a) }");
    let missing = [("serde".to_string(), vec![("serde".to_string(), text("pub trait Rng { fn next_u32(&self); }"))])];
    let found = without(&[("lib.rs", &rules), ("one.rs", &one), ("other.rs", &other)], &missing, &[], Lost::default()).unwrap();
    assert_eq!(found.asides.into_iter().map(|(file, _)| file).collect::<Vec<_>>(), ["one.rs"]);
}

/// A module of this crate can have the name of a function that another crate lost.
#[test]
fn a_module_is_no_lost_function() {
    let of = |root: &str| {
        let root = text(root);
        let style = text("pub struct Kept; pub fn make() {}");
        let other = text("use serde::style; fn f() { style() } fn g() { style::x() }");
        let missing = [("serde".to_string(), vec![("serde".to_string(), text("pub fn style() {}"))])];
        let found = without(&[("lib.rs", &root), ("style.rs", &style), ("other.rs", &other)], &missing, &[], Lost::default()).unwrap();
        (found.cuts[0].1.len(), found.asides.into_iter().map(|(file, _)| file).collect::<Vec<_>>())
    };
    let lost = ["other.rs", "other.rs"].map(String::from).to_vec();
    assert_eq!(of("mod style; mod other; pub use style::*; use crate::style::Kept; fn h(k: Kept) { style::make() }"), (0, lost.clone()));
    // Here it is the function.
    assert_eq!(of("mod style; mod other; pub use other::*; fn h() { style() }").1.len(), 3);
}

#[test]
fn an_own_module_with_the_name_of_a_standard_one() {
    let root = text("mod core; use core::made; fn f() { made() } fn g() {}");
    let core = text("pub fn made(v: serde::Value) {}");
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let found = without(&[("lib.rs", &root), ("core.rs", &core)], &missing, &[], Lost::default()).unwrap();
    assert_eq!((found.cuts[0].1.len(), found.asides.len()), (1, 1));
}

#[test]
fn a_macro_given_by_name() {
    let code = "macro_rules! load { ($x:expr) => { serde::load($x) } } macro_rules! call { ($m:ident) => { $m!(1) } } fn f() { call!(load) } fn g(load: u8) -> u8 { load }";
    assert_eq!(asides(code), ["f"]);
}

/// Rattle's `std` lacks most of `std::os`. Each of its traits takes its own methods along, and nothing else.
#[test]
fn a_refused_import_from_the_system() {
    let of = |code: &str| left(code);
    let code = "use std::os::unix::§process::CommandExt; fn f(c: &mut Command) { c.uid(1); } fn g(c: &mut Command) { c.spawn(); }";
    assert_eq!(of(code).unwrap(), "fn f(c: &mut Command) { c.uid(1); } fn g(c: &mut Command) { c.spawn(); } -f");
    assert_eq!(of("use std::os::unix::§net::SocketAddr; fn f(a: SocketAddr) {} fn g() {}").unwrap(), "fn g() {}");
    // One that Rox doesn't know stays, and then the report says where Rattle stopped.
    assert_eq!(of("use std::os::unix::§net::NewExt; fn g() {}").unwrap(), "use std::os::unix::net::NewExt; fn g() {}");
}

/// The place that a path leads to decides whether a name is a module there.
#[test]
fn a_function_in_a_module_of_its_name() {
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let of = |files: &[(&str, &str)]| {
        let texts: Vec<_> = files.iter().map(|(name, code)| (*name, text(code))).collect();
        let files: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        let found = without(&files, &missing, &[], Lost::default()).unwrap();
        (found.cuts.last().unwrap().1.len(), found.asides.len())
    };
    let lazy = ("a/lazy.rs", "pub fn lazy(v: serde::Value) {}");
    assert_eq!(
        of(&[("lib.rs", "mod a;"), ("a/mod.rs", "mod lazy; mod user;"), lazy, ("a/user.rs", "use super::lazy::lazy as made; fn f() { made() }")]),
        (1, 1)
    );
    // Both have the name, and this passes the function on.
    assert_eq!(
        of(&[("lib.rs", "mod a;"), ("a/lazy.rs", "pub fn lazy(v: serde::Value) {}"), ("a/mod.rs", "mod lazy; pub use self::lazy::lazy; fn f() {}")]),
        (1, 0)
    );
    assert_eq!(
        of(&[
            ("a/lazy.rs", "pub fn lazy(v: serde::Value) {}"),
            ("a/mod.rs", "mod lazy; pub use self::lazy::lazy;"),
            ("lib.rs", "mod a; pub use self::a::lazy;")
        ]),
        (1, 0)
    );
    // This is the module, though a function of its name is lost.
    let user = ("a/user.rs", "use super::lazy; fn f() { lazy::lazy() } fn g() { lazy::other() }");
    assert_eq!(of(&[("lib.rs", "mod a;"), ("a/mod.rs", "mod lazy; mod user;"), lazy, user]), (0, 1));
}

/// A `use` can bring in a module and a lost function of the same name. It stays if a path goes through it to the module.
/// Then a call by that name is still lost, or it could mean one that `use other::*` brings.
#[test]
fn an_import_of_a_module_and_a_lost_function() {
    fn files(user: &str) -> [(&str, &str); 6] {
        [
            ("lib.rs", "mod sys; mod bits; mod user; mod other;"),
            ("sys/mod.rs", "pub mod act; pub fn act(v: serde::Value) {}"),
            ("sys/act.rs", "pub struct T;"),
            ("bits.rs", "pub use crate::sys::act;"),
            ("other.rs", "pub fn act() {}"),
            ("user.rs", user),
        ]
    }
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let of = |user: &str| {
        let texts: Vec<_> = files(user).iter().map(|(name, code)| (*name, text(code))).collect();
        let refs: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        let found = without(&refs, &missing, &[], Lost::default()).unwrap();
        let cuts = |file: &str| found.cuts.iter().find(|(name, _)| name == file).map_or(0, |(_, cuts)| cuts.len());
        (cuts("bits.rs"), cuts("user.rs"), found.asides.iter().filter(|(file, _)| file == "user.rs").count())
    };
    assert_eq!(of("use crate::bits::act::T; fn f(t: T) {}"), (0, 0, 0));
    assert_eq!(of("use crate::bits::act::T; use crate::other::*; fn f(t: T) { crate::bits::act() }"), (0, 0, 1));
    // Without such a path, nothing needs the module.
    assert_eq!(of("fn f() {}"), (1, 0, 0));
}

/// A macro that writes each item it gets by itself loses only the one that is lost. Any other macro loses all.
#[test]
fn one_item_of_a_call() {
    let each = "macro_rules! f { ($(fn $n:ident($a:ident: $t:ty) $b:block)+) => { $(f! { @one fn $n($a: $t) $b })+ }; (@one fn $n:ident($a:ident: $t:ty) $b:block) => { pub fn $n($a: $t) $b }; }";
    let of = |rules: &str, code: &str| left(&format!("{rules} {code}")).unwrap().strip_prefix(rules).unwrap().trim().to_string();
    let call = "f! { fn a(v: §serde::Value) {} fn b(v: u8) {} } fn c() { a(1) } fn d() { b(1) }";
    let left = of(each, call);
    assert!(left.contains("fn b(v: u8) {}") && !left.contains("fn a(") && left.ends_with("-c"), "{left}");
    // With all of them lost, the call goes.
    let none = of(each, "struct Gone(§str); f! { fn a(v: Gone) {} fn b(v: Gone) {} } fn d() {}");
    assert!(!none.contains("f!") && none.contains("fn d() {}"), "{none}");
    // This one writes something for the whole call, so the items don't stand alone.
    let table = "macro_rules! f { ($(fn $n:ident($a:ident: $t:ty) $b:block)+) => { $(fn $n($a: $t) $b)+ pub const ALL: &[&str] = &[$(stringify!($n)),+]; } }";
    assert!(!of(table, call).contains("fn b("), "{}", of(table, call));
}

/// `use glibc::*` brings in the module `signal`, so `signal::*` isn't about the lost function of that name.
/// If such a line does go, other crates have to hear of each name that it could have passed on.
#[test]
fn a_module_that_a_star_brings() {
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let of = |glibc: &str, signal: &str| {
        let files = [
            ("lib.rs", "mod glibc; use glibc::*; pub use signal::*; pub use low::signal;"),
            ("glibc/mod.rs", glibc),
            ("glibc/signal.rs", signal),
            ("low.rs", "pub fn signal(v: serde::Value) {}"),
        ];
        let texts: Vec<_> = files.iter().map(|(name, code)| (*name, text(code))).collect();
        let refs: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        let found = without(&refs, &missing, &[], Lost::default()).unwrap();
        let root = &found.cuts.iter().find(|(name, _)| name == "lib.rs").unwrap().1;
        let star: usize = files[0].1.find("pub use signal").unwrap();
        (root.iter().any(|(start, end)| (*start..*end).contains(&star)), found.lost.passed_on().names)
    };
    let constants = "pub const SIGFPE: i32 = 8; s! { pub struct Set { pub x: u8 } } c_enum! { pub SHUT = 0 } use core::cmp::Eq; pub const fn made() {} const OWN: u8 = 0; impl Set { fn len(&self) {} }";
    let (is_cut, names) = of("pub mod signal;", constants);
    assert!(!is_cut && !names.contains("SIGFPE") && names.contains("signal"), "{names:?}");
    // Here nothing says that it is a module.
    let (is_cut, names) = of("mod other;", constants);
    assert!(is_cut && ["SIGFPE", "Set", "SHUT", "made"].iter().all(|name| names.contains(*name)), "{names:?}");
    assert!(!["Eq", "OWN", "len", "fn", "x"].iter().any(|name| names.contains(*name)), "{names:?}");
}

/// In a module inside a file, `super` is the file, and `super::super` the one above.
#[test]
fn a_module_two_levels_up() {
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let files = [
        ("lib.rs", "mod sys; mod low; mod socket { pub mod inner; }"),
        ("sys.rs", "pub mod socket { pub use super::super::socket::inner::*; }"),
        ("socket/inner.rs", "pub struct A;"),
        ("low.rs", "pub fn socket(v: serde::Value) {}"),
    ];
    let texts: Vec<_> = files.iter().map(|(name, code)| (*name, text(code))).collect();
    let refs: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
    let found = without(&refs, &missing, &[], Lost::default()).unwrap();
    assert!(found.cuts.iter().find(|(name, _)| name == "sys.rs").unwrap().1.is_empty(), "{:?}", found.cuts);
}

/// Rattle wants `unsafe` before a foreign block. A block that is left out takes it along, and what is in a macro stays.
#[test]
fn a_foreign_block() {
    let of = |code: &str| foreign(&text(code)).into_iter().map(|(at, _)| at).collect::<Vec<_>>();
    assert_eq!(of("extern \"C\" { fn f(); } extern { fn g(); }"), [0, 23]);
    let others = [
        "unsafe extern \"C\" { fn f(); }",
        "extern \"C\" fn f() {}",
        "extern crate alloc;",
        "type F = extern \"C\" fn();",
        "macro_rules! m { () => { extern \"C\" { } } }",
        "m! { extern \"C\" { } }",
    ];
    for code in others {
        assert!(of(code).is_empty(), "{code}");
    }
}

/// `use<T>` in a type is no import, so what follows it says nothing about where a name comes from.
#[test]
fn a_use_in_a_type() {
    let code = "trait Goes { fn go(&self); } impl<S: serde::Value> Goes for S { fn go(&self) {} } fn f<T>(t: T) -> impl Sized + use<T> { serde::load(); Kind::Goes } fn g() {}";
    let (left, asides) = left_of(code, Lost::default(), "serde", SERDE).unwrap();
    assert_eq!((left.as_str(), asides.len()), ("fn g() {}", 0));
}

/// A name that only macros get is no trait, if none of those macros writes one with it.
#[test]
fn names_that_macros_get() {
    let source = "macro_rules! a { ($n:ident) => { pub trait $n {} } } macro_rules! b { ($n:ident) => { a!($n); } } macro_rules! c { ($n:ident) => { pub struct $n; } } b!(OneTrait); c!(AType); #[data(AMarker = 1)] pub fn f() {} use std::io; pub use io::{IoSlice, Read};";
    let of = |name: &str| left_of(&format!("use serde::{name}; fn f() {{}}"), Lost::default(), "serde", source).map(|(left, _)| left);
    for name in ["AType", "AMarker", "IoSlice"] {
        assert_eq!(of(name).as_deref(), Some("fn f() {}"), "{name}");
    }
    for name in ["OneTrait", "Read", "Unheard"] {
        assert_eq!(of(name), None, "{name}");
    }
}

#[test]
fn an_import_of_a_module_that_went() {
    let missing = [("serde".to_string(), vec![("serde".to_string(), text(SERDE))])];
    let root = text("macro_rules! on { ($($i:item)*) => { $($i)* serde::items!(); } } on! { mod task; } mod user;");
    let task = text("pub struct Kept;");
    let user = text("use crate::task; fn f(a: task::Kept) {} fn g() {}");
    let found = without(&[("lib.rs", &root), ("task.rs", &task), ("user.rs", &user)], &missing, &[], Lost::default());
    // Rox may stop here, but can't leave an import of what isn't there.
    assert!(found.is_err() || found.unwrap().cuts[2].1.len() == 2);
}

/// Whether a type is one that never turns into another by itself has to be looked up in all files.
#[test]
fn an_operator_of_a_type_from_another_file() {
    let code = "impl<'a> PartialEq<Value> for &'a str { fn eq(&self, b: &Value) -> bool { true } } fn f() {}";
    let of = |value: &str| {
        let found = without(&[("lib.rs", &text(code)), ("value.rs", &text(value))], &[], &[("lib.rs".to_string(), 0)], Lost::default());
        found.map(|found| (found.cuts[0].1.len(), found.cuts[1].1.len(), found.asides.len())).ok()
    };
    assert_eq!(of("pub enum Value { A }"), Some((1, 0, 0)));
    assert_eq!(of("pub type Value = Box<str>;"), None);
    let refers = |to: &str| {
        left(&format!("struct A; §impl<'a> PartialEq<{to}> for A {{ fn eq(&self, b: &{to}) -> bool {{ true }} }} fn f(a: A) {{}}"))
            .unwrap()
            .contains("struct A")
    };
    assert_eq!(["&'a str", "&[u8]", "&String", "&mut [u8]", "&[u8; 4]"].map(refers), [true, true, false, false, false]);
}

/// A name that Rattle's `std` doesn't have goes with what needs it. A trait goes with its methods, if Rox knows them.
#[test]
fn any_name_that_std_lacks() {
    let rest = "fn f() { find() } fn g(a: A) { a.alloc() } fn h() {}";
    let of = |import: &str| left(&format!("extern crate std; {import} {rest}"));
    let gone = |aside: &str| Some(format!("extern crate std; {rest}{aside}"));
    assert_eq!(of("use core::str::§find;"), gone(" -f"));
    assert_eq!(of("pub use self::std::sync::§find;"), gone(" -f"));
    assert_eq!(of("use std::os::unix::§thread::{find, RawPthread};"), gone(" -f"));
    assert_eq!(of("use std::alloc::§GlobalAlloc;"), gone(" -g"));
    assert_eq!(of("use std::ascii::§AsciiExt;"), gone(""));
    // A trait that Rox can't tell the methods of, and all of a module, stay, and then there is no answer.
    for import in ["use std::io::Write;", "use std::io::prelude::*;"] {
        assert!(of(&import.replacen("use ", "use §", 1)).unwrap().contains(import), "{import}");
    }
}

/// Rattle names a place in the macro that wrote what it can't read. Then all that the macro writes goes.
#[test]
fn a_refused_place_in_a_macro() {
    let rules = "macro_rules! all { ($t:ident) => { struct $t; §impl Odd for $t {} } }";
    let found = left(&format!("{rules} all!(A); fn f(a: A) {{}} fn g() {{ all!(B); }} fn h() {{}}")).unwrap();
    assert_eq!(found, format!("{} fn g() {{ all!(B); }} fn h() {{}} -g", rules.replace('§', "")));
}

/// Another crate can't call what isn't public, so it loses nothing by that. This crate does.
#[test]
fn what_another_crate_loses() {
    let of = |code: &str| {
        let code = format!("{code} fn f(v: V) {{ v.push(1) }}");
        let found = without_from(
            &[("a.rs", &text(&code.replace('§', "")))],
            &[],
            &[("a.rs".to_string(), code.chars().position(|c| c == '§').unwrap())],
            Lost::default(),
            &|_| vec![],
        );
        let found = found.unwrap_or_else(|stop| panic!("{}", stop.why));
        let passed = found.lost.passed_on();
        (found.asides.len(), passed.own_methods.len() + passed.traits.len() + passed.methods.len())
    };
    assert_eq!(of("struct A; impl A { pub fn push(&self, §b: B) {} }"), (1, 1));
    for vis in ["", "pub(crate) ", "pub(in crate::a) "] {
        assert_eq!(of(&format!("struct A; impl A {{ {vis}fn push(&self, §b: B) {{}} }}")), (1, 0), "{vis}");
        assert_eq!(of(&format!("{vis}trait T: §Odd {{ fn push(&self); }}")), (1, 0), "{vis}");
    }
    assert_eq!(of("pub trait T: §Odd { fn push(&self); }"), (1, 1));
}

/// Two files can each have a macro of one name, and a call means the one that it has at hand.
#[test]
fn two_macros_of_one_name() {
    let of = |own: &str| {
        let files = [
            ("a.rs", format!("{own} make!(A); fn f() {{ a() }} fn g() {{ b() }}")),
            ("b.rs", "macro_rules! make { ($a:ident $b:ident) => { fn b() {} } }".to_string()),
        ];
        let texts: Vec<_> = files.iter().map(|(name, code)| (*name, text(code))).collect();
        let texts: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        without_from(&texts, &[("serde".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).map(|found| found.asides.len())
    };
    assert_eq!(of("macro_rules! make { ($a:ident) => { fn a(x: serde::$a) {} } }"), Ok(1));
}

/// If a call could mean either of two macros, what both write is lost.
#[test]
fn a_macro_that_could_be_another() {
    let of = |here: &str, there: &str| {
        let code = format!("trait Own {{ fn f(&self); }} trait Two {{ fn f(&self); }} impl<T> Two for &T {{}} struct A; fn g(r: &A) {{ r.f() }} {here}");
        let at = code.chars().position(|c| c == '§').unwrap();
        let (here, there) = (text(&code.replace('§', "")), text(there));
        let found = without_from(&[("a.rs", &here), ("b.rs", &there)], &[], &[("a.rs".to_string(), at)], Lost::default(), &|_| vec![]).unwrap();
        let g = code.find("g(r").unwrap();
        found.asides.contains(&("a.rs".to_string(), g)) || found.cuts.iter().flat_map(|(_, cuts)| cuts).any(|(start, end)| (*start..*end).contains(&g))
    };
    let writes = "macro_rules! all { ($t:ident) => { impl Own for $t {} } }";
    let none = "macro_rules! all { ($t:ident) => {} }";
    assert!(of(&format!("{writes} §all!(A);"), ""));
    assert!(of(&format!("{writes} §all!(A); mod t {{ {none} }}"), ""));
    assert!(of(&format!("{writes} §all!(A);"), "use crate::o::none as all; macro_rules! none { ($t:ident) => {} }"));
    assert!(of(&format!("{writes} §all!(A);"), "use other::none as all;"));
    assert!(!of("macro_rules! all { ($t:ident) => {} } §all!(A);", ""));
}

/// A crate that this one uses lost an impl of `Own`, so `r.k()` could find another `k`.
#[test]
fn a_trait_lost_elsewhere() {
    let code = "use a::Own; trait Via { fn k(&self); } impl<T: Own> Via for T { fn k(&self) {} } fn g(r: &A) { r.k() } fn h(r: &A) { r.m() }";
    let before = Lost { gone: [("Own".to_string(), "*".to_string(), "*".to_string())].into(), ..Lost::default() };
    let found = without_from(&[("a.rs", &text(code))], &[], &[], before, &|_| vec![]).unwrap();
    let at = |name: &str| ("a.rs".to_string(), code.find(name).unwrap());
    assert!(found.asides.contains(&at("g(r")) && !found.asides.contains(&at("h(r")));
    assert!(found.lost.passed_on().gone.iter().any(|(name, ..)| name == "Via"));
}

/// Rox can't see another crate's macro here, so it can't say what goes.
#[test]
fn a_macro_that_could_be_another_crates() {
    let of = |lead: &str| left(&format!("{lead} macro_rules! all {{ ($t:ident) => {{}} }} struct A; §all!(A);"));
    assert_eq!(of("use other::all;"), None);
    let of_glob = |lead: &str, theirs: &str| {
        let code = text(&format!("{lead} mod m; struct A; all!(A);"));
        let at = code.iter().collect::<String>().find("all!").unwrap();
        let ours = text("macro_rules! all { ($t:ident) => {} }");
        let others = |name: &str| if name == "other" { vec![("other".to_string(), text(theirs))] } else { vec![] };
        without_from(&[("a.rs", &code), ("m.rs", &ours)], &[], &[("a.rs".to_string(), at)], Lost::default(), &others).is_ok()
    };
    for lead in ["use other::*;", "#[macro_use] extern crate other;"] {
        assert!(!of_glob(lead, "macro_rules! all { ($t:ident) => { impl Own for $t {} } }"), "{lead}");
        assert!(of_glob(lead, "macro_rules! some { () => {} }"), "{lead}");
    }
    assert!(of("").is_some());
}

/// A field, the end of a range and a function of another crate can have the name of a lost method.
#[test]
fn what_only_looks_like_a_method() {
    let of = |code: &str| {
        let lost =
            Lost { methods: ["key".to_string()].into(), outside: vec![("low".to_string(), Default::default())].into_iter().collect(), ..Lost::default() };
        left_of(code, lost, "none", "").unwrap().1
    };
    let fine = ["&a.key", "for _ in 0..key {}", "a.key = 1", "low::key()", "use low::key; key()", "use low::{key, other}; key()"];
    for body in fine {
        assert_eq!(of(&format!("fn f(a: A, key: u8) {{ {body} }}")), [""; 0], "{body}");
    }
    for body in ["a.key()", "a.key::<u8>()", "A::key(a)", "<A>::key(a)", "low::A::key(a)", "m::key(a)", "{ use low::other; } A::key(a)"] {
        assert_eq!(of(&format!("fn f(a: A) {{ {body} }}")), ["f"], "{body}");
    }
    // `low` can also be a type here, or what a macro is given.
    assert_eq!(of("struct low; fn f(a: low) { low::key(a) }"), ["f"]);
    assert_eq!(of("use other::A as low; fn f(a: low) { low::key(a) }"), ["f"]);
}

/// Rattle takes `DebugSet` and `DebugList` for one type. Without a call that gives one, nothing here could have used such an impl.
#[test]
fn an_impl_for_a_type_that_is_never_made() {
    let of = |lead: &str, of: &str, more: &str| {
        let code = format!(
            "{lead} trait Visit {{ fn see(&self); }} impl Visit for §{of} {{ fn see(&self) {{}} }} struct A; impl Visit for A {{ fn see(&self) {{}} }} fn g(a: &A) {{ a.see() }} {more}"
        );
        let at = code.chars().position(|c| c == '§').unwrap();
        let code = code.replace('§', "");
        let found = without_from(&[("a.rs", &text(&code))], &[], &[("a.rs".to_string(), at)], Lost::default(), &|_| vec![]).unwrap();
        let g = code.find("g(a").unwrap();
        let stays =
            !found.asides.contains(&("a.rs".to_string(), g)) && !found.cuts.iter().flat_map(|(_, cuts)| cuts).any(|(from, to)| (*from..*to).contains(&g));
        // Another crate could have used it, and hears of it.
        assert!(!stays || found.lost.passed_on().names.contains("Visit") || found.lost.for_others.contains("Visit"));
        stays
    };
    assert!(of("use std::fmt;", "fmt::DebugSet<'_, '_>", ""));
    assert!(of("", "core::fmt::DebugList<'_, '_>", ""));
    // Either call gives what Rattle takes for this type.
    assert!(!of("use std::fmt;", "fmt::DebugSet<'_, '_>", "fn h(f: &mut fmt::Formatter<'_>) { f.debug_set().see() }"));
    assert!(!of("use std::fmt;", "fmt::DebugSet<'_, '_>", "fn h(f: &mut fmt::Formatter<'_>) { f.debug_list().see() }"));
    assert!(!of("use std::fmt;", "fmt::DebugSet<'_, '_>", "fn h(d: &fmt::DebugSet<'_, '_>) { d.see() }"));
    // Not the one of `std`.
    assert!(!of("mod fmt;", "fmt::DebugSet<'_, '_>", ""));
    assert!(!of("use std::fmt;", "fmt::DebugMap<'_, '_>", ""));
}

/// `AsRef` matters only through `as_ref`, so the type can stay without its impl.
#[test]
fn an_impl_of_as_ref() {
    let found = left("struct A; §impl AsRef<str> for A { fn as_ref(&self) -> &str { x() } } fn f(a: A) {} fn g(a: A) { a.as_ref(); }").unwrap();
    assert_eq!(found, "struct A; fn f(a: A) {} fn g(a: A) { a.as_ref(); } -g");
}

/// Rattle asks to delete a method that its trait has ready-made. It goes by itself, with each call of that name.
#[test]
fn an_override_goes_by_itself() {
    let of = |code: &str, is_override: bool| {
        let at = code.chars().position(|c| c == '§').unwrap();
        let code = code.replace('§', "");
        let place = ("a.rs".to_string(), at);
        let before = Lost { overrides: is_override.then(|| place.clone()).into_iter().collect(), ..Lost::default() };
        let found = without_from(&[("a.rs", &text(&code))], &[], &[place], before, &|_| vec![]).unwrap();
        let has = |name: &str| {
            let at = code.find(&format!("fn {name}(")).unwrap() + 3;
            !found.asides.contains(&("a.rs".to_string(), at)) && !found.cuts.iter().flat_map(|(_, cuts)| cuts).any(|(from, to)| (*from..*to).contains(&at))
        };
        ["clone", "clone_from", "takes", "calls", "path"].into_iter().filter(|name| has(name)).collect::<Vec<_>>().join(" ")
    };
    let code = "struct A; impl Clone for A { fn clone(&self) -> A { A } §#[inline] fn clone_from(&mut self, o: &A) {} } \
                fn takes(a: A) {} fn calls(a: &mut A, b: &A) { a.clone_from(b) } fn path(a: &mut A, b: &A) { Clone::clone_from(a, b) }";
    assert_eq!(of(code, true), "clone takes");
    // Anything else that Rattle refuses there takes the impl along, and with it the type.
    assert_eq!(of(code, false), "");
}

/// Two modules can each have a type of one name. An impl of `==` between a slice and one of them can go once both are lost.
#[test]
fn two_types_of_one_name() {
    let of = |second: &str| {
        let one =
            |more: &str| format!("pub struct Part<T>(more::{more}, T); impl<T> PartialEq<Part<T>> for [T] {{ fn eq(&self, o: &Part<T>) -> bool {{ true }} }}");
        let files = [("lib.rs", "mod a; mod b; fn f() {}".to_string()), ("a.rs", one("A")), ("b.rs", second.replace("ONE", &one("B")))];
        let texts: Vec<_> = files.iter().map(|(name, code)| (*name, text(code))).collect();
        let texts: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        without_from(&texts, &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![])
            .map(|found| found.cuts.iter().filter(|(_, cuts)| !cuts.is_empty()).count())
            .map_err(|stop| stop.why)
    };
    assert_eq!(of("ONE"), Ok(2));
    // The other stays, but this file surely means its own.
    assert_eq!(of("pub struct Part<T>(T);"), Ok(1));
    // Here the name can stand for something else.
    assert!(of("ONE pub type Part = u8;").is_err());
}

/// `use Kind::*` gives variants, so it can't hide what a lost type is. `use other::*` could.
#[test]
fn a_star_of_an_enum() {
    let of = |from: &str| {
        let code = text(&format!(
            "use {from}::*; enum Kind {{ A }} struct Many(more::Lost); impl<const N: usize> TryFrom<Many> for [u8; N] {{ type Error = Many; fn try_from(m: Many) -> Result<[u8; N], Many> {{ Err(m) }} }} fn f() {{}}"
        ));
        without_from(&[("lib.rs", &code[..])], &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).map(|_| ()).map_err(|stop| stop.why)
    };
    assert_eq!(of("Kind"), Ok(()));
    // What a file defines outside of braces comes before what a star gives it.
    assert_eq!(of("other"), Ok(()));
    // In another file it gives no name here, so this file's own type is surely that.
    let (one, two) = (text("use other::*; fn g() {}"), text("struct Many(more::Lost); impl From<Many> for u8 { fn from(m: Many) -> u8 { 1 } } fn f() {}"));
    let apart = without_from(&[("lib.rs", &one[..]), ("b.rs", &two[..])], &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]);
    assert!(apart.is_ok());
    // With a module written out in the file, the name could be the star's in there.
    let both = text("use other::*; mod m { fn h() {} } struct Many(more::Lost); impl From<Many> for u8 { fn from(m: Many) -> u8 { 1 } } fn f() {}");
    assert!(without_from(&[("lib.rs", &both[..])], &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).is_err());
}

/// A file that has a type of its own means that one, even if another file has the standard library's by the same name.
#[test]
fn a_type_of_this_very_file() {
    let of = |file: &str| {
        let texts =
            [("lib.rs", text("mod a; mod b; fn f(p: &P) { p.as_ref(); }")), ("a.rs", text(file)), ("b.rs", text("use std::net::Stream; fn g(s: &Stream) {}"))];
        let texts: Vec<(&str, &[char])> = texts.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        let found = without_from(&texts, &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).unwrap();
        found.lost.methods.contains("as_ref")
    };
    let one = "pub struct Stream(more::Lost); impl AsRef<Stream> for Stream { fn as_ref(&self) -> &Stream { self } }";
    assert!(!of(one));
    assert!(of(&format!("#[cfg(windows)] use std::net::Stream; {one}")));
}

/// A third file means one of two types by a name, and only one of them is lost.
#[test]
fn one_of_two_types_stays() {
    let of = |second: &str| {
        let third = "use crate::b::Part; impl PartialEq<Part> for [u8] { fn eq(&self, o: &Part) -> bool { true } }";
        let files = [("lib.rs", "mod a; mod b; mod c; fn f() {}"), ("a.rs", "pub struct Part(more::A);"), ("b.rs", second), ("c.rs", third)]
            .map(|(name, code)| (name, text(code)));
        let files: Vec<(&str, &[char])> = files.iter().map(|(name, text)| (*name, text.as_slice())).collect();
        without_from(&files, &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).map(|_| ()).map_err(|stop| stop.why)
    };
    assert_eq!(of("pub struct Part(more::B);"), Ok(()));
    assert_eq!(of("pub struct Part(u8);"), Ok(()));
}

/// What is left out of one file, in which each `part` is lost.
fn after(code: &str) -> Result<Lost, String> {
    let code = text(code);
    without_from(&[("lib.rs", &code[..])], &[("more".to_string(), vec![])], &[], Lost::default(), &|_| vec![]).map(|found| found.lost).map_err(|stop| stop.why)
}

/// `map[2..5]` has no meaning without its impl. So the type can stay, unless the index could turn into another, or go on to another type.
#[test]
fn an_index_by_a_range() {
    let of = |index: &str, more: &str| {
        let code = format!(
            "pub struct Map<K>(K); impl<K> std::ops::Index<{index}> for Map<K> {{ type Output = more::Part; fn index(&self, i: {index}) -> &more::Part {{ loop {{}} }} }} {more} fn f() {{}}"
        );
        after(&code).is_ok_and(|lost| !lost.names.contains("Map") && !lost.imports.values().any(|each| each.items.contains("Map")))
    };
    for range in ["std::ops::Range<usize>", "std::ops::RangeFull", "(std::ops::Bound<usize>, std::ops::Bound<usize>)"] {
        assert!(of(range, ""), "{range}");
    }
    // A bare number, or a reference, can turn into another index.
    for index in ["usize", "&str", "std::ops::Range<i32>"] {
        assert!(!of(index, ""), "{index}");
    }
    assert!(!of("std::ops::RangeFull", "impl<K> std::ops::Deref for Map<K> { type Target = [u8]; fn deref(&self) -> &[u8] { &[] } }"));
    // Another type named `RangeFull`.
    assert!(!of("RangeFull", "struct RangeFull;"));
    // Only some of its values have it.
    let some = "pub struct Map<K>(K); impl std::ops::Index<std::ops::RangeFull> for Map<u8> { type Output = more::Part; fn index(&self, i: std::ops::RangeFull) -> &more::Part { loop {} } }";
    assert!(after(some).is_ok_and(|lost| lost.imports.values().any(|each| each.items.contains("Map"))));
}

/// `K::eq` with a parameter `K` means the trait of its bound, whatever other types lose.
#[test]
fn a_method_of_a_bound() {
    let of = |call: &str, more: &str| {
        let code = format!(
            "pub struct Own; impl PartialEq<[u8]> for Own {{ fn eq(&self, o: &[u8]) -> bool {{ true }} }} fn same<K: Eq>(a: &K, b: &K) -> bool {{ {call} }} {more}"
        );
        let code = text(&code);
        let refused = [("lib.rs".to_string(), "pub struct Own; impl P".len())];
        let found = without_from(&[("lib.rs", &code[..])], &[], &refused, Lost::default(), &|_| vec![]).unwrap();
        found.asides.is_empty()
    };
    assert!(of("K::eq(a, b)", ""));
    assert!(!of("a.eq(b)", ""));
    assert!(!of("K::eq(a, b)", "struct K;"));
    assert!(!of("K::eq(a, b)", "trait Mine { fn eq(&self, o: &Self) -> bool; }"));
}

/// Whether what stands at `refused` goes alone: no trait or type goes with it, and no method.
fn goes_alone(code: &str, refused: &str) -> bool {
    let place = [("lib.rs".to_string(), code[..code.find(refused).unwrap()].chars().count())];
    let code = text(code);
    let Ok(found) = without_from(&[("lib.rs", &code[..])], &[], &place, Lost::default(), &|_| vec![]) else { return false };
    let lost = found.lost;
    lost.names.is_empty()
        && lost.traits.is_empty()
        && lost.methods.is_empty()
        && lost.needed.is_empty()
        && lost.imports.values().all(|each| each.items.is_empty())
}

/// Without `v[i]` of its own, a type goes on to what it derefs to.
#[test]
fn an_index_of_what_it_derefs_to() {
    let of = |head: &str, body: &str| {
        let code = format!(
            "pub struct Few<A>(A); impl<A> std::ops::Deref for Few<A> {{ type Target = [A]; fn deref(&self) -> &[A] {{ &[] }} }} {head} {{ type Output = I::Output; fn index(&self, by: I) -> &I::Output {{ {body} }} }} fn f(v: &Few<u8>) -> u8 {{ v[0] }}"
        );
        goes_alone(&code, head)
    };
    let head = "impl<A, I: SliceIndex<[A]>> std::ops::Index<I> for Few<A>";
    assert!(of(head, "&(**self)[by]"));
    let by_mut = "impl<A, I: SliceIndex<[A]>> std::ops::IndexMut<I> for Few<A>";
    for body in ["&mut (&mut **self)[by]", "&mut (**self)[by]"] {
        assert!(of(by_mut, body), "{body}");
    }
    for body in ["&(**self)[0]", "&self.0[by]", "&(**self)[by + 1]", "more(); &(**self)[by]"] {
        assert!(!of(head, body), "{body}");
    }
    assert!(!of("impl<I: SliceIndex<[u8]>> std::ops::Index<I> for Few<u8>", "&(**self)[by]"));
}

/// Rattle has no `Box<CStr>`, and a call on a `Path` has no meaning without the impl, if no other trait has a method of that name.
#[test]
fn an_impl_for_a_type_of_std_without_a_size() {
    let of = |head: &str, more: &str| {
        let code = format!(
            "use std::path::Path; use std::ffi::{{CStr, OsStr}}; pub trait Ser {{ fn ser(&self) -> u8; }} impl<T: ?Sized + Ser> Ser for &T {{ fn ser(&self) -> u8 {{ (**self).ser() }} }} {head} {{ fn ser(&self) -> u8 {{ 1 }} }} {more} fn f(a: u8) {{}}"
        );
        goes_alone(&code, head)
    };
    for by in ["Path", "CStr", "OsStr", "Box<CStr>", "Box<OsStr>"] {
        assert!(of(&format!("impl Ser for {by}"), ""), "{by}");
    }
    assert!(of("impl Ser for Path", "trait Two { fn two(&self) -> u8; } impl Two for &Path { fn two(&self) -> u8 { 2 } }"));
    // Another way to write an impl of the same trait.
    assert!(of("impl Ser for Path", "macro_rules! m { (<$($t:tt)+) => { impl <$($t)+ { fn ser(&self) -> u8 { 2 } } } } m!(<T> Ser for Vec<T>);"));
    for more in [
        "trait Two { fn ser(&self) -> u8; } impl Two for &Path { fn ser(&self) -> u8 { 2 } }",
        "trait Two { fn ser(&self) -> u8; } impl<T> Two for T { fn ser(&self) -> u8 { 2 } }",
        "mod own { pub struct Path; }",
    ] {
        assert!(!of("impl Ser for Path", more), "{more}");
    }
    assert!(!of("impl Ser for Box<Path>", ""));
    assert!(!of("impl Ser for String", ""));
}

/// `{}` has no meaning without the impl, and `x.fmt(f)` goes on to the method that it calls.
#[test]
fn a_dyn_that_shows_itself_by_its_trait() {
    let of = |body: &str, more: &str| {
        let head = "impl std::fmt::Display for dyn Own + '_";
        goes_alone(
            &format!("pub trait Own {{ fn fmt(&self, f: &mut F) -> R; }} {head} {{ fn fmt(&self, f: &mut F) -> R {{ {body} }} }} {more} fn f(a: u8) {{}}"),
            head,
        )
    };
    assert!(of("Own::fmt(self, f)", ""));
    assert!(!of("more(self, f)", ""));
    assert!(!of("Own::fmt(self, f)", "trait Two { fn to_string(&self) -> String; }"));
}

/// An impl for a built-in type that is given a type of this crate goes with that type, and the built-in type stays as it was.
#[test]
fn an_impl_for_a_built_in_type_goes_with_the_type_that_it_gets() {
    let code = "struct Month(§str); impl From<Month> for u8 { fn from(m: Month) -> u8 { 1 } } impl PartialEq<Month> for str { fn eq(&self, m: &Month) -> bool { true } } \
                fn a(m: Month) -> u8 { m.into() } fn b(x: u16) -> u8 { u8::from(x > 2) } fn c(x: &str) -> bool { x == \"y\" }";
    assert_eq!(left(code).unwrap(), "fn b(x: u16) -> u8 { u8::from(x > 2) } fn c(x: &str) -> bool { x == \"y\" }");
}

/// An impl of another crate's trait that gets a lost type of this crate: nothing that stays could have used it, also if a macro writes it.
#[test]
fn an_impl_that_gets_a_lost_type_goes_also_from_a_macro() {
    let direct = "use other::As; struct Half(§str); impl As<Half> for u8 { fn as_(self) -> Half { loop {} } } fn b(x: u8) -> u16 { x.as_() }";
    assert_eq!(left(direct).unwrap(), "use other::As; fn b(x: u8) -> u16 { x.as_() }");
    let written = "use other::As; struct Half(§str); macro_rules! from { ($ty:ty) => { impl As<Half> for $ty { fn as_(self) -> Half { loop {} } } }; } \
                   from!(u8); from!(i8); fn b(x: u8) -> u16 { x.as_() }";
    assert_eq!(
        left(written).unwrap(),
        "use other::As; macro_rules! from { ($ty:ty) => { impl As<Half> for $ty { fn as_(self) -> Half { loop {} } } }; } fn b(x: u8) -> u16 { x.as_() }"
    );
}

/// Rattle calls a crate private when a `pub use` gives it another name. Only a body that says that name is set aside with it.
#[test]
fn a_refused_name_for_a_crate() {
    let code = "pub use §jcore as __jcore; fn a() -> u8 { __jcore::one() } fn b() -> u8 { jcore::one() }";
    assert_eq!(left(code).unwrap(), "fn a() -> u8 { __jcore::one() } fn b() -> u8 { jcore::one() } -a");
}

/// `i256` is a type of this crate, though its name starts with a small letter. It goes like any other, and a built-in type still stops Rox.
#[test]
fn a_type_with_a_small_letter_is_no_built_in_type() {
    let rest = "fn a(x: i256) -> i256 { -x } fn b(x: u8) -> u8 { x }";
    let of = |name: &str| left(&format!("struct i256(u8); impl Neg for {name} {{ type Output = §str; fn neg(self) -> u8 {{ 1 }} }} {rest}"));
    assert_eq!(of("i256").unwrap(), "fn b(x: u8) -> u8 { x }");
    assert_eq!(of("u128"), None);
    // Without a definition or an import in this file, `f16` is the built-in one, whatever another file has.
    let two = |start: &str| {
        let text = format!("{start} impl Neg for f16 {{ type Output = §str; fn neg(self) -> u8 {{ 1 }} }} fn b(x: u8) -> u8 {{ x }}");
        let at = text.chars().position(|c| c == '§').unwrap();
        let (here, other): (Vec<char>, Vec<char>) = (text.chars().filter(|c| *c != '§').collect(), "pub struct f16(u16);".chars().collect());
        without(&[("lib.rs", &here), ("half.rs", &other)], &[], &[("lib.rs".to_string(), at)], Lost::default()).is_ok()
    };
    assert!(two("mod half; use crate::half::f16;"));
    assert!(!two("mod half;"));
}

/// A default in braces for a const parameter is no body of the type. All of the type goes, with the call that writes constants and impls for it.
#[test]
fn a_default_in_braces_is_no_body() {
    let code = "struct Enc; struct Iso<const C: §Enc = { Enc::new() }>; \
                macro_rules! consts { ($($(#[$doc:meta])* $vis:vis const $name:ident = $format:expr;)*) => {$( const $name: Enc = $format.encode(); impl Iso<$name> { $(#[$doc])* $vis const $name: Self = Self; } )*}; } \
                consts! { #[doc = \"a\"] pub const DEFAULT = Config::DEFAULT; #[doc = \"b\"] pub const OTHER = Config::OTHER; } fn f() {}";
    let rule = "macro_rules! consts { ($($(#[$doc:meta])* $vis:vis const $name:ident = $format:expr;)*) => {$( const $name: Enc = $format.encode(); impl Iso<$name> { $(#[$doc])* $vis const $name: Self = Self; } )*}; }";
    assert_eq!(left(code).unwrap(), format!("struct Enc; {rule} fn f() {{}}"));
}
