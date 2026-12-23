//@ panics only when items.len() == 0
//@ ensures forall|i| i < items.len() ==> items[i] <= result
pub fn largest(items: &[u32]) -> u32 {
    let mut best = items[0];
    let mut at = 1;
    //@ invariant 1 <= at && at <= items.len()
    //@ invariant forall|i| i < at ==> items[i] <= best
    while at < items.len() {
        if best < items[at] {
            best = items[at];
        }
        at += 1;
    }
    best
}
