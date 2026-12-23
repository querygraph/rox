//! Which functions always end. `rox-dev confirm` checks this file with `ends`.

pub fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        let rest = a % b;
        a = b;
        b = rest;
    }
    a
}

pub fn count(items: &[u8]) -> usize {
    let mut i = 0;
    while i < items.len() {
        i += 1;
    }
    i
}

pub fn calls_count(items: &[u8]) -> usize {
    count(items)
}

pub fn sum(items: &[u8]) -> u64 {
    let mut total: u64 = 0;
    for item in items {
        total = total.wrapping_add(*item as u64);
    }
    total
}

pub fn told(start: u32) -> bool {
    let mut left: u32 = start;
    //@ decreases left
    'falling: loop {
        if left == 0 {
            return true;
        }
        left -= 1;
    }
}

pub fn forever(start: u32) -> u32 {
    let mut i: u32 = start;
    while i < 10 {
        i = i / 2;
    }
    i
}

pub fn calls_forever() -> u32 {
    forever(3)
}

pub fn untold() -> bool {
    loop {}
}

pub fn itself(n: u32) -> u32 {
    if n == 0 { 0 } else { itself(n / 2) }
}
