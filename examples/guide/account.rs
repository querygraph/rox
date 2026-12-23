pub struct Account {
    pub balance: u64,
}

//@ panics only when account.balance + amount > u64::MAX
//@ ensures new(account).balance == old(account).balance + amount
pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}

//@ ensures result ==> new(account).balance + amount == old(account).balance
//@ ensures !result ==> new(account).balance == old(account).balance
pub fn withdraw(account: &mut Account, amount: u64) -> bool {
    if account.balance < amount {
        return false;
    }
    account.balance -= amount;
    true
}
