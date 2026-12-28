//! What the tests share: the samples, and Blood's kept answers about them.

use blood_box::blood::{Blood, Kept};
use blood_box::package::Package;
use blood_box::verdicts;
use grotto_verdicts::Verdict;
use std::path::{Path, PathBuf};

pub fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples")
}

/// The versions of Blood whose answers are kept for a sample.
pub fn versions(sample: &str) -> Vec<String> {
    let kept = std::fs::read_dir(samples().join(sample).join("answers")).expect("the answers of a sample");
    let mut all: Vec<String> = kept.map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

pub fn kept(sample: &str, version: &str) -> (Package, Kept) {
    let folder = samples().join(sample);
    let answers = folder.join("answers").join(version);
    (Package::read(&folder).expect("a package"), Kept { answers, version: samples().join(format!("blood-{version}.txt")) })
}

/// A function's name, its verdict, and the verdict on what was asked of it, if anything was.
pub type Short = (String, Verdict, Option<Verdict>);

/// What Box says about each function, shortly, with the exit status.
pub fn said(blood: &dyn Blood, package: &Package) -> (Vec<Short>, u8) {
    let outcome = verdicts::of(blood, package).expect("a report");
    let one = |each: &grotto_verdicts::Function| {
        assert!(each.asked.len() <= 1 && each.asked.iter().all(|asked| asked.text == verdicts::ASKED), "{}: {:?}", each.function, each.asked);
        (each.function.clone(), each.verdict, each.asked.first().map(|asked| asked.verdict))
    };
    (outcome.verdicts.functions.iter().map(one).collect(), outcome.status)
}

/// The same as `said` gives, written with less.
pub fn expected(all: &[(&str, Verdict, Option<Verdict>)]) -> Vec<Short> {
    all.iter().map(|(name, verdict, asked)| (name.to_string(), *verdict, *asked)).collect()
}

/// Runs the program itself, with a script in place of Blood that gives the kept answers.
#[cfg(unix)]
pub fn run(words: &[&str], sample: &str, version: &str) -> std::process::Output {
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_box"));
    program.args(words).env("BOX_BLOOD", Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/kept-blood.sh"));
    program.env("KEPT", samples().join(sample).join("answers").join(version)).env("KEPT_VERSION", samples().join(format!("blood-{version}.txt")));
    program.output().expect("to run box")
}

/// A copy of a sample's Blood files in a new folder, for a test that changes them. Whoever asks for it removes it.
pub fn copy_of(sample: &str, name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("box-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder");
    for entry in std::fs::read_dir(samples().join(sample)).expect("the sample") {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|ending| ending == "blood") {
            std::fs::copy(&path, folder.join(path.file_name().expect("a name"))).expect("to copy");
        }
    }
    folder
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
