//! What Rox says about a crate.

use crate::approvals::{Approval, Review};
use crate::conditions::TARGET;
use crate::examples::{Example, Tested};
use crate::rules::sha256;
use crate::scripts::SET;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reason {
    pub line: usize,
    pub message: String,
    pub goal: String,
}

impl Reason {
    pub fn new(line: usize, message: impl Into<String>) -> Reason {
        Reason { line, message: message.into(), goal: String::new() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuleVerdict {
    pub line: usize,
    pub text: String,
    /// yes, no, unknown, not asked for a `decreases` without `ends`, or callers for a `requires`, which each of them has to meet
    pub proved: &'static str,
    /// What came of testing it, if it isn't proved and Rox may run the code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested: Option<Tested>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verdict {
    pub file: String,
    pub name: String,
    pub line: usize,
    pub end_line: usize,
    /// yes, yes if the functions set aside are, no, or unknown
    pub safe: &'static str,
    /// never, only when its rule says, may, or unknown
    pub panics: &'static str,
    pub reasons: Vec<Reason>,
    pub rules: Vec<RuleVerdict>,
    /// Its name, with `#2` and so on after the first of that name in a file.
    pub id: String,
    /// yes, no, unknown or not asked
    pub ends: &'static str,
    pub example: Option<Example>,
    /// What a person approves.
    pub promise: Option<Value>,
    /// Rattle assumes that the methods of a type parameter don't panic.
    pub assumes_type_parameters: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Place {
    pub file: String,
    pub line: usize,
    pub message: String,
}

/// Something that every other answer takes to be safe.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Aside {
    pub file: String,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// The other crate that it is in.
    #[serde(rename = "crate", skip_serializing_if = "Option::is_none")]
    pub other: Option<String>,
}

/// The CLI's request and work across the whole crate. A cache hit can't date a proof.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Verification {
    pub rattle: &'static str,
    pub prover_sha256: &'static str,
    pub fresh: bool,
    pub cache_hits: usize,
    pub prover_batches: usize,
    pub ends: bool,
    pub examples: bool,
    pub build_scripts: bool,
    /// When a file was selected, only its functions have to pass for a successful exit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_file: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    format: &'static str,
    pub folder: String,
    /// The SHA-256 of the program that made this report, since two builds can have one version.
    pub program: &'static str,
    /// The features that were on. Code for others wasn't checked.
    pub features: Vec<String>,
    /// Each `cfg` that a build script set.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cfgs: Vec<String>,
    /// The system that the code was checked for.
    pub target: &'static str,
    /// The SHA-256 of each file that was checked.
    pub sources: Map<String, Value>,
    /// The same for the files of the project that uses this crate, if the check was asked for by the crate's name. They choose its features and
    /// the versions of what it uses, and aren't part of it.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub workspace: Map<String, Value>,
    /// The same for each file that a build script wrote and an `include!` brought in. They aren't part of the crate as it is published.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub generated: Map<String, Value>,
    pub uses: BTreeSet<Used>,
    pub functions: Vec<Verdict>,
    /// Places that Rattle or Rox can't read.
    pub refused: Vec<Place>,
    pub notes: Vec<String>,
    pub aside: Vec<Aside>,
    /// How each rule in an exported file stands.
    pub approvals: Vec<Approval>,
    /// Coverage of the crate's promises, only for `--require-reviewed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<Verification>,
    /// Places outside a body that Rattle can't read, which Rox left out with what needs them.
    #[serde(skip)]
    pub left_out: Vec<Place>,
    pub builds: usize,
}

/// A crate that the checked one uses, itself or through others. An answer holds with the crates that are listed, and may not with others.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Used {
    pub name: String,
    pub version: String,
    /// `crates.io`, `registry` for another one, `git`, or `path` for a folder. Not where that is, which can be private.
    pub source: &'static str,
    /// Whether its folder has the record of `rox roxify`. Without one, a crate from elsewhere than crates.io can be changed all the same.
    pub changed: bool,
    /// What the lock file has for its archive. A folder and a git repository have none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<String>,
}

/// The SHA-256 of this program, or nothing if it can't read itself.
fn program() -> &'static str {
    static FOUND: OnceLock<String> = OnceLock::new();
    FOUND.get_or_init(|| std::env::current_exe().and_then(std::fs::read).map(|bytes| sha256(&bytes)).unwrap_or_default())
}

impl Report {
    pub fn new(folder: String, features: &[String], sources: Map<String, Value>) -> Report {
        let (set, features): (Vec<String>, Vec<String>) = features.iter().cloned().partition(|f| f.starts_with(SET));
        Report {
            format: "rox-check-1",
            folder,
            features,
            cfgs: set.iter().filter_map(|f| f.strip_prefix(SET)).map(str::to_string).collect(),
            target: TARGET,

            sources,
            program: program(),
            workspace: Map::new(),
            generated: Map::new(),
            uses: BTreeSet::new(),
            functions: vec![],
            refused: vec![],
            notes: vec![],
            aside: vec![],
            approvals: vec![],
            review: None,
            verification: None,
            left_out: vec![],
            builds: 0,
        }
    }
}
