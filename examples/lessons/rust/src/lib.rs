/// Whole cents per guest. With no guests, nobody pays.
pub fn share(cents: u32, guests: u32) -> u32 {
    if guests == 0 {
        return 0;
    }
    cents / guests
}
