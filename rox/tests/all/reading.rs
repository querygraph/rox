//! What Rox reads in a file: functions, conditions and rules.

use rox::conditions::{as_module, libraries, settled, unwrapped, without_tests};
use rox::explain::{failure, kept};
use rox::file::outline;
use rox::krate::Crate;
use rox::krate::{Visible, find};
use rox::report::Place;
use rox::rules::{likely_measure, promise, read, structs};
use rox::source::{Copy, functions, loops, string, text};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

fn names(code: &str) -> Vec<String> {
    functions(&text(code)).into_iter().map(|f| f.name).collect()
}

fn lines(code: &str) -> Vec<usize> {
    code.split('\n').map(|line| line.chars().count()).collect()
}

fn squeezed(code: &[char]) -> String {
    string(code).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn names_say_what_a_function_is_in() {
    let code = "fn a() {} mod m { impl<T: Fn(u8) -> u8> Tr<T> for S<T> where T: Copy { fn b(&self) { fn c() {} } } }
        trait T { fn none(&self); fn d() {} } impl fmt::Display for &P { fn e() {} }";
    assert_eq!(names(code), ["a", "m::S::b", "m::S::b::c", "T::d", "P::e"]);
}

#[test]
fn text_is_not_code() {
    let code = r##"
        // fn no() {}
        /* fn no() { /* } */ fn no() {} */
        fn a<'a>(x: &'a str) -> char { let _ = r#"fn no() { ""#; let _ = "\"fn no() {"; '{' }
        macro_rules! m { () => { fn no() {} } }
        fn b(f: fn(u8) -> u8) { let _ = b'\''; }"##;
    assert_eq!(names(code), ["a", "b"]);
    assert!(functions(&text("fn no() { \"")).len() < 2, "text that never ends");
}

#[test]
fn type_parameters() {
    let code = "fn a<'a>(x: &'a u8) {} fn b<T>(x: T) {} fn c<const N: usize>() {} fn d(x: impl Copy) {} impl<T> S<T> { fn e() {} }";
    let found: Vec<bool> = functions(&text(code)).iter().map(|f| f.generic).collect();
    assert_eq!(found, [false, true, false, true, true]);
}

#[test]
fn tests_are_left_out() {
    let code = "fn a() {}\n#[cfg(test)]\nmod t {\n fn no() {}\n}\n#[test]\nfn no() {}\nfn b() {}\n";
    let cut = string(&without_tests(&text(code)));
    assert_eq!(names(&cut), ["a", "b"]);
    assert_eq!(lines(&cut), lines(code));
}

/// `m!()` would need a rule for nothing.
#[test]
fn a_macro_that_is_given_only_tests_keeps_them() {
    let cut = |code: &str| string(&without_tests(&text(code)));
    let code = "m!(\n #[test]\n #[ignore]\n fn a() -> Result<(), u8> { b(); }\n #[cfg(test)] mod t { fn no() {} }\n);";
    assert_eq!(cut(code).split_whitespace().collect::<Vec<_>>().join(" "), "m!( #[test] fn a() { } #[cfg(test)] mod t { } );");
    assert_eq!((cut(code).len(), lines(&cut(code))), (code.len(), lines(code)));
    // Here the macro still has something, and a macro's own rules aren't a call.
    assert_eq!(cut("m!( #[test] fn a() {} fn b() {} );").split_whitespace().collect::<String>(), "m!(fnb(){});");
    assert_eq!(cut("macro_rules! m { #[test] fn a() {} }").split_whitespace().collect::<String>(), "macro_rules!m{}");
}

#[test]
fn first_words() {
    let code = "#[inline] pub(crate) const unsafe fn a() {} extern \"C\" fn b() {} async fn c() {}";
    let found: Vec<&str> = functions(&text(code)).iter().map(|f| &code[f.start..f.start + 6]).collect();
    assert_eq!(found, ["pub(cr", "extern", "async "]);
}

#[test]
fn rattle_names() {
    let found = functions(&text("mod m { impl<T> S<T> { fn a() {} } fn b() {} } impl D for S { fn c() {} }"));
    let found: Vec<(&str, &str)> = found.iter().map(|f| (f.rattle.as_str(), f.owner.as_str())).collect();
    assert_eq!(found, [("m-impl-S-a", "S"), ("m-b", ""), ("", "S")]);
}

#[test]
fn loop_names() {
    let code = text("fn a() { while low < high { for &x in xs { } } 'scan: loop { } while let Some(y) = z { } }");
    let found: Vec<String> = loops(&code, &functions(&code)[0]).into_iter().map(|l| l.name).collect();
    assert_eq!(found, ["loop-low", "loop-x", "scan", "loop-y"]);
}

#[test]
fn positions_in_a_copy() {
    let code = "one two\nthree four";
    let copy = Copy::new(&text(code), vec![(0, "#! ".into()), (4, "XX ".into()), (14, "YY ".into())]);
    let made = string(&copy.text);
    assert_eq!(made, "#! one XX two\nthree YY four");
    for word in ["one", "two", "three", "four"] {
        let (line, text) = made.split('\n').enumerate().find(|(_, l)| l.contains(word)).unwrap();
        assert_eq!(copy.original(line + 1, text.find(word).unwrap() + 1), code.find(word).unwrap());
    }
}

fn settle(code: &str, features: &[&str]) -> String {
    let features: Vec<String> = features.iter().map(|f| f.to_string()).collect();
    let found = settled(&text(code), &features, &["keeps".to_string()].into());
    assert_eq!(lines(&string(&found)), lines(code));
    squeezed(&found)
}

#[test]
fn conditions_on_items() {
    assert_eq!(settle("#[cfg(windows)]\n#[inline] pub fn a() { x; }\n#[cfg(not(windows))] pub fn a() {}", &[]), "pub fn a() {}");
    let code = "#[cfg(feature = \"std\")] use std::{a, b}; #[cfg(all(unix, any(feature = \"x\", target_pointer_width = \"32\")))] mod m;";
    assert_eq!(settle(code, &["std"]), "use std::{a, b};");
    assert_eq!(settle("#[cfg(docsrs)] const A: [u8; 2] = { [1; 2] }; const B: u8 = 1;", &[]), "const B: u8 = 1;");
}

#[test]
fn what_belongs_to_an_item_goes_with_it() {
    let code = "fn a() {}\n/// Of b.\n#[doc = \"[x]\"] #[inline]\n#[cfg(doctest)]\n#[must_use] pub struct B;";
    assert_eq!(settle(code, &[]), "fn a() {}");
    assert_eq!(settle("#![allow(x)]\n//@ panics only when a\n#[cfg(windows)] fn b() {} #[inline] fn c() {}", &[]), "#![allow(x)] #[inline] fn c() {}");
    assert_eq!(
        settle("const A: [u8; 1] = [1]; #[a] const B: [u8; 1] = #[cfg(windows)] [1];", &[]),
        "const A: [u8; 1] = [1]; #[a] const B: [u8; 1] = #[cfg(windows)] [1];"
    );
    let made = as_module(&text("#[cfg(x)] #[macro_use] extern crate std; use a::b;"), true, &[]);
    assert_eq!(squeezed(&made), "use a::b;");
    let made = as_module(&text("extern crate core as std; use std::fmt; extern crate core as other;"), true, &[]);
    assert_eq!(squeezed(&made), "use std::fmt; extern crate core as other;");
}

#[test]
fn a_condition_on_a_whole_file() {
    assert_eq!(settle("#![allow(x)]\n#![cfg(feature = \"a\")]\nuse a::b; fn f() {}", &[]), "");
    assert_eq!(settle("#![cfg(feature = \"a\")]\nuse a::b; fn f() {}", &["a"]), "use a::b; fn f() {}");
    assert_eq!(settle("fn g() {} mod m { #![cfg(windows)] fn f() {} } fn h() {}", &[]), "fn g() {} fn h() {}");
    assert_eq!(settle("fn g() {} mod m { #![cfg(unix)] fn f() {} } fn h() {}", &[]), "fn g() {} mod m { fn f() {} } fn h() {}");
}

#[test]
fn conditions_on_attributes() {
    assert_eq!(settle("#[cfg_attr(feature = \"p\", no_panic)] fn a() {}", &[]), "fn a() {}");
    assert_eq!(settle("#[cfg_attr(unix, derive(Clone, Copy))] struct A;", &[]), "#[ derive(Clone, Copy) ] struct A;");
}

#[test]
fn conditions_in_code() {
    assert_eq!(
        settle("fn f() { if cfg!(windows) && a { b } else { cfg!(all(unix, feature = \"x\")) } }", &["x"]),
        "fn f() { if false && a { b } else { true } }"
    );
    for code in ["cfg!(version(\"1.2\"))", "std::cfg!(unix)", "cfg!($x)", "cfg!()", "cfg!("] {
        assert_eq!(settle(code, &[]), code);
    }
}

#[test]
fn conditions_on_statements() {
    let code = "fn f() { a(1); #[cfg(windows)] self.b(x, (y >> 3) as u8); #[cfg(windows)] z = S { a: 1 }; #[cfg(unix)] c(); d() }";
    assert_eq!(settle(code, &[]), "fn f() { a(1); c(); d() }");
    for (code, left) in [
        ("f(#[cfg(windows)] a, b);", "f( b);"),
        ("f(#[cfg(windows)] g(1).h, b);", "f( b);"),
        ("f(a, #[cfg(windows)] unsafe { b.c });", "f(a, );"),
        ("f(a, #[cfg(windows)] unsafe { b.c }, d);", "f(a, d);"),
        ("#[cfg(windows)] unsafe { a.b() }.c(d); e()", "e()"),
        ("#[cfg(windows)] unsafe { a } b", "b"),
        ("match x { #[cfg(windows)] A(..) if a => b(1, 2), _ => c }", "match x { _ => c }"),
        ("match x { #[cfg(windows)] A => { b } _ => c }", "match x { _ => c }"),
        ("S { #[cfg(windows)] a: 1 };", "S { };"),
        ("struct A { #[cfg(windows)] x: Map<u8, Fn(u8) -> u8>, y: u8 }", "struct A { y: u8 }"),
        ("enum A { #[cfg(windows)] X(u8), Y }", "enum A { Y }"),
        ("fn f() { #[cfg(windows)] if a(|| {}) {} else if let B { c } = d {} else { e } b(); }", "fn f() { b(); }"),
        ("fn f() { #[cfg(windows)] if a { return b; } c }", "fn f() { c }"),
        ("fn f() { #[cfg(windows)] match a { _ => b } #[cfg(unix)] match a { _ => c } }", "fn f() { match a { _ => c } }"),
        ("fn f() { #[cfg(windows)] a(b) }", "fn f() { }"),
        ("#[cfg(windows)] std::thread_local! { a } struct B;", "struct B;"),
        ("#[cfg(windows)] m!(a, b); struct B;", "struct B;"),
        ("[#[cfg(windows)] m!(a, b), m!(c)]", "[ m!(c)]"),
        ("#[cfg(windows)] a::b::<C, D<E>>(f); g()", "g()"),
        ("macro_rules! m { () => { #[cfg(windows)] { a } } }", "macro_rules! m { () => { { } } }"),
        ("macro_rules! m { ($($i:item)*) => { $( #[cfg(windows)] #[b] $i )* a } }", "macro_rules! m { ($($i:item)*) => { a } }"),
        ("macro_rules! m { ($($i:ident),+) => { $( #[cfg(windows)] pub use a::$i; )+ } }", "macro_rules! m { ($($i:ident),+) => { } }"),
    ] {
        assert_eq!(settle(code, &[]), left);
    }
    for code in ["#[cfg(windows)] $item", "#[cfg(windows)] $(#[$a])* pub struct A;"] {
        assert_eq!(settle(code, &[]), code);
    }
}

#[test]
fn the_macro_cfg_if() {
    let three = |a: &str| {
        format!("cfg_if::cfg_if! {{ if #[cfg({a})] {{ fn a() {{}} }} else if #[cfg(feature = \"x\")] {{ fn b() {{}} }} else {{ fn c() {{}} }} }} fn d() {{}}")
    };
    assert_eq!(settle(&three("unix"), &[]), "fn a() {} fn d() {}");
    assert_eq!(settle(&three("windows"), &["x"]), "fn b() {} fn d() {}");
    assert_eq!(settle(&three("windows"), &[]), "fn c() {} fn d() {}");
    assert_eq!(settle("cfg_if! { if #[cfg(windows)] { fn a() {} } } fn d() {}", &[]), "fn d() {}");
    assert_eq!(settle("cfg_if! { if #[cfg(unix)] { cfg_if! { if #[cfg(windows)] { a } else { #[cfg(windows)] fn b() {} fn c() {} } } } }", &[]), "fn c() {}");
    for code in [
        three("version(\"1\")"),
        "macro_rules! cfg_if { () => {} } cfg_if! { if #[cfg(unix)] { a } }".to_string(),
        "cfg_if! { a }".to_string(),
        "cfg_if! {".to_string(),
    ] {
        assert_eq!(settle(&code, &[]), code);
    }
}

#[test]
fn conditions_that_stay() {
    for code in [
        "macro_rules! m { ($w:literal) => { #[cfg(target_os = $w)] fn a() {} } }",
        "m!(u8 #[cfg(unix)]);",
        "m! { #[cfg(windows)] fn a() {} #[cfg(windows)] b c; }",
        "#[cfg(version(\"1.2\"))] fn a() {}",
        "#[cfg(",
    ] {
        assert_eq!(settle(code, &[]), code);
    }
}

#[test]
fn names_of_the_standard_library() {
    let module = |code: &str, is_root| squeezed(&as_module(&text(code), is_root, &libraries(&text("extern crate alloc; extern crate core as other;"))));
    let code = "#![no_std] extern crate alloc; use core::fmt; fn f(x: ::core::u8) { a::core::b(); alloc::vec![] }";
    assert_eq!(module(code, true), "use std ::fmt; fn f(x: ::std ::u8) { a::core::b(); std ::vec![] }");
    // Inside a group, it is a module of what comes before.
    let code = "use alloc::{fmt::{self, Write}, alloc::{dealloc, Layout}, vec::Vec}; use {core::fmt, a::core::b}; fn f() { alloc::f(); }";
    let made = "use std ::{fmt::{self, Write}, alloc::{dealloc, Layout}, vec::Vec}; use {std ::fmt, a::core::b}; fn f() { std ::f(); }";
    assert_eq!(module(code, false), made);
    assert_eq!(module("#[rustfmt::skip] mod a;", false), "mod a;");
    assert_eq!(module("mod core; use core::x;", false), "mod core; use core::x;");
    assert_eq!(module("use crate::alloc::a; use crate::core::b; f(x::crate::alloc::c);", false), "use std ::a; use crate::core::b; f(x::crate::alloc::c);");
}

/// The clause of each rule, then why each other one can't be read.
fn clauses(code: &str) -> Vec<String> {
    let code = text(code);
    let (rules, wrong) = read(&code, &functions(&code), &structs([code.as_slice()]));
    rules.into_iter().flatten().map(|r| r.clause).chain(wrong.into_iter().map(|(_, why)| why)).collect()
}

fn one(rule: &str, signature: &str, returns: &str) -> String {
    let code = format!("struct P {{ x: u32, pub y: i32 }}\n//@ {rule}\n#[inline]\npub fn f({signature}) -> {returns} {{}}");
    let found = clauses(&code);
    assert_eq!(found.len(), 1, "{found:?}");
    found.into_iter().next().unwrap()
}

#[test]
fn rules_in_antt() {
    for (rule, signature, returns, expected) in [
        ("panics only when a + b * 2 < 9 || a == 1 && !(b != 2)", "a: usize, b: usize", "bool", "(((a + (b * 2)) < 9) ⊎ ((a ≡ 1) × (¬ (b ≢ 2))))"),
        ("panics only when a > b", "a: usize, b: usize", "bool", "(b < a)"),
        ("ensures a == 1 ==> b == 2 ==> result", "a: usize, b: usize", "bool", "((a ≡ 1) → ((b ≡ 2) → (result ≡ true)))"),
        ("panics only when p.x == 0", "p: &'a P", "bool", "(p.now.x ≡ 0)"),
        ("panics only when p.x == 0", "p: &mut P", "bool", "(p.old.x ≡ 0)"),
        ("ensures new(p).x == old(p).x + 1", "p: &mut P", "bool", "(p.new.x ≡ (p.old.x + 1))"),
        ("panics only when i >= v.len()", "v: &[u8], i: usize", "bool", "((length v.now) ≤ i)"),
        ("panics only when p.y <= -1", "p: P", "bool", "(p.y ≤ℤ ((pos 0) -ℤ (pos 1)))"),
        ("ensures result == a - 1", "a: i32", "i32", "(result ≡ (a -ℤ (pos 1)))"),
        ("panics only when a == u128::MAX", "a: u128", "bool", "(a ≡ (340282366920938463463374607431768211455))"),
        ("panics only when a == i8::MIN || a == i8::MAX", "a: i8", "bool", "((a ≡ ((pos 0) -ℤ (pos 128))) ⊎ (a ≡ (pos 127)))"),
    ] {
        assert_eq!(one(rule, signature, returns), expected);
    }
}

/// `v[i]` past the end makes a rule say more, on whichever side it is. So nothing is proved because of it.
#[test]
fn elements_in_rules() {
    let (v, i) = ("(length v.now)", "i-each");
    let at = |i: &str| format!("(get_or v.now {i} 0)");
    for (rule, expected) in [
        ("v[0] == 1", format!("((0 < {v}) × ({} ≡ 1))", at("0"))),
        ("!(v[0] == 1)", format!("(¬ ((0 < {v}) → ({} ≡ 1)))", at("0"))),
        ("1 < v[0] + 1", format!("((0 < {v}) × (1 < ({} + 1)))", at("0"))),
        ("n < v.len() && v[n] == 1", format!("((n < {v}) × ({} ≡ 1))", at("n"))),
        ("n < v.len() || v[n] == 1", format!("((n < {v}) ⊎ ((n < {v}) × ({} ≡ 1)))", at("n"))),
        // The left side doesn't say that `n` is in range, so the right side has to.
        ("v[n] == 1 ==> v[n] == 2", format!("(((n < {v}) → ({} ≡ 1)) → ((n < {v}) × ({} ≡ 2)))", at("n"), at("n"))),
        ("!(v[n] == 1 ==> v[n] == 2)", format!("(¬ (((n < {v}) × ({} ≡ 1)) → ({} ≡ 2)))", at("n"), at("n"))),
        ("forall|i| i < v.len() ==> v[i] <= n", format!("(({i} : ℕ) → (({i} < {v}) → ({} ≤ n)))", at(i))),
        ("forall|i| i < n ==> v[i] <= n", format!("(({i} : ℕ) → (({i} < n) → (({i} < {v}) × ({} ≤ n))))", at(i))),
        ("exists|i| i < v.len() && v[i] == n", format!("(({i} : ℕ) × (({i} < {v}) × ({} ≡ n)))", at(i))),
        ("forall|i, j| i < j ==> n > i", format!("(({i} : ℕ) → ((j-each : ℕ) → (({i} < j-each) → ({i} < n))))")),
        ("b[0] && n > 0", "(((0 < (length b.now)) × ((get_or b.now 0 false) ≡ true)) × (0 < n))".to_string()),
    ] {
        assert_eq!(one(&format!("ensures {rule}"), "v: &[u8], n: usize, b: &[bool; 4]", "u8"), expected, "{rule}");
    }
    for rule in ["v[n] == 1 == (n == 1)", "v[0..1] == 1", "p[0] == 1", "n[0] == 1", "forall|| n == 1", "(forall|i| i < n) && i < n", "v[n - 1] == 1"] {
        let found = one(&format!("ensures {rule}"), "v: &[u8], n: usize, p: &[P]", "u8");
        assert!(!found.contains(['≡', '<', '×']), "{rule}: {found}");
    }
}

#[test]
fn rules_that_we_refuse() {
    for (rule, signature) in [
        ("panics only when a - b == 0", "a: u8, b: u8"),
        ("panics only when a < b", "a: u8, b: i8"),
        ("panics only when a / b == 0", "a: u8, b: u8"),
        ("panics only when a", "a: u8"),
        ("panics only when a.z == 1", "a: P"),
        ("panics only when c == 1", "a: u8"),
        ("ensures a == 1", "a: &mut u8"),
        ("panics only when a == 1 }", "a: u8"),
        ("panics only when a < 1.5", "a: f64"),
        ("always a", "a: u8"),
    ] {
        let found = one(rule, signature, "bool");
        assert!(!found.contains(['≡', '≤', '<', 'ℤ']), "{rule}: {found}");
    }
}

#[test]
fn what_an_unsafe_function_requires() {
    let code = |rule: &str, start: &str| clauses(&format!("//@ {rule}\n{start} fn f(v: &[u8], i: usize, t: &mut u8) {{}}"));
    assert_eq!(code("requires i < v.len()", "pub unsafe"), ["(i < (length v.now))"]);
    assert_eq!(code("requires t > 0", "unsafe extern \"C\""), ["(0 < t.old)"]);
    for (rule, start) in [("requires i < v.len()", "pub"), ("requires new(t) > 0", "unsafe"), ("requires result == 1", "unsafe")] {
        let found = code(rule, start);
        assert!(found.len() == 1 && !found[0].contains(['≤', '<']), "{rule}: {found:?}");
    }
}

#[test]
fn invariants() {
    let code = "fn f(v: &[u8]) {\n let mut i = 0;\n //@ invariant i <= v.len()\n while i < v.len() { i += 1; }\n}";
    assert_eq!(clauses(code), ["(now.i ≤ (length now.v.now))"]);
    assert!(clauses("fn f() { let _ = \"\n//@ ensures\n\"; }").is_empty(), "a rule in a string");
}

#[test]
fn measures_that_a_condition_suggests() {
    for (condition, expected) in [
        ("low < high", Some("(now.high - now.low)")),
        ("b != 0", Some("now.b")),
        ("i < v.len() && v[i] != 0", Some("((length now.v) - now.i)")),
        ("i <= 9", Some("((9 + 1) - now.i)")),
        ("n > 1", Some("(now.n - 1)")),
        ("next()", None),
        ("s < 9", None),
        ("let Some(x) = it", None),
    ] {
        let code = text(&format!("fn f(v: &mut [u8], s: i32) {{ while {condition} {{ }} }}"));
        let function = &functions(&code)[0];
        let a_loop = &loops(&code, function)[0];
        assert_eq!(likely_measure(a_loop, &code, function, &vec![]).as_deref(), expected, "{condition}");
    }
}

const PROMISED: &str = "struct In { x: u8 }\nstruct Out { i: In }\n//@ ensures result == o.i.x\nfn f(o: &Out) -> u8 { o.i.x }\nfn g() {}";

pub fn promises(code: &str) -> Vec<Option<Value>> {
    let code = text(code);
    let (found, fields) = (functions(&code), structs([code.as_slice()]));
    let (rules, _) = read(&code, &found, &fields);
    found.iter().zip(rules).map(|(f, rules)| promise(&code, f, &rules, &fields)).collect()
}

#[test]
fn a_promise_covers_the_types_that_it_leads_to() {
    let first = promises(PROMISED);
    let types: Vec<&String> = first[0].as_ref().unwrap()["types"].as_object().unwrap().keys().collect();
    assert_eq!(types, ["In", "Out"]);
    assert_eq!(first[1], None);
    for (old, new) in [("{ x: u8 }", "{ x: u8, y: u8 }"), ("== o.i.x", "<= o.i.x"), ("fn f(o", "pub fn f(o")] {
        assert_ne!(promises(&PROMISED.replacen(old, new, 1))[0], first[0], "{new}");
    }
    let changed = PROMISED.replace("{ o.i.x }", "{ let a = o.i.x; a }").replace("fn f(o", "fn  f( o");
    assert_eq!(promises(&changed)[0], first[0], "the body and the layout are free");
    assert_eq!(promises(&PROMISED.replace('\n', "\r\n")), first, "so are line endings");
}

/// People keep these digests in their projects, so another version of Rox has to give the same ones.
#[test]
fn a_digest_never_changes() {
    let found = promises("struct É { x: u8 }\n//@ panics only when é.x == 0\npub fn f(é: &É) -> u8 { 1 }");
    assert_eq!(found[0].as_ref().unwrap()["digest"], "a4e7407379f0ea28341308f057c72a41fc8afed746c1290dab4db51b3f1ab6fe");
}

#[test]
fn an_outline_has_places_in_bytes_and_ids_that_differ() {
    let code = "// é\nimpl A { fn f() {} }\nimpl B<u8> { fn f() {} }\nimpl B<u16> { fn f() {} }\n";
    let path = Path::new("/nowhere/a.rs");
    let visible = Visible::from([("/nowhere/a.rs".to_string(), code.to_string())]);
    let found = outline(&find(path, &visible).unwrap(), "a.rs").unwrap();
    let all = found["functions"].as_array().unwrap();
    assert_eq!(all.iter().map(|f| f["id"].as_str().unwrap()).collect::<Vec<_>>(), ["A::f", "B::f", "B::f#2"]);
    for f in all {
        let part = |key: &str| &code[f[key][0].as_u64().unwrap() as usize..f[key][1].as_u64().unwrap() as usize];
        assert_eq!((part("nameBytes"), part("bytes")), ("f", "fn f() {}"));
    }
}

/// A file that isn't built for this target isn't part of the crate.
#[test]
fn modules_for_other_targets() {
    let folder = crate::Folder::default();
    let root = folder.write("src/lib.rs", "#[cfg(windows)]\nmod other;\ncfg_if::cfg_if! { if #[cfg(unix)] { mod ours; } else { mod theirs; } }\nmod plain;\n");
    for name in ["other", "ours", "theirs", "plain"] {
        folder.write(&format!("src/{name}.rs"), "");
    }
    folder.write("Cargo.toml", "[package]\nname = \"a\"\nedition = \"2024\"\n");
    let names: Vec<String> = rox::krate::find(&root, &Default::default()).unwrap().files.into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["lib.rs", "ours.rs", "plain.rs"]);

    // Also in a macro that hands on what it gets.
    let code = "macro_rules! on { ($($i:item)*) => { $(#[cfg(unix)] $i)* } } macro_rules! off { ($($i:item)*) => { $(#[cfg(windows)] $i)* } }
        on! { mod ours; #[cfg_attr(unix, path = \"plain.rs\")] mod sys; } off! { mod theirs; }";
    folder.write("src/lib.rs", code);
    let of = rox::krate::find(&root, &Default::default()).unwrap();
    let names: Vec<&str> = of.files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!((names, of.places), (vec!["lib.rs", "ours.rs", "plain.rs"], vec![("plain.rs".to_string(), "sys.rt".to_string())]));
}

/// `#[path]` gives a module a file of another name. Its marked copy goes where Rattle looks for the module.
#[test]
fn modules_with_a_path() {
    let folder = crate::Folder::default();
    let root = folder.write("src/lib.rs", "#[path = \"runtime.rs\"]\npub mod private;\nmod a;\n");
    folder.write("src/runtime.rs", "mod inner;\n");
    folder.write("src/inner.rs", "");
    folder.write("src/a/mod.rs", "#[cfg(unix)]\n#[path = \"../shared/b.rs\"]\nmod b;\n");
    folder.write("src/shared/b.rs", "");
    folder.write("Cargo.toml", "[package]\nname = \"a\"\nedition = \"2024\"\n");
    let found = rox::krate::find(&root, &Default::default()).unwrap();
    let names: Vec<(&str, String)> = found.files.iter().map(|(n, _)| (n.as_str(), found.marked_name(n))).collect();
    let expected = [("lib.rs", "lib.rt"), ("runtime.rs", "private.rt"), ("inner.rs", "private/inner.rt"), ("a/mod.rs", "a.rt"), ("shared/b.rs", "a/b.rt")];
    assert_eq!(names, expected.map(|(n, m)| (n, m.to_string())));
    let shown: String = rox::krate::without_paths(&found.files[0].1).iter().collect();
    assert_eq!(shown.split_whitespace().collect::<Vec<_>>().join(" "), "pub mod private; mod a;");
}

/// `#[path]` can lead out of `src`, but not out of the crate.
#[test]
fn a_module_beside_src() {
    let folder = crate::Folder::default();
    folder.write("Cargo.toml", "[package]\nname = \"a\"\nedition = \"2024\"\n");
    let root = folder.write("src/lib.rs", "#[path = \"../more/b.rs\"]\nmod b;\n");
    folder.write("more/b.rs", "");
    let names: Vec<String> = rox::krate::find(&root, &Default::default()).unwrap().files.into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["lib.rs", "../more/b.rs"]);
    folder.write("src/lib.rs", "#[path = \"../steps\"]\nmod b;\n");
    folder.write("steps", "");
    assert!(rox::krate::find(&root, &Default::default()).is_err());
}

/// Rattle would look for the file of a module that is off. The attribute mustn't fall to the next item.
#[test]
fn a_module_that_is_off_is_not_looked_for() {
    let shown = |code: &str| rox::krate::without_off_modules(&rox::source::text(code), &["b".to_string()], &Default::default()).iter().collect::<String>();
    let code = "#[cfg(feature = \"a\")]\npub(crate) mod a;\n#[cfg(feature = \"b\")]\nmod b;\nmod c { fn f() {} }\n#[cfg(windows)] /* w */ mod w;\nfn d() {}\n";
    let made = shown(code);
    assert_eq!(made.split_whitespace().collect::<Vec<_>>().join(" "), "#[cfg(feature = \"b\")] mod b; mod c { fn f() {} } fn d() {}");
    assert_eq!((made.len(), made.lines().count()), (code.len(), code.lines().count()));
}

/// `mod inside { mod a; }` has its file in `inside/`, and so has a `#[path]` there.
#[test]
fn modules_inside_the_braces_of_another() {
    let folder = crate::Folder::default();
    folder.write("Cargo.toml", "[package]\nname = \"a\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    let root = folder.write("src/lib.rs", "mod one { mod two { pub mod a; } #[path = \"mod.rs\"] mod b; } mod c;");
    folder.write("src/one/two/a.rs", "");
    folder.write("src/one/mod.rs", "mod d;");
    folder.write("src/c.rs", "mod in_c { mod e; }");
    folder.write("src/one/d.rs", "");
    folder.write("src/c/in_c/e.rs", "");
    let found = rox::krate::find(&root, &Default::default()).unwrap();
    let names: Vec<&str> = found.files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["lib.rs", "one/two/a.rs", "one/mod.rs", "one/d.rs", "c.rs", "c/in_c/e.rs"]);
    assert_eq!(found.marked_name("one/mod.rs"), "one/b.rt");
}

/// Only `;` ends some items, and a `{` before it doesn't.
#[test]
fn a_test_only_import_goes_whole() {
    let cut = |code: &str| squeezed(&without_tests(&text(code)));
    assert_eq!(cut("#[cfg(test)] use a::{b, c}; fn f() {}"), "fn f() {}");
    assert_eq!(cut("#[cfg(test)] #[allow(x)] const A: T = T { a: 1 }; fn f() {}"), "fn f() {}");
    assert_eq!(cut("struct S { #[cfg(test)] a: u8, b: u8 } fn f() {}"), "struct S { b: u8 } fn f() {}");
}

/// `keeps` takes only whole items, and any other macro could read the `cfg` itself.
#[test]
fn a_condition_in_what_a_macro_gets() {
    assert_eq!(settle("keeps! { #[cfg(unix)] use a::b; #[cfg(windows)] use a::{c, d}; } fn f() {}", &[]), "keeps! { use a::b; } fn f() {}");
    let code = "reads! { #[cfg(windows)] use a::b; } fn f() {}";
    assert_eq!(settle(code, &[]), code);
}

#[test]
fn an_off_module_goes_with_all_before_it() {
    let code = "fn a() {}\n/// B\n#[cfg(windows)]\n#[allow(x)]\npub(in crate::a) mod b;\n#[cfg(windows)] pub(crate) mod c; pub mod d;";
    assert_eq!(squeezed(&rox::krate::without_off_modules(&text(code), &[], &Default::default())), "fn a() {} pub mod d;");
}

#[test]
fn a_wrapper_comes_off() {
    let macros = "macro_rules! on { ($($i:item)*) => { $(#[cfg(feature = \"a\")] #[cfg_attr(docsrs, doc(cfg(feature = \"a\")))] $i)* } }
        macro_rules! off { ($($i:item)*) => { $(#[cfg(not(feature = \"a\"))] $i)* } }
        macro_rules! both { ($($i:item)*) => { on! { $($i)* } } }
        macro_rules! more { ($($i:item)*) => { $(#[inline] $i)* } }";
    let of = Crate { features: vec!["a".to_string()], files: vec![("lib.rs".to_string(), text(macros))], ..Crate::default() };
    let left = |code: &str| {
        let made = unwrapped(&settled(&text(code), &of.features, of.wrappers()), of.hands_on());
        assert_eq!(made.len(), code.chars().count());
        string(&made).split_whitespace().collect::<Vec<_>>().join(" ")
    };
    assert_eq!(left("on! { mod a; on! { fn f() {} } } fn g() {}"), "mod a; fn f() {} fn g() {}");
    assert_eq!(left("#![crate_name = \"a\"] #![crate_type = \"rlib\"] #![allow(b)] fn f() {}"), "#![allow(b)] fn f() {}");
    assert_eq!(left("on!(mod a;); both! { mod b; } off! { mod c; } mod d;"), "mod a; mod b; mod d;");
    assert_eq!(
        left("pin_project! { #[cfg_attr(docsrs, doc(cfg(feature = \"b\")))] struct A { #[cfg(feature = \"b\")] a: u8 } }"),
        "pin_project! { struct A { #[cfg(feature = \"b\")] a: u8 } }"
    );
    // One that chooses what it writes by its attributes, one that takes only some items, and one that another crate brings.
    assert_eq!(left("pick! { #[cfg_attr(docsrs, inline)] 1 }"), "pick! { #[cfg_attr(docsrs, inline)] 1 }");
    let with = |code: &str| Crate { files: vec![("lib.rs".to_string(), text(code))], ..Crate::default() };
    assert!(with("macro_rules! some { ($(#[cfg(windows)] $i:item)*) => { $($i)* } }").hands_on().is_empty());
    let on = "macro_rules! on { ($($i:item)*) => { $($i)* } }";
    assert_eq!(with(&format!("{on} mod m {{ use other::on; }}")).hands_on().len(), 0);
    assert_eq!(with(&format!("{on} pub(crate) use on; mod m {{ use crate::on; }}")).hands_on().len(), 1);
    // Not one that adds something, nor one that is given to another macro.
    for same in ["more! { fn f() {} }", "other! { on! { mod a; } }", "other::on! { mod a; }", "#[doc = \"a\"] on! { mod a; }"] {
        assert_eq!(left(same), same);
    }
}

/// Without its `impl`'s method, a trait's default counts, so an emptied body would say something else.
#[test]
fn a_function_that_turns_itself_off() {
    let code = "trait T { fn f(&self) { panic!() } } impl T for A { fn f(&self) { #![cfg(windows)] } }";
    assert_eq!(string(&settled(&text(code), &[], &Default::default())), code);
}

#[test]
fn the_long_name_of_derive() {
    let of = |code: &str| string(&unwrapped(&text(code), &BTreeMap::new())).split_whitespace().collect::<Vec<_>>().join(" ");
    let code = "macro_rules! s { () => { #[::core::prelude::v1::derive(Clone)] #[cfg_attr(a, ::core::prelude::v1::derive(Copy))] struct A; } } #[std::prelude::v1::derive(Eq)] struct B;";
    assert_eq!(of(code), "macro_rules! s { () => { #[ derive(Clone)] #[cfg_attr(a, derive(Copy))] struct A; } } #[ derive(Eq)] struct B;");
    assert_eq!(of("mod a { pub(crate) use core::prelude::v1::derive; use b::C; } use ::std::prelude::v1::derive;"), "mod a { use b::C; }");
    // This has a place of its own, and no attribute is a call.
    for code in ["#[mine::prelude::v1::derive(A)] struct A;", "fn f() { ::core::prelude::v1::derive(1) }", "use core::prelude::v1::derive as made;"] {
        assert_eq!(of(code), code);
    }
}

#[test]
fn both_copies_are_about_the_c_library_that_cargo_builds_for() {
    let code =
        "#[cfg(target_env = \"gnu\")] pub fn a() {}\n#[cfg(not(target_env = \"gnu\"))] pub fn a() { gone() }\npub fn b() -> bool { cfg!(target_env = \"\") }";
    let seen = std::sync::Mutex::new(vec![]);
    let build = |crates: &rox::rattle::Crates| {
        seen.lock().unwrap().extend(crates.values().flat_map(|each| each.files.values().cloned()));
        Ok(crates.keys().map(|name| (name.clone(), crate::yes())).collect())
    };
    let top = crate::Folder::default();
    let made = |code: &str| std::sync::Arc::new(rox::krate::find(&top.write("src/lib.rs", code), &Default::default()).unwrap());
    let report = rox::check::check(made(code), &build, false, false).unwrap();
    assert!(report.refused.is_empty() && report.functions.len() == 2, "{:?}", report.refused);
    assert_eq!(report.target, "x86_64-unknown-linux-gnu");
    let first = std::mem::take(&mut *seen.lock().unwrap());
    assert!(first.len() > 1 && first.iter().all(|text| !text.contains("target_env") && !text.contains("gone") && text.contains("false")), "{first:?}");

    // A macro can read a `cfg` in its own way.
    let report = rox::check::check(
        made("macro_rules! own { ($($t:tt)*) => { $($t)* } }\nown! { a, #[cfg(target_env = \"gnu\")] b }\npub fn c() {}"),
        &build,
        false,
        false,
    )
    .unwrap();
    assert!(report.refused.is_empty());
    let then = std::mem::take(&mut *seen.lock().unwrap());
    assert!(then[0].contains("own! { a, #[cfg(target_abi = \"\"   )] b }"), "{}", then[0]);
    let report = rox::check::check(made("own! { #[cfg(any(target_env = \"musl\", target_env = \"\"))] b }\npub fn c() {}"), &build, false, false).unwrap();
    assert_eq!(report.refused.iter().map(|place| place.line).collect::<Vec<_>>(), [1], "that has no room for a name");
    // A variable of that name is nothing special.
    let report = rox::check::check(made("pub fn d() { let target_env = \"gnu\"; let _ = target_env; }"), &build, false, false).unwrap();
    assert!(report.refused.is_empty());
}

#[test]
fn a_crate_below_that_is_late_the_second_time() {
    let why = "Rattle failed without naming a place in the file.\nerror: a crate that this one uses is not proved\n";
    assert!(failure(why.to_string(), 5).ends_with("more than the 5 minutes that one step could take. Try `--minutes 25`."));
    assert_eq!(failure("Rattle failed.".to_string(), 5), "Rattle failed.");
}

#[test]
fn what_cannot_be_left_out_is_named_first() {
    let place = |line| Place { file: "int.rs".to_string(), line, message: "a constant that depends on a type parameter".to_string() };
    let why = "a macro here writes items with it";
    let one = "Rattle can't read int.rs line 7: a constant that depends on a type parameter. Rox can't leave that out: a macro here writes items with it (tuple.rs line 126).";
    assert_eq!(kept(&[place(7)], why, "tuple.rs", 126), one);
    assert!(kept(&[place(7), place(9)], why, "tuple.rs", 126).contains("parameter, and 1 more place. Rox can't"));
    assert!(kept(&[place(7), place(8), place(9)], why, "tuple.rs", 126).contains("parameter, and 2 more places. Rox can't"));
}

/// A module without a file makes a crate one that Rattle can't read. One that a macro of another file writes has its file beside the caller.
#[test]
fn modules_without_a_file() {
    let folder = crate::Folder::default();
    let root = folder.write("src/lib.rs", "#[cfg_attr(other, path = \"there/mod.rs\")]\nmod backend;\n");
    folder.write("Cargo.toml", "[package]\nname = \"a\"\nedition = \"2024\"\n");
    let found = rox::krate::find(&root, &Default::default()).unwrap();
    assert_eq!(found.unread, "the file of its module `backend` isn't there");

    // As in `serde_core`.
    folder.write("src/lib.rs", "#[macro_use]\nmod root;\nroot!();\n");
    folder.write("src/root.rs", "macro_rules! root { () => { pub mod de; }; }\n");
    folder.write("src/de/mod.rs", "pub fn one() {}\n");
    let found = rox::krate::find(&root, &Default::default()).unwrap();
    let names: Vec<&str> = found.files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!((found.unread.as_str(), names), ("", vec!["lib.rs", "root.rs", "de/mod.rs"]));
}
