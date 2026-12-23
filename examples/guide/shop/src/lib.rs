pub fn dozen(price: u32) -> u32 {
    till::total(price, 12)
}

pub fn stamps(count: u8) -> u32 {
    till::total(120, count as u32)
}
