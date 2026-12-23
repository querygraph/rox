//! A rule that Rox can't read, and one where it takes a signed variable for an unsigned one, which AnTT refuses.

use std::num::Wrapping;

pub struct Clock {
    pub ticks: Wrapping<u32>,
    pub hidden: Option<u32>,
}

//@ ensures clock.hidden == clock.hidden
pub fn odd(clock: &Clock) -> bool {
    clock.ticks.0 % 2 == 1
}

pub fn guessed(start: i32) -> bool {
    let mut left = start;
    //@ invariant left <= 7
    while left > 7 {
        left = 0;
    }
    true
}

pub fn fine(a: u8) -> u8 {
    a / 2
}

pub fn told(start: i32) -> bool {
    let mut left: i32 = start;
    //@ invariant left <= 7 || left == start
    while left > 7 {
        left = 0;
    }
    true
}
