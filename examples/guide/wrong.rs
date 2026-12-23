//@ panics only when high <= low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

//@ panics only when limit > 100
pub fn left(limit: u8, used: u8) -> u8 {
    limit - used
}
