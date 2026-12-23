pub fn midpoint(low: usize, high: usize) -> usize {
    if high < low {
        return high + (low - high) / 2;
    }
    low + (high - low) / 2
}

pub fn average(items: &[u32]) -> Option<u32> {
    let mut sum: u64 = 0;
    for item in items {
        sum = sum.saturating_add(*item as u64);
    }
    let average = sum.checked_div(items.len() as u64)?;
    u32::try_from(average).ok()
}
