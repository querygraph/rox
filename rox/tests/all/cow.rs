use rox::cow::with_clone;

fn written(code: &str) -> String {
    with_clone(&code.chars().collect::<Vec<_>>()).into_iter().collect()
}

#[test]
fn a_cow_of_a_parameter() {
    let body = "{ fn own(&self) -> u8 { (**self).own() } }";
    assert_eq!(
        written(&format!("impl<'a, T: ?Sized + Own + ToOwned> Own for Cow<'a, T> {body}")),
        format!("impl<'a, T: Own + Clone/* ToOwned */> Own for Cow<'a, T> {body}").replace("T: Own", "T:  Own")
    );
    assert_eq!(
        written(
            "impl<'de, 'a, T> De<'de> for Cow<'a, T>\nwhere\n    T: ToOwned + ?Sized,\n    T::Owned: De<'de>,\n{ fn de(n: u8) -> Self { <T as ToOwned>::Owned::de(n).map(Cow::Owned) } }"
        ),
        "impl<'de, 'a, T> De<'de> for Cow<'a, T>\nwhere\n    T: Clone/* ToOwned */ ,\n    T: De<'de>,\n{ fn de(n: u8) -> Self { T::de(n).map(Cow::Owned) } }"
    );
    // What a macro is given.
    assert_eq!(
        written("m! { #[cfg(all())] <'a, T> Own for Cow<'a, T> where T: ?Sized + Own + ToOwned } struct A<T: ?Sized + ToOwned>(T);"),
        "m! { #[cfg(all())] <'a, T> Own for Cow<'a, T> where T:  Own + Clone/* ToOwned */ } struct A<T: ?Sized + ToOwned>(T);"
    );
}

#[test]
fn a_written_impl_is_known() {
    let is_known = |code: &str| rox::cow::is_for_cow(&written(code).chars().collect::<Vec<_>>());
    assert!(is_known("impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, T> {}"));
    assert!(!is_known("impl<'a, T: Clone> Own for Cow<'a, T> {}"));
}

/// Nothing changes if the impl says something that we don't know.
#[test]
fn a_cow_that_stays() {
    for code in [
        "impl<'a, T: ToOwned<Owned = u8> + ?Sized> Own for Cow<'a, T> {}",
        "impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, T> { fn own(&self) -> u8 { self.to_owned().own() } }",
        "impl<'a> Own for Cow<'a, str> { type Owned = u8; } trait ToOwned2: ToOwned {}",
        "impl<'a, T: ?Sized + ToOwned> Own for W<'a, T> {}",
        "impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, T> {} trait ToOwned {}",
        "impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, [T]> {}",
        "fn f<'a, T: ?Sized + ToOwned>(x: Cow<'a, T>) {}",
    ] {
        assert_eq!(written(code), code);
    }
}
