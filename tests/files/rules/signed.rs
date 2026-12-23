//! Rules on signed numbers.

//@ panics only when a + b > i32::MAX || a + b < i32::MIN
//@ ensures result == a + b
pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

//@ panics only when value == i32::MIN
//@ ensures result == -value
pub fn negate(value: i32) -> i32 {
    -value
}

//@ ensures result >= 0
pub fn floor(value: i64) -> i64 {
    if value < 0 { 0 } else { value }
}
