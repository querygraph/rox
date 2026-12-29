//! Box says what Blood's compiler proved about each function of a package, in the forms that Rox and Vox use.
//!
//! Blood has no prover beside its compiler. The compiler proves in advance that a check of arithmetic or of bounds can't fail,
//! and takes that check out. Every other check stays, and stops the program when it fails. `blood profile --prove` lists both
//! kinds for each function. Box asks Blood for that list and adds no proof of its own, so it never calls a whole function proved.

/// A pattern that is compiled once.
macro_rules! re {
    ($pattern:literal) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($pattern).expect("a pattern that we wrote"));
        &*PATTERN
    }};
}

pub mod blood;
pub mod check;
pub mod claims;
pub mod cli;
pub mod package;
pub mod report;
pub mod source;
pub mod verdicts;

/// Why Box has no answer: Blood is missing or failed, or something has a form that this Box doesn't know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable(pub String);

/// Why Blood refuses a package: it doesn't compile, or its tests fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused(pub String);

/// Why there is no report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    Refused(String),
    Unavailable(String),
}

impl From<Refused> for Stop {
    fn from(why: Refused) -> Stop {
        Stop::Refused(why.0)
    }
}

impl From<Unavailable> for Stop {
    fn from(why: Unavailable) -> Stop {
        Stop::Unavailable(why.0)
    }
}
