//! One wrong invariant doesn't take the others along.

//@ ensures result <= 10
pub fn climb(n: u8) -> u8 {
    let mut i: u8 = 0;
    let mut steps: u8 = 0;
    //@ invariant i <= 10
    //@ invariant steps == 3
    //@ invariant steps <= i
    while i < 10 {
        i += 1;
        if steps < n {
            steps = i;
        }
    }
    i
}

/// The first needs the second.
pub fn sum(v: &[u8]) -> u32 {
    let mut total: u32 = 0;
    let mut i: usize = 0;
    let mut left: u32 = 100;
    //@ invariant total + 255 * left <= 25500
    //@ invariant left <= 100
    //@ invariant total > 5
    while i < v.len() && left > 0 {
        total += v[i] as u32;
        i += 1;
        left -= 1;
    }
    total
}
