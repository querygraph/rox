//! Guess what a check will ask next, so that one build can answer several rounds.
//!
//! Each round takes back what the last build disproved. After a small edit, the rounds mostly take back the same things
//! as last time. So we keep what each round took back, and build the copies that would follow beside the one that is needed.
//! A guess decides nothing. Its answer counts only if the check comes to ask about exactly that copy.

use crate::rattle::unique;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// About how many copies to guess at once. With the two that a round needs, that is as many as we prove at a time,
/// and eight take about twice as long as one.
pub const AHEAD: usize = 6;

/// A function, by its file and its name there. An edit elsewhere in the file doesn't change that.
pub type Id = (String, String);

/// All that has been taken back at some point, or that one round took back.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taken {
    pub open: BTreeSet<Id>,
    pub dropped: BTreeSet<(Id, usize)>,
    pub aside: BTreeSet<Id>,
    pub unmarked: BTreeSet<Id>,
    pub unshared: BTreeSet<(String, String)>,
    pub partial: BTreeSet<(String, usize)>,
    pub plain: BTreeSet<String>,
    pub each_type: bool,
    pub const_eval: bool,
}

fn less<T: Ord + Clone>(all: &BTreeSet<T>, before: &BTreeSet<T>) -> BTreeSet<T> {
    all.difference(before).cloned().collect()
}

impl Taken {
    /// What was taken back since `before`.
    pub fn since(&self, before: &Taken) -> Taken {
        let each_type = self.each_type && !before.each_type;
        Taken {
            open: less(&self.open, &before.open),
            dropped: less(&self.dropped, &before.dropped),
            aside: less(&self.aside, &before.aside),
            unmarked: less(&self.unmarked, &before.unmarked),
            unshared: less(&self.unshared, &before.unshared),
            partial: if each_type { self.partial.clone() } else { less(&self.partial, &before.partial) },
            plain: less(&self.plain, &before.plain),
            each_type,
            const_eval: self.const_eval && !before.const_eval,
        }
    }

    pub fn add(&mut self, more: &Taken) {
        if more.each_type && !self.each_type {
            self.partial.clear(); // as a check does when it marks each type instead of the crate
        }
        self.open.extend(more.open.iter().cloned());
        self.dropped.extend(more.dropped.iter().cloned());
        self.aside.extend(more.aside.iter().cloned());
        self.unmarked.extend(more.unmarked.iter().cloned());
        self.unshared.extend(more.unshared.iter().cloned());
        self.partial.extend(more.partial.iter().cloned());
        self.plain.extend(more.plain.iter().cloned());
        self.each_type |= more.each_type;
        self.const_eval |= more.const_eval;
    }
}

/// What each round of the last check took back. Without a file that we can read, there is nothing to go by.
pub fn load(place: &Path) -> Vec<Taken> {
    std::fs::read(place).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Keep that for the next check. If it can't be written, the next check is only slower.
pub fn save(place: &Path, rounds: &[Taken]) {
    let partial = place.with_extension(unique());
    let written = place.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&partial, serde_json::to_vec(rounds)?));
    if written.and_then(|()| std::fs::rename(&partial, place)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}
