//! Remember what Rattle said about a crate, so that the same files aren't proved twice.
//!
//! An answer is kept under a hash of everything that could change it: the crate's files, how Rox
//! asks about them, and the exact Rattle.
//! Only a proof, or a failure at a named place in the crate, is kept. A crash is always tried again, and a crate that took too long
//! is tried again after a day, or if it may take longer now.

use crate::Unavailable;
use crate::rattle::{Build, Crates, GUESS, Package, Verdict, Verdicts, cache, minutes};
use crate::rules::sha256;
use std::path::{Path, PathBuf};

const READER: &str = include_str!("rattle.rs");

/// What identifies the Rattle in use, and the code that starts it.
pub fn version() -> String {
    grotto_prover::fingerprint()
}

/// Ask `build` only about what it hasn't answered. The answers are in `folder`.
pub fn remembered(crates: &Crates, build: &Build, folder: &Path, version: &str) -> Result<Verdicts, Unavailable> {
    let place = |package: &Package| folder.join(format!("{}.json", sha256(format!("{version}\n{}\n{READER}", package.digest()).as_bytes())));
    let (mut found, mut fresh) = (Verdicts::new(), Crates::new());
    for (name, package) in crates {
        match load(&place(package)) {
            Some(verdict) => drop(found.insert(name.clone(), verdict)),
            None => drop(fresh.insert(name.clone(), package.clone())),
        }
    }
    let needed: Crates = fresh.iter().filter(|(name, _)| !name.contains(GUESS)).map(|(name, package)| (name.clone(), package.clone())).collect();
    // Nobody waits for a guess alone, and one that goes wrong takes nothing else with it.
    if !needed.is_empty() {
        let answers = build(&fresh).or_else(|why| if needed.len() < fresh.len() { build(&needed) } else { Err(why) })?;
        for (name, verdict) in answers {
            if verdict.proved || verdict.late || !verdict.problems.is_empty() && verdict.problems.iter().all(|p| !p.file.is_empty() && p.line > 0) {
                save(&place(&fresh[&name]), &verdict);
            }
            found.insert(name, verdict);
        }
    }
    Ok(found)
}

/// A `build` that asks Rattle only about what it hasn't seen.
pub fn build(crates: &Crates) -> Result<Verdicts, Unavailable> {
    remembered(crates, &crate::rattle::build, &cache(), &version())
}

fn load(place: &Path) -> Option<Verdict> {
    let found: Verdict = serde_json::from_slice(&std::fs::read(place).ok()?).ok()?;
    let is_fresh = || std::fs::metadata(place).ok()?.modified().ok()?.elapsed().ok().map(|age| age.as_secs() < 24 * 60 * 60);
    (!found.late || found.minutes >= minutes() && is_fresh() == Some(true)).then(|| found.explained())
}

/// Without room to write it, the answer is only asked again.
fn save(place: &Path, verdict: &Verdict) {
    let partial: PathBuf = place.with_extension(crate::rattle::unique());
    let written = place.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&partial, serde_json::to_vec(verdict)?));
    if written.and_then(|()| std::fs::rename(&partial, place)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}
