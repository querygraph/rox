pub struct Tank { pub level: u32, pub limit: u32 }
//@ panics only when tank.limit < tank.level
pub fn room(tank: &Tank) -> u32 { tank.limit - tank.level }
pub fn half(a: u32) -> u32 { a / 2 }
#[cfg(feature = "more")]
pub fn less(a: u32) -> u32 { a - 1 }
pub fn unread(v: &[u8]) -> u8 { unsafe { *v.get_unchecked(0) } }

//@ requires index < items.len()
pub unsafe fn at(items: &[u8], index: usize) -> u8 {
    unsafe { *items.get_unchecked(index) }
}
