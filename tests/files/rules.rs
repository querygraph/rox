//! Rules that hold, and one that doesn't.

//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn half(high: usize) -> usize {
    midpoint(0, high)
}

pub struct Account {
    pub balance: u64,
}

//@ panics only when account.balance + amount > u64::MAX
//@ ensures new(account).balance == old(account).balance + amount
pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}

pub fn find_sorted(items: &[u32], key: u32) -> Option<usize> {
    let mut low = 0;
    let mut high = items.len();
    //@ invariant low <= high && high <= items.len()
    while low < high {
        let middle = low + (high - low) / 2;
        if items[middle] == key {
            return Some(middle);
        } else if items[middle] < key {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    None
}

//@ ensures result <= 99
pub fn percent(value: u32) -> u32 {
    value.min(100)
}
