//! `needing`: what a type lacks once it has lost a trait.
use rox::needing::{Given, Gone, needing};
use rox::source::{Token, text, tokens};
use rox::without::{Lost, without_from};
use std::collections::BTreeSet;

fn lost(name: &str, of: &str) -> (String, String, String) {
    (name.to_string(), of.to_string(), "*".to_string())
}

#[test]
fn what_a_lost_trait_takes_along() {
    // Some type has lost `Own`, and we don't know which.
    let of = |code: &str| {
        let (text, mut gone) = (text(code), Gone::from([lost("Own", "*")]));
        let items: Vec<Token> = tokens(&text);
        let methods: BTreeSet<String> =
            needing(&[&items], &mut gone, &Given::new([text.as_slice()].into_iter(), [].into_iter())).into_iter().map(|(_, name)| name).collect();
        let names: std::collections::BTreeSet<String> = gone.into_iter().map(|(name, ..)| name).collect();
        [names, methods].map(|all| all.into_iter().collect::<Vec<_>>().join(" "))
    };
    assert_eq!(of("use a::Own; impl Own for A { fn f(&self) {} } fn g(r: &A) { r.f() }"), ["Own", ""]);
    assert_eq!(of("trait Via { fn k(&self); fn new(); } impl<T: Own> Via for T { fn k(&self) {} }"), ["Own Via", "k new"]);
    assert_eq!(of("use a::Own as O; trait Via { fn k(&self); } impl<T> Via for T where T: O {}"), ["O Own Via", "k"]);
    // `W` isn't a type of these files, so we can't tell what it has.
    assert_eq!(of("impl<T: Own> Own for W<T> { fn f(&self) {} }"), ["Own", "f"]);
    assert_eq!(of("impl<T: Own> W<T> { fn f(&self) {} }"), ["Own", "f"]);
    // `W::<A>::IS` finds that of a trait if `W<A>` has none.
    assert_eq!(of("impl<T: Own> W<T> { const IS: bool = true; fn is() -> bool { true } }"), ["Own", "IS is"]);
    // A macro is given the names.
    let made = of("macro_rules! m { ($t:ident $k:ident $b:ident) => { trait $t { fn $k(&self); } impl<T: $b> $t for T { fn $k(&self) {} } } } m!(Via k Own);");
    assert!(made[1].split(' ').any(|name| name == "k"), "{made:?}");
    let made = of("macro_rules! m { ($t:ident) => { trait $t { fn k(&self) {} } impl<T: Own> $t for T {} } } m!(Via);");
    assert!(made[1].split(' ').any(|name| name == "k"), "{made:?}");
    let made = of("macro_rules! m { ($k:ident) => { trait Via { fn $k(&self) {} } impl<T: Own> Via for T {} } } m!(k);");
    assert!(made[1].split(' ').any(|name| name == "k"), "{made:?}");
    // One needs the other.
    assert_eq!(of("impl<T: Via> Two for T { fn m(self) {} } impl<T: Own> Via for T { fn k(&self) {} }"), ["Own Two Via", "k m"]);
    // What a trait of `std` gives by itself.
    assert!(of("impl<T: Own> Iterator for W<T> {}")[1].contains(" nth "));
    assert_eq!(of("macro_rules! m { ($o:ident) => { impl<T: $o> Via for T { fn k(&self) {} } } } m!(Own);"), ["Own Via", "k"]);
    assert_eq!(of("trait Own { fn f(&self); } #[derive(Clone, Own)] type W = V; #[derive(Own)] struct W<T>(T);"), ["Own", "f"]);
}

/// `A` has lost `Own`. A method goes only if the type that lacks it could find another.
#[test]
fn a_type_with_no_other_method_of_that_name() {
    let of = |code: &str| {
        let (text, mut gone) = (
            text(&format!("struct A; struct B; struct W<T>(T); trait Via {{ fn k(&self); }} trait Two {{ fn k(&self); }} {code}")),
            Gone::from([lost("Own", "A")]),
        );
        let items: Vec<Token> = tokens(&text);
        needing(&[&items], &mut gone, &Given::new([text.as_slice()].into_iter(), [].into_iter()))
            .into_iter()
            .map(|(_, name)| name)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let blanket = "impl<T: Own> Via for T { fn k(&self) {} }";
    assert_eq!(of(blanket), "");
    assert_eq!(of(&format!("{blanket} impl Two for B {{ fn k(&self) {{}} }} impl B {{ fn k(&self) {{}} }}")), "");
    for other in [
        "impl Two for A { fn k(&self) {} }",
        "impl Two for &A { fn k(&self) {} }",
        "impl<T> Two for T { fn k(&self) {} }",
        "impl<T> Via for &T { fn k(&self) {} }",
        "impl A { fn k(&self) {} }",
        "impl Deref for A { type Target = B; }",
        "#[derive(Two)] struct A;",
        "type C = A; impl Two for C { fn k(&self) {} }",
        "macro_rules! m { ($t:ty) => { impl Two for $t { fn k(&self) {} } } } m!(A);",
        "macro_rules! m { ($t:ident) => { impl $t for A { fn k(&self) {} } } } m!(Two);",
        "macro_rules! m { ($k:ident) => { impl A { fn $k(&self) {} } } } m!(k);",
    ] {
        assert_eq!(of(&format!("{blanket} {other}")), "k", "{other}");
    }
    // What a `W<A>` lacks, only a `W` can miss.
    let of_w = "impl<T: Own> Via for W<T> { fn k(&self) {} }";
    assert_eq!(of(&format!("{of_w} impl Two for A {{ fn k(&self) {{}} }}")), "");
    assert_eq!(of(&format!("{of_w} impl<T> Two for W<T> {{ fn k(&self) {{}} }}")), "k");
    assert_eq!(of("impl<T: Own> W<T> { fn k(&self) {} }"), "");
    assert_eq!(of("impl<T: Own> W<T> { fn k(&self) {} } impl W<u8> { fn k(&self) {} }"), "k");
    // The bound can be about something else than the type itself.
    assert_eq!(of("impl<T> Via for T where T::Item: Own { fn k(&self) {} }"), "k");
    assert_eq!(of("impl<T, U: Own> Via<U> for T { fn k(&self) {} }"), "k");
}

/// `From<u8> for A` is gone, which `Into<B>` doesn't need.
#[test]
fn what_a_trait_gets() {
    let of = |code: &str| {
        let text = text(&format!("struct A; struct B; type C = A; {code}"));
        let mut gone = Gone::from([("Into".to_string(), "u8".to_string(), "A".to_string())]);
        let items: Vec<Token> = tokens(&text);
        needing(&[&items], &mut gone, &Given::new([text.as_slice()].into_iter(), [].into_iter()));
        gone.len() > 1
    };
    assert!(!of("impl<T: Into<B>> Via for T {}"));
    assert!(!of("impl<T: Into<Box<dyn Error>>> Via for T {}"));
    for with in ["A", "&A", "a::A", "C", "X", "X::Item"] {
        assert!(of(&format!("impl<X, T: Into<{with}>> Via for T {{}}")), "{with}");
    }
}

/// `A` lost `Default`, here or in a crate that this one uses, so `r.k()` could find another `k`.
#[test]
fn a_call_that_could_mean_another_method() {
    let of = |own: &str, gone: &[&str]| {
        let code = format!(
            "trait Via {{ fn k(&self); }} impl<T: Default> Via for T {{ fn k(&self) {{}} }} impl<T> Via for &T {{ fn k(&self) {{}} }} {own} fn g(r: &A) {{ r.k() }} fn h(r: &A) {{ r.m() }}"
        );
        let refused: Vec<_> = code.find('§').into_iter().map(|at| ("a.rs".to_string(), at)).collect();
        let code = code.replace('§', "");
        let before = Lost { gone: gone.iter().map(|name| lost(name, "A")).collect(), ..Lost::default() };
        let found = without_from(&[("a.rs", &text(&code))], &[], &refused, before, &|_| vec![]).unwrap();
        let is_aside = |name: &str| found.asides.contains(&("a.rs".to_string(), code.find(name).unwrap()));
        assert_eq!(found.lost.passed_on().gone.iter().any(|(name, ..)| name == "Via"), is_aside("g(r"));
        [is_aside("g(r"), is_aside("h(r")]
    };
    assert_eq!(of("struct A; §impl Default for A { fn default() -> A { A } }", &[]), [true, false]);
    assert_eq!(of("use a::A;", &["Default"]), [true, false]);
    assert_eq!(of("struct A;", &[]), [false, false]);
}

/// Nothing that stays can have a type that goes, so losing an impl for it changes no call.
#[test]
fn an_impl_that_nothing_could_use() {
    let of = |own: &str| {
        let code = format!(
            "trait Via {{ fn k(&self); }} impl<T: Into<X>> Via for T {{ fn k(&self) {{}} }} impl<T: Default> Via for W<T> {{}} {own} fn g(r: &A) {{ r.k() }}"
        );
        let missing = [("serde".to_string(), vec![("serde".to_string(), text("pub struct Value;"))])];
        let refused: Vec<_> = code.find('§').into_iter().map(|at| ("a.rs".to_string(), at)).collect();
        let code = code.replace('§', "");
        without_from(&[("a.rs", &text(&code))], &missing, &refused, Lost::default(), &|_| vec![])
            .unwrap()
            .lost
            .gone
            .into_iter()
            .map(|(name, ..)| name)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(of("struct A; impl From<serde::Value> for A { fn from(v: serde::Value) -> A { A } }"), "");
    assert_eq!(of("struct A(serde::Value); impl Default for A { fn default() -> A { A(serde::Value) } }"), "");
    assert_eq!(of("struct A; impl serde::Serialize for A {}"), "");
    // Here `A` and `u8` stay.
    assert_eq!(of("struct A; impl TryFrom<u8> for A { type Error = serde::Value; }"), "TryFrom TryInto");
    assert_eq!(of("struct A; §impl Default for A { fn default() -> A { A } }"), "Default Via");
}

/// A lost word can be another name for a type that stays.
#[test]
fn a_lost_name_for_another_type() {
    let of = |own: &str, theirs: &str| {
        let code = format!(
            "trait Via {{ fn k(&self); }} impl<T: Default> Via for T {{ fn k(&self) {{}} }} impl<T> Via for &T {{ fn k(&self) {{}} }} struct A; struct W<T>(T); {own} fn g(r: &W<u8>) {{ r.k() }} fn h() {{ let a: A = A::from(5); }} fn i() {{}}"
        );
        let missing = [("other".to_string(), vec![("other".to_string(), text(theirs))])];
        let found = without_from(&[("a.rs", &text(&code))], &missing, &[], Lost::default(), &|_| vec![]).unwrap();
        let goes = |at: usize| found.asides.contains(&("a.rs".to_string(), at)) || found.cuts[0].1.iter().any(|(start, end)| (*start..*end).contains(&at));
        ["g(r", "h()", "i()"].map(|name| u8::from(goes(code.find(name).unwrap())))
    };
    let from = "impl From<other::Int> for A { fn from(v: other::Int) -> A { A } } impl From<u8> for A { fn from(v: u8) -> A { A } }";
    assert_eq!(of(from, "pub type Int = i32;"), [0, 1, 0]);
    assert_eq!(of(&format!("use other::Int; {}", from.replace("other::Int", "Int")), "pub type Int = i32;"), [0, 1, 0]);
    assert_eq!(of(from, "pub struct Int; impl Own for Int { type Error = u8; }"), [0, 0, 0]);
    // A macro may write it.
    assert_eq!(of(from, "make!(Int);"), [0, 1, 0]);
    let default = "impl Default for W<other::Byte> { fn default() -> Self { loop {} } }";
    assert_eq!(of(default, "pub type Byte = u8;")[0], 1);
    assert_eq!(of(default, "pub struct Byte;")[0], 0);
}

/// Ways to use an impl of `From` that say neither `from` nor `into`.
#[test]
fn a_number_that_turns_into_a_type() {
    let codes = [
        "struct A; impl From<other::Int> for A { fn from(v: other::Int) -> A { A } } impl From<u8> for A { fn from(v: u8) -> A { A } } fn mk<T: Into<A>>(t: T) {} fn f() { mk(5) } fn g() -> Result<u8, A> { Err(5)? } fn h() {}",
        "trait Mark {} impl Mark for other::Int {} impl Mark for u8 {} fn tag<T: Mark>(t: T) {} fn f() { tag(5) } fn h() {}",
        "use other::Int; trait Mark {} impl Mark for Int {} impl Mark for u8 {} fn tag<T: Mark>(t: T) {} fn f() { tag(5) } fn h() {}",
        "struct X; impl FromIterator<other::Int> for X { fn from_iter<I>(i: I) -> X { X } } impl FromIterator<u8> for X { fn from_iter<I>(i: I) -> X { X } } fn f() { let x = [5].into_iter().collect::<X>(); } fn h() {}",
    ];
    let goes = |code: &str, name: &str, theirs: &str| {
        let missing = [("other".to_string(), vec![("other".to_string(), text(theirs))])];
        let found = without_from(&[("a.rs", &text(code))], &missing, &[], Lost::default(), &|_| vec![]).unwrap();
        let at = code.find(name).unwrap();
        found.asides.contains(&("a.rs".to_string(), at)) || found.cuts[0].1.iter().any(|(start, end)| (*start..*end).contains(&at))
    };
    // For another system it can be a type of its own.
    for theirs in ["pub type Int = i32;", "mod wasm { pub struct Int; } pub use std::time::Int;"] {
        for code in codes {
            assert_eq!((goes(code, "f()", theirs), goes(code, "h()", theirs)), (true, false), "{code}");
        }
        assert!(goes(codes[0], "g()", theirs));
    }
    for code in codes {
        assert!(!goes(code, "f()", "mod own { pub struct Int; } pub use own::Int;"), "{code}");
    }
}

/// A cast gives a type no other name, and neither does the `N` of an impl.
#[test]
fn what_is_no_other_name() {
    let code = "use serde::Value; use core::str; impl PartialEq<A> for str { fn eq(&self, o: &A) -> bool { true } fn x(v: Value) {} } struct A(u8); impl<const N: usize> PartialEq<A> for [u8; N] { fn eq(&self, o: &A) -> bool { true } fn x(v: Value) {} } fn f(x: u32) -> u8 { x as u8 } fn g(a: A) {}";
    let missing = [("serde".to_string(), vec![("serde".to_string(), text("pub struct Value;"))])];
    let found = without_from(&[("a.rs", &text(code))], &missing, &[], Lost::default(), &|_| vec![]).unwrap();
    assert!(found.asides.is_empty() && !found.lost.names.contains("A"));
}

/// More ways to find another method of the same name.
#[test]
fn where_another_method_can_come_from() {
    let of = |gone: &str, code: &str| {
        let (text, mut gone) = (text(&format!("struct A; struct B; struct W<T>(T); {code}")), Gone::from([lost(gone, "A")]));
        let items: Vec<Token> = tokens(&text);
        needing(&[&items], &mut gone, &Given::new([text.as_slice()].into_iter(), [].into_iter()))
            .into_iter()
            .map(|(_, name)| name)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(" ")
    };
    // A constant, or a function without `self`.
    let is = "impl<T: Own> W<T> { const IS: u8 = 1; fn is() {} }";
    assert_eq!(of("Own", is), "");
    assert_eq!(of("Own", &format!("{is} trait Not {{ const IS: u8 = 2; fn is() {{}} }} impl<T> Not for T {{}}")), "IS is");
    // `Box<A>` has lost `Default` with `A`.
    let via = "trait Via { fn k(&self); } trait Any { fn k(&self); }";
    assert_eq!(of("Default", &format!("{via} impl<T: Default> Via for T {{}} impl<T> Any for Box<T> {{}}")), "k");
    assert_eq!(of("Default", &format!("{via} impl<T: Default> Via for T {{}} impl Any for B {{}}")), "");
    // A trait by another name, and what a macro writes in an impl or a trait.
    let blanket = "trait Via { fn k(&self); } impl<T: Own> Via for T {}";
    assert_eq!(of("Own", &format!("{blanket} use v::Any as Q; trait Any {{ fn k(&self); }} impl Q for &A {{}}")), "k");
    assert_eq!(of("Own", &format!("{blanket} impl A {{ more! {{}} }}")), "k");
    assert_eq!(of("Own", &format!("{blanket} trait Any {{ more! {{}} }} impl Any for A {{}}")), "k");
    // Neither a cast nor the `Error` of an impl is another name for a type.
    assert_eq!(of("Own", &format!("{blanket} struct Error; trait Any {{ fn k(&self); }} impl Any for Error {{ type Error = u8; }} fn f() {{ 1 as u8 }}")), "");
    // `[T; 1]` isn't `T`, and `Item::Item` isn't `Item`.
    assert_eq!(of("Own", "trait Via { fn k(&self); } impl<T: Own> Via for [T; 1] {}"), "k");
    assert_eq!(of("Own", "trait Via { fn k(&self); } impl<Item> Via for Item where Item::Item: Own {}"), "k");
}

/// A crate loses a method of another crate's type only if it can have a value of that type.
#[test]
fn only_what_is_within_reach() {
    let of = |own: &str, below: &str| {
        let below = text(&format!(
            "pub trait Own {{}} pub trait Via {{ fn k(&self); }} impl<T: Own> Via for W<T> {{ fn k(&self) {{}} }} impl<T> Deref for W<T> {{ type Target = T; }} pub struct W<T>(T); {below}"
        ));
        let (own, items) = (text(own), tokens(&below));
        let mut gone = Gone::from([lost("Own", "A")]);
        !needing(&[&items], &mut gone, &Given::new([own.as_slice()].into_iter(), [below.as_slice()].into_iter())).is_empty()
    };
    for (own, below) in [
        ("fn f() { v.k() }", ""),
        ("fn f() { make().k() }", "fn make() -> W<A> {}"),
        ("fn f() { make().k() }", "pub(crate) fn make() -> W<A> {}"),
        ("fn f() { other().k() }", "pub fn make() -> W<A> {}"),
        ("fn f(h: Has) { h.field.k() }", "pub struct Has { field: W<A> }"),
        ("fn f(h: Has) { h.field.k() }", "pub struct Has { pub other: u8, pub(crate) field: W<A> }"),
        ("fn f(h: Has) { h.0.k() }", "pub struct Has(W<A>);"),
        ("fn f(h: Has) { h.get().k() }", "pub struct Has; impl Has { fn get(&self) -> &W<A> {} }"),
        ("fn f(h: Has) { h.get().k() }", "pub struct Not; impl Not { pub fn get(&self) -> &W<A> {} }"),
        ("fn f(h: Has) { h.k() }", "pub struct Has; impl From<W<A>> for Has {} impl PartialEq<W<A>> for Has {}"),
        ("fn f(h: Has) { h.w.k() }", "#[doc = \"any\"] #[derive(Clone, Debug)] pub struct Has { w: W<A> }"),
        ("fn f(h: Has) { h.k() }", "pub struct Has; impl Has { pub fn new() -> Has { let w: W<A> = make!(W); } }"),
    ] {
        assert!(!of(own, below), "{own} | {below}");
    }
    for (own, below) in [
        ("fn f(w: W<A>) { w.k() }", ""),
        ("fn f() { make().k() }", "pub fn make() -> W<A> {}"),
        ("fn f() { make().k() }", "extern \"C\" { pub fn make() -> W<A>; }"),
        ("fn f() { first().second().k() }", "pub fn first() -> One {} pub struct One; impl One { pub fn second(&self) -> Two {} } type Two = W<A>;"),
        ("fn f() { with(|w| w.k()) }", "pub fn with<F>(f: F) where F: FnOnce(&W<A>) {}"),
        ("fn f(h: Has) { h.field.k() }", "pub struct Has { pub field: W<A> }"),
        ("fn f(h: Has) { h.field.k() }", "pub struct Has { a: Map<u8, u8>, #[doc = \"a, b\"] pub field: W<A> }"),
        ("fn f(h: Has) { h.0.k() }", "pub struct Has(pub W<A>);"),
        ("fn f(h: Has) { h.1.k() }", "pub struct Has(u8, pub (W<A>, u8));"),
        ("fn f(h: Has) { match h { Has::One(w) => w.k() } }", "pub enum Has { One(W<A>) }"),
        ("fn f(h: Has) { h.k() }", "pub struct Has; impl Deref for Has { type Target = W<A>; }"),
        (
            "fn f(h: Has) { for w in h { w.k() } }",
            "pub struct Has; impl IntoIterator for Has { type Item = Two; type IntoIter = Three; } pub struct Two(pub W<A>);",
        ),
        ("fn f(h: Has) { (h + 1).k() }", "pub struct Has; impl Add<u8> for Has { type Output = W<A>; }"),
        ("fn f(h: u8) { h.get().k() }", "pub trait Get { fn get(&self) -> W<A>; }"),
        (
            "fn f(h: u8) { h.get().k() }",
            "pub trait Get { type Out; fn get(&self) -> Self::Out; } impl Get for u8 { type Out = Three; } pub struct Three { pub w: W<A> }",
        ),
        ("fn f(h: Has) { h.get().k() }", "pub struct Has; impl Has { pub const fn get(&self) -> &W<A> {} }"),
        ("fn f() { ALL.k() }", "pub static ALL: W<A> = W(A);"),
        ("fn f() { Has::ALL.k() }", "pub struct Has; impl Has { pub const ALL: W<A> = W(A); }"),
        ("fn f() { made!().k() }", "macro_rules! made { () => { $crate::hidden() } } pub fn hidden() -> W<A> {}"),
        ("fn f() { renamed().k() }", "mod m { pub fn make() -> W<A> {} } pub use m::make as renamed;"),
        // What a macro writes, we can't tell apart.
        ("fn f() { make().k() }", "macro_rules! g { ($n:ident, $t:ty) => { pub fn $n() -> $t {} } } g!(make, W<A>);"),
        ("fn f(h: Has) { h.field.k() }", "macro_rules! g { ($v:vis) => { pub struct Has { $v field: W<A> } } } g!(pub);"),
        ("fn f(h: Has) { h.get().k() }", "macro_rules! g { ($v:vis) => { impl Has { $v fn get(&self) -> W<A> {} } } } pub struct Has; g!(pub);"),
        // Ways that a review found.
        ("macro_rules! call { ($e:expr) => { $e.k() } }", ""),
        (
            "fn f() { \"a\".grab().k() }",
            "pub trait Get { type Out; fn grab(&self) -> Self::Out; } impl Get for str { type Out = Has; } pub struct Has { pub w: W<A> }",
        ),
        ("fn f(h: Has) { (1 + h).k() }", "pub struct Has; impl Add<Has> for i32 { type Output = W<A>; }"),
        ("fn f() { Has::new().inner.k() }", "pub struct Has<T> { pub inner: T } impl Has<W<A>> { pub fn new() -> Self {} }"),
        ("fn f(h: Has) { h.grab().k() }", "pub trait Give<T> { fn grab(&self) -> T {} } pub struct Has; impl Give<W<A>> for Has {}"),
        ("fn f() { for w in make() { w.k() } }", "pub trait Get: Iterator<Item = W<A>> {} pub fn make() -> impl Get {}"),
        ("fn f(h: Has) { h.0.0.k() }", "pub struct Has(pub (crate::W<A>, u8));"),
        ("fn f(h: Has) { h.w().k() }", "pub struct Has { w: W<A> } getters! { impl Has { w: W<A> } }"),
        ("fn f() { ALL.k() }", "lazy! { pub static ref ALL: W<A> = { use a::b; W(A) }; }"),
        ("fn f(h: Has) { h.k() }", "macro_rules! body { () => { type Target = W<A>; } } pub struct Has; impl Deref for Has { body! {} }"),
        (
            "fn f(h: Has) { h.k() }",
            "macro_rules! g { ($(#[$m:meta])* $n:ident) => { pub struct $n; $(#[$m])* impl Deref for $n { type Target = W<A>; } } } g!(Has);",
        ),
        ("fn f(h: Has) { h.k() }", "pub struct Has; pub fn g() { impl Deref for Has { type Target = W<A>; } }"),
        ("fn f(h: Has) { h.w().k() }", "#[derive(Clone, Getters)] pub struct Has { w: W<A> }"),
        ("fn f(h: Has) { h.get().k() }", "pub struct Has; cfg_any! { impl Has { pub fn get(&self) -> W<A> {} } }"),
    ] {
        assert!(of(own, below), "{own} | {below}");
    }
}

/// `Own::k(..)` names the type, so what another type lost doesn't matter. Everything that could be another name does.
#[test]
fn a_call_can_name_its_type() {
    let below = "pub struct Lost<T>(T); pub struct Kept; pub struct Named; pub type Named2 = u8; pub use a::Kept as Other;";
    let given = |own: &str| Given::new([text(own).as_slice()].into_iter(), [text(below).as_slice()].into_iter());
    let needed = |by: &str| BTreeSet::from([(by.to_string(), "k".to_string())]);
    let given_all = given("fn f<Named>() {}");
    assert!(!given_all.loses(&needed("Lost"), Some("Kept"), "k"));
    assert!(!given_all.loses(&needed("Lost"), Some("String"), "k"));
    assert!(!given_all.loses(&needed("Lost"), None, "other"));
    for (by, of) in
        [("Lost", None), ("Lost", Some("Lost")), ("Lost", Some("Named")), ("Lost", Some("Other")), ("Lost", Some("Unknown")), ("Lost", Some("Named2"))]
    {
        assert!(given_all.loses(&needed(by), of, "k"), "{by} {of:?}");
    }
    for by in ["*", "+", "$"] {
        assert!(given_all.loses(&needed(by), Some("Kept"), "k"), "{by}");
    }
    for own in [
        "impl<'a, Kept: Into<u8>> A for B<Kept> {}",
        "fn f<const N: usize, Kept>() {}",
        "fn f<F: Fn(u8) -> u8, Kept>() {}",
        "use a::B as Kept;",
        "type Kept = Lost<u8>;",
    ] {
        assert!(given(own).loses(&needed("Lost"), Some("Kept"), "k"), "{own}");
    }
    // In place, in a whole file.
    let asides = |call: &str| {
        let below = text(
            "pub trait Own {} pub struct A; pub trait Via { fn k() -> u8; } impl<T: Own> Via for W<T> { fn k() -> u8 { 1 } } pub trait Any { fn k() -> u8; } impl Any for W<A> { fn k() -> u8 { 2 } } pub struct W<T>(T); pub struct Kept;",
        );
        let own = text(&format!("use below::{{self, *, W}}; fn f() -> u8 {{ {call} }}"));
        let given = Given::new([own.as_slice()].into_iter(), [below.as_slice()].into_iter());
        let mut gone = Gone::from([lost("Own", "A")]);
        let needed = needing(&[&tokens(&below)], &mut gone, &given);
        assert!(!needed.is_empty());
        let before = Lost { given: given.into(), needed, gone, ..Lost::default() };
        !without_from(&[("lib.rs", own.as_slice())], &[], &[], before, &|_| vec![]).map_err(|stop| stop.why).unwrap().asides.is_empty()
    };
    for call in ["Kept::k()", "below::Kept::k()", "String::k()"] {
        assert!(!asides(call), "{call}");
    }
    for call in [
        "W::k()",
        "W::<A>::k()",
        "below::W::k()",
        "<W<A>>::k()",
        "<W<A> as Any>::k()",
        "w.k()",
        "Kept::w().k()",
        "B::Kept::k()",
        "Self::Kept::k()",
        "<B as C>::Kept::k()",
    ] {
        assert!(asides(call), "{call}");
    }
}

/// Ways to name a type or to take a number that a review found.
#[test]
fn what_else_a_call_can_mean() {
    // What `f` in the crate above calls is lost, and so `f` is set aside.
    let asides = |below: &str, impl_: &str, own: &str| {
        let below = text(&format!("{impl_} {below}"));
        let refused = [("lib.rs".to_string(), 0)];
        let found = without_from(&[("lib.rs", below.as_slice())], &[], &refused, Lost::default(), &|_| vec![]).map_err(|stop| stop.why).unwrap();
        let own = text(own);
        let given = Given::new([own.as_slice()].into_iter(), [below.as_slice()].into_iter());
        let mut before = found.lost.passed_on();
        before.needed = needing(&[&tokens(&below)], &mut before.gone, &given);
        before.given = given.into();
        !without_from(&[("lib.rs", own.as_slice())], &[], &[], before, &|_| vec![]).map_err(|stop| stop.why).unwrap().asides.is_empty()
    };
    let lost = "impl Default for A { fn default() -> A { A } }";
    let conv = "pub struct A; pub trait Conv<S> { fn conv(&self, s: S) -> u8; } impl<T: Default> Conv<i32> for T { fn conv(&self, _: i32) -> u8 { 1 } } impl Conv<u8> for A { fn conv(&self, _: u8) -> u8 { 2 } }";
    // A trait and a type can have one name.
    assert!(asides(&format!("mod z {{ pub struct Conv; }} {conv}"), lost, "use below::*; fn f() -> u8 { Conv::conv(&A, 5) }"));
    // The number in the call decides which impl counts.
    let run = format!(
        "{conv} pub struct Kept; pub fn run<T: Conv<S>, S>(t: T, s: S) -> u8 {{ t.conv(s) }} impl Kept {{ pub fn go<T: Conv<S>, S>(t: T, s: S) -> u8 {{ t.conv(s) }} }}"
    );
    assert!(asides(&run, lost, "use below::*; fn f() -> u8 { run(A, 5) }"));
    assert!(asides(&run, lost, "use below::*; fn f() -> u8 { Kept::go(A, 5) }"));
    assert!(!asides(&run, lost, "use below::*; fn f() -> u8 { Kept::other(A, 5) }"));
    assert!(asides(&run, lost, "use below::*; fn f() -> u8 { below::run(A, 5) }"));
    // A function of that name here is another one, and a method is no function.
    assert!(!asides(&run, lost, "struct Own; impl Own { fn run(&self) {} fn go(&self) {} } fn f() -> Own { Own }"));
    assert!(!asides(&run, lost, "fn f(go: u8) -> u8 { go }"));
    let sub = run.replace("pub fn run<T: Conv<S>, S>", "pub trait Sub<S>: Conv<S> {} impl<S, T: Conv<S>> Sub<S> for T {} pub fn run<T: Sub<S>, S>");
    assert!(asides(&sub, lost, "use below::*; fn f() -> u8 { run(A, 5) }"));
    let named = format!("{conv} pub fn run(conv: Conv) -> u8 {{ 1 }}");
    assert!(!asides(&named, lost, "use below::*; fn f() -> u8 { run(5) }"));
    // The impl that goes calls its type by another name.
    let via = "pub struct A; pub type Al = A; pub trait Via { fn k(&self) -> u8 { 1 } } impl<T: Default> Via for T {} pub trait Any { fn k(&self) -> u8 { 2 } } impl Any for &A {}";
    assert!(asides(via, "impl Default for Al { fn default() -> A { A } }", "use below::*; fn f() -> u8 { (&A).k() }"));
    // A macro can write the other name.
    let kept = "pub struct A; pub struct Kept; pub trait Via { fn k() -> u8; } impl<T: Default> Via for W<T> { fn k() -> u8 { 1 } } pub trait Any { fn k() -> u8; } impl Any for W<A> { fn k() -> u8 { 2 } } pub struct W<T>(T);";
    assert!(asides(kept, lost, "use below::*; macro_rules! al { ($a:ident = $b:ty) => { type $a = $b; } } al!(Kept = W<A>); fn f() -> u8 { Kept::k() }"));
    assert!(!asides(kept, lost, "use below::*; fn g(w: W<A>) {} fn f() -> u8 { Kept::k() }"));
}

/// `$t` in a macro's bound can only be what the calls give, unless another crate can call the macro or it puts names together.
#[test]
fn a_bound_that_a_macro_is_given() {
    let of = |lead: &str, bound: &str, given: &str| {
        let code = text(&format!("{lead} macro_rules! m {{ ($o:ident) => {{ impl<T: {bound}> Via for W<T> {{ fn k(&self) {{}} }} }} }} m!({given});"));
        let (items, mut gone): (Vec<Token>, _) = (tokens(&code), Gone::from([lost("Own", "A")]));
        needing(&[&items], &mut gone, &Given::new([code.as_slice()].into_iter(), [].into_iter()));
        gone.iter().any(|(name, ..)| name == "Via")
    };
    assert!(of("", "$o", "Own"));
    assert!(!of("", "$o", "Two"));
    assert!(!of("", "a::$o", "Two"));
    assert!(of("#[macro_export]", "$o", "Two"));
    assert!(of("", "[<O $o>]", "wn"));
    // Through another macro.
    assert!(of("macro_rules! all { ($n:ident) => { m!($n); } } all!(Own);", "$o", "Two"));
}
