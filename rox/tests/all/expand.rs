//! What a call of a macro stands for.
use rox::expand::shown;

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
        ("{ ($p:path) => { $crate::x::<$p>() } }", "a::B<C>", "crate :: x :: < a :: B < C > > ( )"),
        ("{ ($($a:ident: $($b:ident)*),*) => { $($($a.$b)*;)* } }", "x: y z, w:", "x . y x . z ; ;"),
    ];
    for (rules, given, made) in cases {
        assert_eq!(shown(rules, given).as_deref(), Some(made), "{rules} {given}");
    }
}

#[test]
fn what_no_arm_takes() {
    for (rules, given) in [
        ("{ ($a:ident) => { $a } }", "1"),
        ("{ ($a:ident) => { $b } }", "a"),
        ("{ ($($a:ident),+) => { } }", ""),
        ("{ (a) => }", "a"),
        ("{ ($a:ident) => { } }", "a b"),
    ] {
        assert_eq!(shown(rules, given), None, "{rules}");
    }
}
