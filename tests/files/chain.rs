// A rule that fails proves nothing after it.

//@ ensures result > 10
fn low() -> u32 {
    5
}

//@ ensures result > 10
pub fn near() -> u32 {
    low()
}

//@ ensures result > 10
pub fn far() -> u32 {
    near()
}

//@ panics only when false
pub fn relies() -> u32 {
    100 / (low() - 5)
}

//@ ensures result > 3
fn high() -> u32 {
    5
}

//@ ensures result > 2
pub fn good() -> u32 {
    high()
}
