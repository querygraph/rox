use my_util::{half, less, room, Tank};
pub fn calm(a: u32) -> u32 { half(a) }
pub fn wary(a: u32) -> u32 { less(a) }
pub fn full(t: &Tank) -> bool { room(t) == 0 }
pub fn same(a: &u8, b: &u8) -> bool { equivalent::Equivalent::equivalent(a, b) }
pub fn relies(v: &[u8]) -> u8 { my_util::unread(v) / 2 }
pub fn bad(v: &[u8]) -> u8 { unsafe { *v.get_unchecked(1) } }
