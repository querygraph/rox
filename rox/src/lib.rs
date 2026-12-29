//! Prove things about ordinary Rust, using Rattle and AnTT.

/// A pattern that is compiled once.
macro_rules! re {
    ($pattern:literal) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a pattern that we wrote"));
        &*PATTERN
    }};
}

pub mod agree;
pub mod approvals;
pub mod bridge;
pub mod cargo;
pub mod check;
mod claims;
pub mod cli;
mod companion;
pub mod compare;
pub mod conditions;
pub mod cow;
pub mod examples;
pub mod expand;
pub mod explain;
pub mod file;
pub mod foresight;
pub mod krate;
pub mod ledger;
pub mod memory;
pub mod needing;
pub mod pinned;
pub mod rattle;
pub mod reach;
pub mod report;
pub mod rounds;
pub mod roxify;
pub mod rules;
pub mod scripts;
pub mod setup;
pub mod source;
pub mod status;
pub mod through;
pub mod trial;
pub mod verdicts;
pub mod without;
pub mod work;
pub mod written;

/// Why a check couldn't run, so that nothing is known.
#[derive(Clone, Debug, PartialEq)]
pub struct Unavailable(pub String);

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unavailable {}

/// A failure to do something with a file, which it names.
pub fn at(path: &std::path::Path) -> impl Fn(std::io::Error) -> Unavailable + '_ {
    move |error| Unavailable(format!("{}: {error}", path.display()))
}
