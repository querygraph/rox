//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn middle(items: &[u8]) -> Option<u8> {
    if items.is_empty() {
        return None;
    }
    let at = midpoint(0, items.len() - 1);
    items.get(at).copied()
}

pub fn between(a: usize, b: usize) -> usize {
    midpoint(a, b)
}
