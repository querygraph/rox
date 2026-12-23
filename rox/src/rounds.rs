//! Run several checks at once, and share their builds.
//!
//! Each check runs in its own thread and asks for a build when it needs one. When every check that is still
//! running waits for a build, one build proves all that they asked for, and Rattle's steps share the cores.
//! Each check keeps its own rounds and its own answer, as if it had run alone.

use crate::Unavailable;
use crate::rattle::{Build, Crates, Verdicts};
use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, MutexGuard};

struct State {
    running: usize,
    asked: usize,
    round: usize,
    waiting: Crates,
    results: Result<Verdicts, Unavailable>,
}

struct Rounds<'a> {
    build: &'a Build<'a>,
    state: Mutex<State>,
    changed: Condvar,
}

impl Rounds<'_> {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn ask(&self, crates: &Crates) -> Result<Verdicts, Unavailable> {
        let mut state = self.lock();
        let (mine, mut given) = (state.round, BTreeMap::new());
        for (name, package) in crates {
            // Two checks can ask about different copies of one crate, and each needs its own answer.
            let (mut alias, mut n) = (name.clone(), 1);
            while state.waiting.get(&alias).is_some_and(|there| there != package) {
                n += 1;
                alias = format!("{name}_{n}");
            }
            state.waiting.insert(alias.clone(), package.clone());
            given.insert(name.clone(), alias);
        }
        state.asked += 1;
        self.go_if_ready(&mut state);
        while state.round == mine {
            state = self.changed.wait(state).unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        let results = state.results.as_ref().map_err(Clone::clone)?;
        Ok(given.into_iter().filter_map(|(name, alias)| Some((name, results.get(&alias)?.clone()))).collect())
    }

    fn go_if_ready(&self, state: &mut State) {
        if state.waiting.is_empty() || state.asked < state.running {
            return;
        }
        state.results = (self.build)(&std::mem::take(&mut state.waiting));
        state.asked = 0;
        state.round += 1;
        self.changed.notify_all();
    }
}

/// A check that has ended doesn't hold up the others, even if it ended badly.
struct Leaving<'a, 'b>(&'a Rounds<'b>);

impl Drop for Leaving<'_, '_> {
    fn drop(&mut self) {
        let mut state = self.0.lock();
        state.running -= 1;
        self.0.go_if_ready(&mut state);
    }
}

/// What each job gives, in the same order. A job gets a `build` to ask.
pub fn run<T: Send>(jobs: Vec<impl FnOnce(&Build) -> T + Send>, build: &Build) -> Vec<T> {
    let state = State { running: jobs.len(), asked: 0, round: 0, waiting: Crates::new(), results: Ok(Verdicts::new()) };
    let rounds = &Rounds { build, state: Mutex::new(state), changed: Condvar::new() };
    std::thread::scope(|scope| {
        let start = |job: _| {
            scope.spawn(move || {
                let _leaving = Leaving(rounds);
                let job: Box<dyn FnOnce(&Build) -> T + Send> = job;
                job(&|crates: &Crates| rounds.ask(crates))
            })
        };
        let threads: Vec<_> = jobs.into_iter().map(|job| start(Box::new(job))).collect();
        threads.into_iter().map(|t| t.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}
