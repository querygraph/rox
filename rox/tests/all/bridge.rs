use rox::needing::Given;
use rox::source::text;
use rox::without::{Lost, Source, without_from};
use std::sync::Arc;

const OURS: &str = "pub trait Get { fn get(&self) -> u8; } pub struct Own; impl Get for Own { fn get(&self) -> u8 { 1 } } pub struct Table<A: Get>(A); \
    impl<A: other::Take> Get for A { fn get(&self) -> u8 { other::Take::take(self) } } fn f(o: &Own) -> u8 { o.get() }";
const THEIRS: &str = "pub trait Take { fn take(&self) -> u8; } pub struct Big; impl Take for Big { fn take(&self) -> u8 { 2 } } \
    impl<'a, A> Take for &'a A where A: Take + ?Sized { fn take(&self) -> u8 { (**self).take() } } impl<T: Take> Take for Box<T> { fn take(&self) -> u8 { 3 } }";

/// Whether the trait `Get` stays here when the bridge to it goes. `more` are files of a third crate.
fn stays(ours: &str, theirs: &str, more: &str) -> bool {
    let ours = text(ours);
    let source = |name: &str, code: &str| -> Source { (name.to_string(), text(code)) };
    let missing = [("other".to_string(), vec![source("other", theirs)]), ("third".to_string(), vec![source("third", more)])];
    let before = Lost { given: Arc::new(Given::default()), ..Lost::default() };
    let found = without_from(&[("lib.rs", &ours[..])], &missing, &[], before, &|_| vec![]).unwrap();
    !found.lost.traits.contains_key("Get")
}

#[test]
fn a_bridge_from_a_lost_trait_goes_alone() {
    assert!(stays(OURS, THEIRS, ""));
}

#[test]
fn a_value_could_come_from_the_same_library() {
    assert!(!stays(&format!("{OURS} fn g(b: &other::Big) -> u8 {{ b.get() }}"), THEIRS, ""));
}

#[test]
fn a_value_could_come_from_a_third_one() {
    assert!(!stays(OURS, THEIRS, "pub fn big() -> other::Big { other::Big }"));
    assert!(!stays(OURS, THEIRS, "pub struct Mine; impl Take for Mine {}"));
}

#[test]
fn others_can_have_the_trait() {
    // A number, all types, a pointer to anything, what a macro names, or a type of `std` that is named here.
    for more in [
        "impl Take for u8 {}",
        "impl<T: Copy> Take for T {}",
        "impl<T> Take for Box<T> {}",
        "impl<T> Take for Vec<T> {}",
        "impl $trait for $type {}",
        "impl Take for (u8, u8) {}",
    ] {
        assert!(!stays(OURS, &format!("{THEIRS} {more}"), ""), "{more}");
    }
    let system = format!("{THEIRS} use std::alloc::System; impl Take for System {{}}");
    assert!(stays(OURS, &system, ""));
    assert!(!stays(&format!("{OURS} fn g(s: std::alloc::System) {{}}"), &system, ""));
}

/// The other crate can be there, and only have lost its trait.
#[test]
fn a_crate_that_is_there_can_have_lost_the_trait() {
    let ours = text(OURS);
    let lost = [("other".to_string(), ["Take".to_string()].into())].into();
    let before = Lost { given: Arc::new(Given::default()), outside: lost, ..Lost::default() };
    let others = |_: &str| vec![("other".to_string(), text(THEIRS))];
    let found = without_from(&[("lib.rs", &ours[..])], &[], &[], before, &others).unwrap();
    assert!(!found.cuts[0].1.is_empty() && !found.lost.traits.contains_key("Get"));
}
