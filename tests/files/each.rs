//! Rules about all the elements of a slice, or some.

//@ ensures result ==> forall|i| i < items.len() ==> items[i] <= limit
pub fn all_small(items: &[u8], limit: u8) -> bool {
    let mut i: usize = 0;
    //@ invariant i <= items.len()
    //@ invariant forall|k| k < i ==> items[k] <= limit
    while i < items.len() {
        if items[i] > limit {
            return false;
        }
        i += 1;
    }
    true
}

//@ ensures items.len() > 0 ==> exists|i| i < items.len() && items[i] == result
//@ ensures forall|i| i < items.len() ==> items[i] <= result
pub fn largest(items: &[u8]) -> u8 {
    if items.is_empty() {
        return 0;
    }
    let mut best: u8 = items[0];
    let mut i: usize = 1;
    //@ invariant i <= items.len() && i > 0
    //@ invariant forall|k| k < i ==> items[k] <= best
    //@ invariant exists|k| k < i && items[k] == best
    while i < items.len() {
        if items[i] > best {
            best = items[i];
        }
        i += 1;
    }
    best
}

//@ ensures forall|i| i < new(items).len() ==> new(items)[i] == value
pub fn fill(items: &mut [u8], value: u8) {
    let mut i: usize = 0;
    //@ invariant i <= items.len()
    //@ invariant forall|k| k < i ==> items[k] == value
    while i < items.len() {
        items[i] = value;
        i += 1;
    }
}

//@ requires forall|i| i < indices.len() ==> indices[i] < items.len()
pub unsafe fn sum_at(items: &[u8], indices: &[usize]) -> u32 {
    let mut total: u32 = 0;
    let mut i: usize = 0;
    //@ invariant i <= indices.len()
    while i < indices.len() {
        total = total.wrapping_add(unsafe { *items.get_unchecked(indices[i]) } as u32);
        i += 1;
    }
    total
}

pub fn good(items: &[u8; 8]) -> u32 {
    unsafe { sum_at(items, &[0, 7, 3]) }
}

pub fn bad(items: &[u8; 8]) -> u32 {
    unsafe { sum_at(items, &[0, 8, 3]) }
}

//@ ensures forall|i| i < items.len() ==> items[i] < result
pub fn wrong(items: &[u8]) -> u8 {
    if items.len() == 1 { items[0] } else { 255 }
}

//@ ensures items[items.len()] == 0
pub fn past(items: &[u8]) {}

/// If the items are in order, not finding the key means that it isn't there. That is true, and more than the prover finds by itself yet.
//@ ensures (forall|i, j| i < j && j < items.len() ==> items[i] <= items[j]) && !result ==> forall|i| i < items.len() ==> items[i] != key
pub fn contains(items: &[u32], key: u32) -> bool {
    let mut low: usize = 0;
    let mut high: usize = items.len();
    //@ invariant low <= high && high <= items.len()
    //@ invariant (forall|i, j| i < j && j < items.len() ==> items[i] <= items[j]) ==> forall|i| i < low ==> items[i] < key
    //@ invariant (forall|i, j| i < j && j < items.len() ==> items[i] <= items[j]) ==> forall|i| i >= high && i < items.len() ==> items[i] > key
    while low < high {
        let middle = low + (high - low) / 2;
        if items[middle] == key {
            return true;
        } else if items[middle] < key {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    false
}
