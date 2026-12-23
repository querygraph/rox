//! A crate that uses one that Rattle can't read. What doesn't need it is still checked.
use odd::{Loud, Token};
pub struct Held { token: Token }
pub fn holds(h: &Held) -> u8 { h.token.0 }
pub fn shout(s: &str) -> String { s.loud() }
// Without `Loud`, this would still build and mean something else.
pub fn length(v: &&Vec<u8>) -> usize { v.len() }
pub fn half(a: u32) -> u32 { a / 2 }
pub fn less(a: u32) -> u32 { a - 1 }
pub fn bad(v: &[u8]) -> u8 { unsafe { *v.get_unchecked(1) } }
