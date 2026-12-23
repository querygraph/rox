//! Guess what a check will ask next, so that one build can answer several rounds.
//!
//! Each round takes back what the last build disproved. After a small edit, the rounds mostly take back the same things
//! as last time. So we keep what each round took back, and build the copies that would follow beside the one that is needed.
//! Without that, a caller of a function that may panic is likely to be next, and the code says who calls it.
//! A guess decides nothing. Its answer counts only if the check comes to ask about exactly that copy.

use crate::rattle::unique;
use crate::source::{Function, Token, last, tokens};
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
    pub guided: bool,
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
            guided: self.guided && !before.guided,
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
        self.guided |= more.guided;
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

/// A call in a function's body, as far as words show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// The last word of its path.
    pub name: String,
    /// The type that its path names, with `Self` and `self.` settled. Nothing if it names none.
    pub of: String,
    /// Whether it is a method, called on something other than `self`.
    pub method: bool,
}

/// The type that a function belongs to, as its name shows it.
fn owner(function: &Function) -> &str {
    let around = function.name.rsplit_once("::").map_or("", |(around, _)| last(around));
    if around.starts_with(char::is_uppercase) { around } else { "" }
}

impl Call {
    /// Whether it may call this function. `any` counts a method of that name on anything.
    pub fn may_be(&self, function: &Function, any: bool) -> bool {
        self.name == function.last() && if self.method { any && !owner(function).is_empty() } else { self.of == owner(function) }
    }
}

/// The calls in a function's body. One that a macro makes isn't seen.
pub fn calls(text: &[char], function: &Function) -> Vec<Call> {
    let items: Vec<Token> = tokens(&text[function.body..function.end]);
    let is = |at: Option<usize>, word: &str| at.and_then(|at| items.get(at)).is_some_and(|t| t.is(word));
    let mut found = vec![];
    for (i, item) in items.iter().enumerate().filter(|(_, item)| item.is_word()) {
        // After the name comes `(`, or types between `::<` and `>(`.
        let typed = is(Some(i + 1), "::") && is(Some(i + 2), "<");
        if !(is(Some(i + 1), "(") || typed) || is(i.checked_sub(1), "fn") {
            continue;
        }
        let (mut of, mut method) = (String::new(), false);
        if is(i.checked_sub(1), ".") {
            let on_self = is(i.checked_sub(2), "self") && !is(i.checked_sub(3), ".");
            (of, method) = (if on_self { owner(function).to_string() } else { of }, !on_self);
        } else if is(i.checked_sub(1), "::") {
            of = match i.checked_sub(2).map(|at| items[at].text.as_str()) {
                Some("Self") => owner(function).to_string(),
                Some(word) if word.starts_with(char::is_uppercase) => word.to_string(),
                Some(">") => "?".to_string(), // `<T as Trait>::f` or `Vec::<u8>::f`, which we don't follow
                _ => of,
            };
        }
        let call = Call { name: item.text.clone(), of, method };
        if !found.contains(&call) {
            found.push(call);
        }
    }
    found
}
