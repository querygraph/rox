//! Another version of `my-util`, whose `half` rounds up and may panic.
pub struct Tank { pub level: u32 }
pub fn half(a: u32) -> u32 { (a + 1) / 2 }
