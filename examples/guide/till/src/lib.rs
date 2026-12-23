//@ panics only when price * count > u32::MAX
pub fn total(price: u32, count: u32) -> u32 {
    price * count
}
