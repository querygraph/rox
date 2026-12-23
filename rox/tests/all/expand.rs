//! What a call of a macro stands for.
use rox::expand::{laid_out, macro_at, shown};
use rox::source::{string, text};

#[test]
fn names_and_repetitions() {
    let cases = [
        ("{ ($a:ident, $b:ty) => { struct $a($b); } }", "A, Vec<u8, B>", "struct A ( Vec < u8 , B > ) ;"),
        ("{ (a) => { 1 }; (b $x:tt) => { $x }; ($($x:tt)*) => { 3 $($x)* } }", "b (c d)", "( c d )"),
        ("{ (a) => { 1 }; (b $x:tt) => { $x }; ($($x:tt)*) => { 3 $($x)* } }", "b c d", "3 b c d"),
        ("{ ($($a:ident => $b:expr),* $(,)?) => { $(fn $a() { $b })* } }", "a => x(1, 2), b => y + 1,", "fn a ( ) { x ( 1 , 2 ) } fn b ( ) { y + 1 }"),
        ("{ ($($a:ident),*) => { [$($a),*] } }", "", "[ ]"),
        (
            "{ ($($(#[$m:meta])* $v:vis $n:ident;)*) => { $($(#[$m])* $v fn $n();)* } }",
            "#[a(b)] #[c = 1] pub(crate) x; y;",
            "# [ a ( b ) ] # [ c = 1 ] pub ( crate ) fn x ( ) ; fn y ( ) ;",
        ),
        (
            "{ ($t:ty: $($n:literal)+) => { $(impl A<$n> for $t {})+ } }",
            "&'a mut dyn Fn(u8) -> [u8; 2]: 1 -2",
            "impl A < 1 > for & 'a mut dyn Fn ( u8 ) -> [ u8 ; 2 ] { } impl A < - 2 > for & 'a mut dyn Fn ( u8 ) -> [ u8 ; 2 ] { }",
        ),
        (
            "{ ($($i:item)*) => { $($i)* } }",
            "#[a] pub struct A; const B: [u8; 1] = { [1] }; a::b! { c } fn f() {}",
            "# [ a ] pub struct A ; const B : [ u8 ; 1 ] = { [ 1 ] } ; a :: b ! { c } fn f ( ) { }",
        ),
        // Marks that the compiler reads as one.
        ("{ ($o:tt) => { 1 }; ($a:tt $b:tt) => { 2 } }", "<<", "1"),
        ("{ ($n:ident = $($o:tt)*) => { 1 }; ($($o:tt)*) => { 2 } }", "f == 3", "2"),
        ("{ (&& $a:ident) => { 1 }; ($($o:tt)*) => { 2 } }", "&&a", "1"),
        ("{ ($p:path) => { $crate::x::<$p>() } }", "a::B<C>", "crate :: x :: < a :: B < C > > ( )"),
        ("{ ($($a:ident: $($b:ident)*),*) => { $($($a.$b)*;)* } }", "x: y z, w:", "x . y x . z ; ;"),
        // The names of a macro in it stay for that one.
        (
            "{ ($a:ident $($b:ident)*) => { macro_rules! $a { ($c:ident $($d:ident)*) => { $c $a $($d)* $($b)* } } } }",
            "x y z",
            "macro_rules ! x { ( $ c : ident $ ( $ d : ident ) * ) => { $ c x $ ( $ d ) * y z } }",
        ),
    ];
    for (rules, given, made) in cases {
        assert_eq!(shown(rules, given).as_deref(), Some(made), "{rules} {given}");
    }
}

#[test]
fn what_no_arm_takes() {
    for (rules, given) in [("{ ($a:ident) => { $a } }", "1"), ("{ ($($a:ident),+) => { } }", ""), ("{ (a) => }", "a"), ("{ ($a:ident) => { } }", "a b")] {
        assert_eq!(shown(rules, given), None, "{rules}");
    }
}

/// A macro's calls replaced by what they write.
#[test]
fn laid_out_calls() {
    let of = |code: &str| laid_out(&[("a.rs".to_string(), text(code))], "all").map(|files| string(&files[0].1));
    let rules = "macro_rules! all { ($t:ident $($x:tt)*) => { impl $t { fn f() -> u8 { let y = 1 >> 2; $($x)* } } }; }";
    let first = "impl A { fn f () -> u8 { let y = 1 >> 2 ; 3 } }";
    assert_eq!(
        of(&format!("{rules} all!(A 3); all! {{\n B 4 }} fn g() {{}}")).unwrap(),
        format!("{rules} {first} {}\n fn g() {{}}", first.replace("A {", "B {").replace("3", "4"))
    );
    // In a body, where it writes something else, with the macro's own name, or where brackets would be needed.
    for code in ["fn g() { all!(A 3); }", "all!(A y);", "all!(3 A);"] {
        assert_eq!(of(&format!("{rules} {code}")), None, "{code}");
    }
    assert_eq!(of("macro_rules! all { ($e:expr) => { const A: u8 = $e * 2; } } all!(1 + 2);"), None);
    assert_eq!(of("macro_rules! all { () => { } } macro_rules! all { () => { } } all!();"), None);
    // What was given as a type isn't the word that it was for another macro. A comment can be an attribute.
    for (rules, call) in [
        ("($n:ident $t:ty) => { fn $n() { inner!($t) } }", "all!(a B);"),
        ("($(#[$m:meta])* $n:ident) => { $(#[$m])* fn $n() {} }", "all! { /// Says\n a }"),
        ("($n:ident) => { inner! { /// Says\n $n } }", "all!(a);"),
        ("($n:ident) => { macro_rules! $n { () => { $crate::f() } } }", "all!(a);"),
    ] {
        assert_eq!(of(&format!("macro_rules! all {{ {rules} }} {call}")), None, "{rules}");
    }
    assert!(of("macro_rules! all { ($n:ident $t:tt) => { fn $n() { inner!($t) } } } all!(a B);").is_some());
    let at = rules.find("impl").unwrap();
    assert_eq!((macro_at(&text(rules), at).as_deref(), macro_at(&text(&format!("fn f() {{}} {rules}")), 3)), (Some("all"), None));
}

/// Only a macro that a call must mean is laid out.
#[test]
fn which_macro_is_laid_out() {
    let of = |name: &str, here: &str, there: &str| {
        let files = [("a.rs", here), ("b.rs", there)].map(|(name, code)| (name.to_string(), text(code)));
        laid_out(&files, name).map(|files| string(&files[0].1))
    };
    let rules = |name: &str| format!("macro_rules! {name} {{ () => {{ struct A; }} }}");
    let all = &rules("all");
    assert_eq!(of("all", "all!();", all).as_deref(), Some("struct A ;"));
    assert_eq!(of("all", "use crate::all; all!();", all).as_deref(), Some("use crate::all; struct A ;"));
    // A file's own that stands before it, whatever there is elsewhere.
    assert_eq!(of("all", &format!("{all} mod m {{ all!(); }}"), all), Some(format!("{all} mod m {{ struct A ; }}")));
    for (name, here, there) in [
        ("all", "use crate::o::every as all; all!();".to_string(), all.clone()),
        ("all", "use other::all; all!();".to_string(), all.clone()),
        ("all", "use crate::p::*; all!();".to_string(), format!("{all} mod p {{ pub(crate) use crate::o::every as all; }}")),
        ("all", format!("{all} #[macro_use] mod b; all!();"), all.clone()),
        ("all", "use crate::*; all!();".to_string(), format!("{all} pub(crate) use other::*;")),
        ("all", "use other::*; all!();".to_string(), all.clone()),
        ("all", format!("all!(); mod m {{ {all} }}"), all.clone()),
        ("all", format!("mod m {{ {all} }} all!();"), all.clone()),
        ("thread_local", "thread_local!();".to_string(), rules("thread_local")),
        ("all", "all!();".to_string(), format!("{all} macro_rules! make {{ ($n:ident) => {{ macro_rules! $n {{ () => {{}} }} }} }}")),
        ("all", "#[macro_use] extern crate other; all!();".to_string(), all.clone()),
    ] {
        assert_eq!(of(name, &here, &there), None, "{here}");
    }
}
