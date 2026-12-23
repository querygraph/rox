//! Functions that Rattle can't confirm, and callers that go wrong only after calling them.

pub fn joined(parts: &[&[u8]]) -> Vec<u8> {
    let whole: Vec<std::borrow::Cow<[u8]>> = parts.iter().map(|p| (*p).into()).collect();
    whole.join(&b' ')
}

pub fn first(bytes: &[u8]) -> u8 {
    unsafe { *bytes.get_unchecked(0) }
}

pub fn unsafe_after(bytes: &[u8]) -> u8 {
    joined(&[]);
    unsafe { *bytes.get_unchecked(0) }
}

pub fn panics_after(value: u8) -> u8 {
    joined(&[]);
    value - 1
}

//@ ensures result == 7
pub fn wrong_after(value: u8) -> u8 {
    joined(&[]);
    value
}

pub fn calls_none(value: u8) -> u8 {
    value / 2
}
