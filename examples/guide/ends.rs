pub fn digits(mut n: u32) -> u32 {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}

pub fn wait(ready: &[bool]) {
    while !ready.first().copied().unwrap_or(false) {}
}
