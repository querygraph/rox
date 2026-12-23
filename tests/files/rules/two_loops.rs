//! Two loops in one function, with an invariant on only one of them.

pub fn second_only(items: &[u32], more: &[u32]) -> u32 {
    let mut a = 0;
    while a < items.len() {
        a += 1;
    }
    let mut b: usize = 0;
    //@ invariant b <= more.len()
    while b < more.len() {
        b += 1;
    }
    0
}

pub fn both(items: &[u32], more: &[u32]) -> u32 {
    let mut a = 0;
    //@ invariant a <= items.len()
    while a < items.len() {
        a += 1;
    }
    let mut b: usize = 0;
    //@ invariant b <= more.len()
    while b < more.len() {
        b += 1;
    }
    0
}
