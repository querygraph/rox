pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn swap_ends(items: &mut [u32]) {
    if items.len() > 1 {
        let last = items.len() - 1;
        items.swap(0, last);
    }
}

pub fn average(items: &[u32]) -> u32 {
    let mut sum: u32 = 0;
    for item in items {
        sum += *item;
    }
    sum / items.len() as u32
}
