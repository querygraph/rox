//! One copy of each crate in a build.
//!
//! A crate that is used has a plain copy and, if its marks were proved, a marked one. The plain copy is built on the plain copies of all
//! that it uses, and the marked one on their marked copies. A crate whose marks weren't proved offers its plain copy in both places. So
//! two crates can bring different copies of a third: `a` its marked `c`, and `b`, whose marks failed, its plain `c`. Rattle refuses that.
//! Then `a` goes back to its plain copy too. With only plain copies, all agree.

use crate::rattle::Package;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A crate by the name that it is used by, with its plain copy and the one for a marked build.
pub type Offer = (String, [Arc<Package>; 2]);

type Tree = BTreeMap<String, Vec<Arc<Package>>>;

/// Each crate in `package` and below, by the name that Rattle knows it by.
fn tree(key: &str, package: &Arc<Package>, seen: &mut BTreeSet<usize>, found: &mut Tree) {
    if !seen.insert(Arc::as_ptr(package) as usize) {
        return;
    }
    let name = if package.called.is_empty() { key } else { &package.called };
    found.entry(name.to_string()).or_default().push(package.clone());
    for (key, used) in &package.uses {
        tree(key, used, seen, found);
    }
}

/// The copy of each crate to build a marked crate on: the marked one, unless that would bring two copies of some crate.
pub fn agreeing(offers: &[Offer]) -> Vec<Arc<Package>> {
    let mut is_plain: Vec<bool> = offers.iter().map(|(_, both)| Arc::ptr_eq(&both[0], &both[1])).collect();
    loop {
        let chosen: Vec<Arc<Package>> = offers.iter().zip(&is_plain).map(|((_, both), plain)| both[usize::from(!plain)].clone()).collect();
        let trees = offers.iter().zip(&chosen).map(|((name, _), package)| {
            let mut found = Tree::new();
            tree(name, package, &mut BTreeSet::new(), &mut found);
            found
        });
        let trees: Vec<Tree> = trees.collect();
        let mut all = Tree::new();
        for (name, copies) in trees.iter().flatten() {
            let known = all.entry(name.clone()).or_default();
            for copy in copies {
                if !known.iter().any(|k| Arc::ptr_eq(k, copy)) {
                    known.push(copy.clone());
                }
            }
        }
        let differs = |copies: &Vec<Arc<Package>>| copies.len() > 1 && copies.iter().any(|c| c.digest() != copies[0].digest());
        let unlike: BTreeSet<&String> = all.iter().filter(|(_, copies)| differs(copies)).map(|(name, _)| name).collect();
        let mut moved = false;
        for (i, found) in trees.iter().enumerate() {
            if !is_plain[i] && found.keys().any(|name| unlike.contains(name)) {
                (is_plain[i], moved) = (true, true);
            }
        }
        if !moved {
            return chosen;
        }
    }
}
