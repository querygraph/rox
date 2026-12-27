//! The tests that need no prover. `rox-dev confirm` asks real Rattle.

mod answers;
mod bridge;
mod cargo;
mod checks;
mod cow;
mod examples;
mod expand;
mod foresight;
mod guide;
mod needing;
mod pinned;
mod reading;
mod roxify;
mod scripts;
mod site;
mod through;
mod trial;
mod verdicts;
mod without;
mod written;

use rox::check::check;
use rox::krate::Crate;
use rox::rattle::{Crates, Goal, Package, Problem, Verdict};
use rox::report::Report;
use std::path::PathBuf;
use std::sync::Arc;

/// A folder that goes when this does.
pub struct Folder(pub PathBuf);

impl Default for Folder {
    fn default() -> Folder {
        let path = std::env::temp_dir().canonicalize().unwrap().join(format!("rox-test-{}", rox::rattle::unique()));
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }
}

impl Folder {
    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn one_file(folder: &str, text: &str) -> Crate {
    let files = vec![("file.rs".to_string(), text.chars().collect())];
    Crate { folder: folder.into(), root: "file.rs".to_string(), files, edition: "2024".to_string(), ..Crate::default() }
}

pub fn yes() -> Verdict {
    Verdict { proved: true, problems: vec![], ..Verdict::default() }
}

pub fn no(problems: Vec<Problem>) -> Verdict {
    Verdict { proved: false, problems, ..Verdict::default() }
}

pub fn problem(message: &str, file: &str, line: usize, column: usize) -> Problem {
    Problem { message: message.to_string(), file: file.to_string(), line, column, goals: vec![] }
}

pub fn with_goal(problem: Problem, name: &str, line: usize, text: &str) -> Problem {
    Problem { goals: vec![Goal { name: name.to_string(), line, text: text.to_string() }], ..problem }
}

/// The report on one file. `plain` and `marked` stand in for Rattle, and get the text of each copy.
pub fn report(text: &str, ends: bool, plain: impl Fn(&str) -> Verdict + Sync, marked: impl Fn(&str) -> Verdict + Sync) -> Report {
    let answer = |(name, package): (&String, &Arc<Package>)| {
        let text = package.files.get("lib.rt").or(package.files.get("file.rs")).unwrap();
        (name.clone(), if name.ends_with("_safe") { plain(text) } else { marked(text) })
    };
    let build = |crates: &Crates| Ok(crates.iter().map(answer).collect());
    check(Arc::new(one_file("/x", text)), &build, ends, false).unwrap()
}

pub fn panics(report: &Report) -> Vec<&str> {
    report.functions.iter().map(|v| v.panics).collect()
}

pub fn safe(report: &Report) -> Vec<&str> {
    report.functions.iter().map(|v| v.safe).collect()
}
