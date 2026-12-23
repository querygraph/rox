//! Find which of a function's invariants hold, when they don't hold together.
//!
//! Rattle proves all that is said about a loop as one goal. So its answer doesn't say which invariant is wrong.
//! We take all of them back, and ask again with one more each time. One that fails may need another that comes later,
//! so those that failed get another turn as long as that adds one.

use std::collections::VecDeque;

#[derive(Debug)]
pub struct Trial {
    /// The one that the next answer is about.
    pub now: usize,
    waiting: VecDeque<usize>,
    kept: usize,
    failed: Vec<(usize, String)>,
    /// Whether one was kept since those in `failed` had their turn.
    has_news: bool,
    /// Why all of them together failed.
    why: String,
}

/// What an answer changes.
#[derive(Debug, Default, PartialEq)]
pub struct Step {
    pub drop: Option<usize>,
    pub add: Option<usize>,
    /// At the end, those that failed, and why.
    pub end: Option<Vec<(usize, String)>>,
}

impl Trial {
    /// Start with these, of which there are at least two. `now` is the first to ask about.
    pub fn new(all: Vec<usize>, why: String) -> Trial {
        let mut waiting: VecDeque<usize> = all.into();
        let now = waiting.pop_front().unwrap_or_default();
        Trial { now, waiting, kept: 0, failed: vec![], has_news: false, why }
    }

    /// Go on from the answer about `now`, which is why it failed, or None if it holds.
    pub fn next(&mut self, failure: Option<String>) -> Step {
        let mut step = Step::default();
        if let Some(why) = failure {
            step.drop = Some(self.now);
            self.failed.push((self.now, why));
        } else {
            self.kept += 1;
            self.has_news = true;
        }
        if self.waiting.is_empty() && self.has_news {
            self.has_news = false;
            self.waiting = self.failed.drain(..).map(|(i, _)| i).collect();
        }
        if self.waiting.len() == 1 && self.failed.is_empty() {
            // With this one, all are back, and we know that they fail.
            self.failed.extend(self.waiting.pop_front().map(|i| (i, self.why.clone())));
        }
        match self.waiting.pop_front() {
            Some(next) => (self.now, step.add) = (next, Some(next)),
            None => step.end = Some(std::mem::take(&mut self.failed)),
        }
        step
    }
}
