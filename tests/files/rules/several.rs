//! More than one rule of a kind above a function, and the arrow.

//@ panics only when a == 0
//@ panics only when b == 0
//@ ensures a == 1 ==> result == 100 / 1 / 1 || b != 1
//@ ensures result <= 100
pub fn split(a: u32, b: u32) -> u32 {
    100 / a / b
}
