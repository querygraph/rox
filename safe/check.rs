// The same functions under rustc, to show that they are ordinary Rust.
#[path = "src/functions.rs"]
mod functions;
use functions::*;

#[test]
fn behaves() {
    assert_eq!((clamp_percent(140), is_leap_year(1900), is_leap_year(2024)), (100, false, true));
    assert_eq!((average(&[]), average(&[2, 4])), (None, Some(3)));
    assert_eq!(midpoint(2, 6), 4);
    assert_eq!((find_sorted(&[1, 3, 5], 5), find_sorted(&[1, 3], 2)), (Some(2), None));
    assert_eq!((largest(&[-3, 7, 2]), largest(&[])), (Some(7), None));
    assert_eq!(count_vowels("verified"), 4);
    let mut b = *b"abc";
    reverse(&mut b);
    assert_eq!(&b, b"cba");
    assert_eq!(checksum(&[200, 100]), 44);
    assert_eq!((parse_port(" 80 "), parse_port("0"), parse_port("x")), (Some(80), None, None));
    assert_eq!((first_word("  hi there"), first_word("")), ("hi", ""));
    assert_eq!((gcd(12, 18), fahrenheit(100.0)), (6, 212.0));
    assert_eq!(word_counts("a b a")["a"], 2);
    assert_eq!(area(&Shape::Rectangle { width: 2.0, height: 3.0 }), 6.0);
    assert!(area(&Shape::Circle { radius: 1.0 }) > 3.0);
    let mut a = Account { balance: 5 };
    deposit(&mut a, 5);
    assert!(withdraw(&mut a, 9) && !withdraw(&mut a, 2));
    let mut v = [1, 2, 3];
    swap_ends(&mut v);
    assert_eq!((v, first_byte(b"x"), first_byte(b"")), ([3, 2, 1], Some(b'x'), None));
}
