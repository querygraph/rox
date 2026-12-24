use rox::pinned::written_out;
use rox::source::{string, text};

const TRAIT: &str = "use std::{ops::DerefMut, pin::Pin}; pub trait Sink<I> { type E; fn go(self: Pin<&mut Self>, i: I) -> u8; fn hint(&self) -> u8 { 3 } }";
const HEAD: &str = "impl<P, I> Sink<I> for Pin<P>\nwhere\n  P: DerefMut + Unpin,\n  P::Target: Sink<I>,\n{";
const GO: &str = "\n  type E = <P::Target as Sink<I>>::E;\n  fn go(self: Pin<&mut Self>, i: I) -> u8 { self.get_mut().as_mut().go(i) }";
const HINT: &str = "\n  fn hint(&self) -> u8 { (**self).hint() }\n}";

fn of(code: &str) -> String {
    string(&written_out(&text(code)))
}

fn is_changed(code: &str) -> bool {
    of(code) != code
}

#[test]
fn it_is_written_out_for_each_pointer() {
    let made = of(&format!("{TRAIT}\n{HEAD}{GO}{HINT}\nfn after() {{}}"));
    let lines: Vec<&str> = made.lines().collect();
    assert_eq!(lines[5], "impl<'pinned_by, PinnedByThis: ?Sized + Sink<I>, I> Sink<I> for ::std::pin::Pin<&'pinned_by mut PinnedByThis> {");
    assert_eq!(lines[6], "  type E = <PinnedByThis as Sink<I>>::E;");
    assert!(lines[8].contains("fn hint"));
    assert!(lines[9].starts_with("} impl<PinnedByThis: ?Sized + Sink<I>, I> Sink<I> for ::std::pin::Pin<::std::boxed::Box<PinnedByThis>> {"));
    // No line after it moves.
    assert_eq!(lines[10], "fn after() {}");
}

#[test]
fn a_call_by_its_path_hands_on_too() {
    assert!(is_changed(&format!("{TRAIT}\n{HEAD}{}{HINT}", GO.replace("get_mut().as_mut()", "as_deref_mut()"))));
    let by_path = "\n  fn hint(&self) -> u8 { <P::Target as Sink<I>>::hint(&**self) }\n}";
    assert!(is_changed(&format!("{TRAIT}\n{HEAD}{GO}{by_path}")));
}

/// A call on a `Pin<&mut dyn Sink>` would then mean something else.
#[test]
fn what_does_more_stays_as_it_is() {
    for hint in [
        "\n}",
        "\n  fn hint(&self) -> u8 { 4 }\n}",
        "\n  fn hint(&self) -> u8 { (**self).other() }\n}",
        "\n  #[cfg(windows)] fn hint(&self) -> u8 { (**self).hint() }\n}",
    ] {
        assert!(!is_changed(&format!("{TRAIT}\n{HEAD}{GO}{hint}")), "{hint}");
    }
    let swapped = TRAIT.replace("i: I", "i: I, j: I");
    let go = GO.replace("i: I", "i: I, j: I").replace("go(i)", "go(j, i)");
    assert!(!is_changed(&format!("{swapped}\n{HEAD}{go}{HINT}")));
}

#[test]
fn other_impls_stay_as_they_are() {
    let all = format!("{TRAIT}\n{HEAD}{GO}{HINT}");
    assert!(is_changed(&all));
    for (from, to) in [
        // `Pin<&T>` and `Pin<Rc<T>>` have it too.
        ("P: DerefMut + Unpin", "P: Deref + Unpin"),
        ("P: DerefMut + Unpin", "P: DerefMut + Mine"),
        ("P::Target: Sink<I>", "P::Target: Sink<u8>"),
        ("P::Target: Sink<I>", "P::Target: Other<I>"),
        ("P::Target: Sink<I>", "P::Target: Sink<I> + Copy"),
        ("impl<P, I>", "#[cfg(windows)] impl<P, I>"),
        ("impl<P, I>", "unsafe impl<P, I>"),
        ("impl<P, I>", "impl<P: Mine, I>"),
        ("for Pin<P>", "for mine::Pin<P>"),
        ("pub trait Sink", "pub trait Else"),
        // Another `Pin`.
        ("use std::{", "use mine::{"),
        ("pub trait Sink", "struct Pin<P>(P); pub trait Sink"),
        ("pub trait Sink", "impl<I> dyn Sink<I> { fn hint(&self) -> u8 { 5 } } pub trait Sink"),
    ] {
        assert!(!is_changed(&all.replace(from, to)), "{to}");
    }
}

/// A report says that such an impl was checked for two pointers only.
#[test]
fn a_written_impl_is_known() {
    use rox::pinned::is_for_pinned;
    let whole: Vec<char> = "use std::pin::Pin; use std::ops::DerefMut; trait Own { fn own(&self); } impl<P> Own for Pin<P> where P: DerefMut, P::Target: Own { fn own(&self) { (**self).own() } }".chars().collect();
    assert!(!is_for_pinned(&whole));
    assert!(is_for_pinned(&rox::pinned::written_out(&whole)));
}
