//@ requires at < items.len()
pub unsafe fn read(items: &[u8], at: usize) -> u8 {
    unsafe { *items.get_unchecked(at) }
}

pub fn first(items: &[u8]) -> u8 {
    if items.is_empty() {
        return 0;
    }
    unsafe { read(items, 0) }
}

pub fn last(items: &[u8]) -> u8 {
    unsafe { read(items, items.len()) }
}
