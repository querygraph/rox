//! What an unsafe function asks of its callers.

//@ requires index < items.len()
pub unsafe fn at(items: &[u8], index: usize) -> u8 {
    unsafe { *items.get_unchecked(index) }
}

pub fn first(items: &[u8]) -> u8 {
    if items.is_empty() { 0 } else { unsafe { at(items, 0) } }
}

/// Nothing says that there is an item.
pub fn first_unchecked(items: &[u8]) -> u8 {
    unsafe { at(items, 0) }
}

//@ ensures result < length
//@ panics only when length == 0
pub fn slot(hash: usize, length: usize) -> usize {
    hash % length
}

/// It relies on what `slot` ensures.
pub fn lookup(items: &[u8], hash: usize) -> u8 {
    if items.is_empty() { 0 } else { unsafe { at(items, slot(hash, items.len())) } }
}

/// It relies on the invariant.
pub fn largest(items: &[u8], count: usize) -> u8 {
    let count = if count < items.len() { count } else { items.len() };
    let mut best = 0;
    let mut i: usize = 0;
    //@ invariant count <= items.len()
    while i < count {
        let item = unsafe { at(items, i) };
        if item > best {
            best = item;
        }
        i += 1;
    }
    best
}

/// What it asks isn't enough for what it does.
//@ requires index <= items.len()
pub unsafe fn at_or_end(items: &[u8], index: usize) -> u8 {
    unsafe { *items.get_unchecked(index) }
}

/// It keeps its side, so it is safe if `at_or_end` is.
pub fn end(items: &[u8]) -> u8 {
    unsafe { at_or_end(items, items.len()) }
}

/// It doesn't.
pub fn past_end(items: &[u8]) -> u8 {
    unsafe { at_or_end(items, items.len() + 1) }
}

//@ requires count > 0
pub fn safe_code(count: usize) -> usize {
    count - 1
}

//@ requires new(item) > 0
pub unsafe fn later(item: &mut u8) {
    *item = 1;
}

//@ requires total + amount <= u8::MAX
//@ ensures new(total) == old(total) + amount
pub unsafe fn add(total: &mut u8, amount: u8) {
    *total = unsafe { total.unchecked_add(amount) };
}

/// Both of the things that it asks are needed.
//@ requires low <= high
//@ requires high <= items.len()
pub unsafe fn part(items: &[u8], low: usize, high: usize) -> &[u8] {
    unsafe { items.get_unchecked(low..high) }
}

pub struct Ring {
    items: Vec<u8>,
}

impl Ring {
    //@ requires index < self.items.len()
    pub unsafe fn get(&self, index: usize) -> u8 {
        unsafe { *self.items.get_unchecked(index) }
    }

    pub fn first(&self) -> Option<u8> {
        if self.items.len() > 0 { Some(unsafe { self.get(0) }) } else { None }
    }

    pub fn second(&self) -> u8 {
        unsafe { self.get(1) }
    }
}
