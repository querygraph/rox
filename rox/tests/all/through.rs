use rox::source::tokens;
use rox::through::unlike;

const OWN: &str = "pub trait Own { fn own(&self, by: u8) -> usize; fn more(&self) -> usize { 1 } }";

fn names(code: &str) -> Vec<String> {
    let text: Vec<char> = code.chars().collect();
    unlike(&[&tokens(&text)]).into_iter().collect()
}

/// `b.own(1)` on a `Box<str>` goes on to the `own` of `str` in Rattle.
#[test]
fn a_pointer_that_does_something_else() {
    for by in ["Box<T>", "&T", "&mut T", "std::rc::Rc<T>"] {
        assert_eq!(names(&format!("{OWN} impl<T: ?Sized + Own> Own for {by} {{ fn own(&self, by: u8) -> usize {{ 5 }} }}")), ["own"], "{by}");
        assert_eq!(names(&format!("{OWN} impl<T> Own for {by} where T: Own + ?Sized {{ fn own(&self, by: u8) -> usize {{ 5 }} }}")), ["own"], "{by}");
        // This is for no `str` in `rustc` either.
        assert!(names(&format!("{OWN} impl<T: Own> Own for {by} {{ fn own(&self, by: u8) -> usize {{ 5 }} }}")).is_empty(), "{by}");
    }
}

#[test]
fn a_pointer_that_only_hands_on() {
    let of = |by: &str, body: &str| names(&format!("{OWN} impl<T: ?Sized + Own> Own for {by} {{ fn own(&self, by: u8) -> usize {{ {body} }} }}")).is_empty();
    for body in ["(**self).own(by)", "T::own(self, by)", "<T as Own>::own(self, by)", "Own::own(&**self, by)", "self.as_ref().own(by)"] {
        assert!(of("Box<T>", body), "{body}");
    }
    assert!(of("&T", "(*self).own(by)"));
    // The last two call themselves without end.
    for body in ["(**self).own(1)", "(**self).own(by) + 1", "(**self).more()", "more(); (**self).own(by)", "(*self).own(by)", "Own::own(self, by)"] {
        assert!(!of("Box<T>", body), "{body}");
    }
}

/// The ready-made method calls `own`, which hands on. An impl that replaces it for some type tells the two apart.
#[test]
fn a_ready_made_method() {
    let hands_on = format!("{OWN} impl<T: ?Sized + Own> Own for Box<T> {{ fn own(&self, by: u8) -> usize {{ (**self).own(by) }} }}");
    assert!(names(&hands_on).is_empty());
    let replaced = format!("{hands_on} impl Own for str {{ fn own(&self, by: u8) -> usize {{ 0 }} fn more(&self) -> usize {{ 2 }} }}");
    assert_eq!(names(&replaced), ["more"]);
}

#[test]
fn a_pinned_pointer() {
    let own = "pub trait Own { fn own(self: Pin<&mut Self>, by: u8) -> usize; fn more(&self) -> usize; }";
    let of = |own_body: &str, more: &str| {
        names(&format!(
            "{own} impl<T: ?Sized + Own + Unpin> Own for Box<T> {{ fn own(mut self: Pin<&mut Self>, by: u8) -> usize {{ {own_body} }} fn more(&self) -> usize {{ {more} }} }}"
        ))
    };
    assert!(of("Pin::new(&mut **self).own(by)", "Pin::new(&**self).more()").is_empty());
    assert!(of("Pin::new(&mut **self.get_mut()).own(by)", "(**self).more()").is_empty());
    assert_eq!(of("Pin::new(&mut *self).own(by)", "Pin::new(self).more()"), ["more", "own"]);
}

/// A trait for all, with some methods from a macro.
#[test]
fn an_impl_for_all_with_a_macro() {
    let of = |body: &str| {
        names(&format!(
            "macro_rules! m {{ ($n:ident) => {{ fn $n(&self) -> usize {{ {body} }} }}; }} pub trait Ext {{ m!(one); fn ext(&self) -> usize {{ 1 }} }} impl<T: ?Sized> Ext for T {{}}"
        ))
    };
    assert!(of("1").is_empty());
    assert_eq!(of("size_of_val(self)"), ["ext"]);
}

/// Nothing goes on from a `RefCell<str>` to the `str`.
#[test]
fn a_type_that_no_call_goes_through() {
    let of = |more: &str, by: &str| names(&format!("{OWN} {more} impl<T: ?Sized + Own> Own for {by}<T> {{ fn own(&self, by: u8) -> usize {{ 5 }} }}"));
    assert!(of("use std::cell::RefCell;", "RefCell").is_empty());
    assert!(of("use std::rc::Weak as RcWeak;", "RcWeak").is_empty());
    assert_eq!(of("use std::boxed::Box as Weak;", "Weak"), ["own"]);
}

/// `cow.rs` writes `T: Clone` for `T: ?Sized + ToOwned`, and a `Cow<str>` is still no `Cow<T>` in Rattle.
#[test]
fn a_cow() {
    let of = |body: &str| names(&format!("{OWN} impl<'a, T: Own + Clone> Own for Cow<'a, T> {{ fn own(&self, by: u8) -> usize {{ {body} }} }}"));
    assert!(of("(**self).own(by)").is_empty());
    assert_eq!(of("5"), ["own"]);
}

/// `s.ext()` has `&str` for `T` in Rattle.
#[test]
fn an_impl_for_all() {
    let of = |body: &str, more: &str| {
        names(&format!("pub trait Ext {{ fn ext(&self) -> usize; }} impl<T: ?Sized + Named> Ext for T {{ fn ext(&self) -> usize {{ {body} }} }} {more}"))
    };
    let trait_ = "pub trait Named { const IS: usize; }";
    assert!(of("1", trait_).is_empty());
    assert_eq!(of("std::mem::size_of_val(self)", trait_), ["ext"]);
    assert!(of("T::IS", &format!("{trait_} impl<T: ?Sized + Named> Named for &T {{ const IS: usize = T::IS; }}")).is_empty());
    assert_eq!(of("T::IS", &format!("{trait_} impl<T: ?Sized + Named> Named for &T {{ const IS: usize = 5; }}")), ["ext"]);
}

/// The header or the methods can come from a macro.
#[test]
fn a_macro_that_writes_an_impl() {
    let of = |body: &str| {
        names(&format!(
            "{OWN} macro_rules! m {{ ($($t:tt)*) => {{ impl $($t)* {{ fn own(&self, by: u8) -> usize {{ {body} }} }} }} }} m!(<T: ?Sized + Own> Own for Box<T>);"
        ))
    };
    assert!(of("(**self).own(by)").is_empty());
    assert_eq!(of("5"), ["own"]);
    let of = |body: &str| {
        names(&format!("{OWN} macro_rules! m {{ () => {{ fn own(&self, by: u8) -> usize {{ {body} }} }}; }} impl<T: ?Sized + Own> Own for Box<T> {{ m!(); }}"))
    };
    assert!(of("(**self).own(by)").is_empty());
    assert_eq!(of("5"), ["own"]);
}
