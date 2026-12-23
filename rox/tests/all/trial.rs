//! Finding which invariants hold when they fail together.

use rox::trial::Trial;
use std::collections::BTreeSet;

/// What is kept of `count` invariants if each holds only beside those that it needs. None if it doesn't end.
fn kept(count: usize, holds: &dyn Fn(usize, &BTreeSet<usize>) -> bool) -> Option<BTreeSet<usize>> {
    let mut live = BTreeSet::from([0]);
    let mut trial = Trial::new((0..count).collect(), "together".to_string());
    for _ in 0..count * count + 1 {
        assert!(live.len() < count, "we know that all of them fail");
        let step = trial.next((!live.iter().all(|&i| holds(i, &live))).then(|| "alone".to_string()));
        assert!(step.drop.is_none_or(|i| live.remove(&i)));
        live.extend(step.add);
        if let Some(failed) = step.end {
            assert_eq!(failed.iter().map(|(i, _)| *i).collect::<BTreeSet<_>>(), (0..count).filter(|i| !live.contains(i)).collect());
            return Some(live);
        }
    }
    None
}

#[test]
fn those_that_hold_alone_are_kept() {
    for count in 2..6 {
        for good in 0..(1 << count) - 1 {
            let is_good = |i: usize| good >> i & 1 == 1;
            assert_eq!(kept(count, &|i, _| is_good(i)), Some((0..count).filter(|&i| is_good(i)).collect()), "{count} {good:b}");
        }
    }
}

#[test]
fn one_that_needs_a_later_one() {
    // 0 needs 1, and 1 needs 2. 3 is wrong.
    assert_eq!(kept(4, &|i, live| i < 3 && (i == 2 || live.contains(&(i + 1)))), Some([0, 1, 2].into()));
    // Two that need each other can't be found so, and we say that they fail.
    assert_eq!(kept(3, &|i, live| i < 2 && live.contains(&(1 - i))), Some([].into()));
}
