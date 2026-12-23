//! An invariant that fails at the start, and one that a turn breaks.

pub fn at_start(items: &[u32]) -> usize {
    let mut i: usize = 0;
    //@ invariant 1 <= i
    while i < items.len() {
        i += 1;
    }
    i
}

pub fn after_a_turn(items: &[u32]) -> usize {
    let mut i: usize = 0;
    //@ invariant i <= 5
    while i < items.len() {
        i += 1;
    }
    i
}

pub fn fine(a: u8) -> u8 {
    a / 2
}
