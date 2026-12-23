//! Two versions of one crate, and one of them under a name of our own. As in `extern crate newer;`.
pub fn calm(a: u32) -> u32 { my_util::half(a) }
pub fn wary(a: u32) -> u32 { newer::half(a) }
pub fn both(old: &my_util::Tank, new: &newer::Tank) -> bool { my_util::room(old) == new.level }
