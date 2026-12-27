//! Remember what Rattle said about a crate, so that the same files aren't proved twice.
//!
//! An answer is kept under a hash of everything that could change it: the exact Rattle, and all that Rox sends it for the crate,
//! which is its files, those of the crates that it uses, the commands and the tactic. How Rox reads the reply isn't part of
//! what is sent, so `ANSWERS` stands for that. A change to `rattle.rs` that only moves code keeps every answer.
//! Only a proof, or a failure at a named place in the crate, is kept. A crash is always tried again, and a crate that took too long
//! is tried again after a day, or if it may take longer now.

use crate::Unavailable;
use crate::rattle::{Build, Crates, GUESS, Made, Package, Verdict, Verdicts, cache, minutes, place};
use crate::rules::sha256;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Raise this when Rox reads Rattle's reply in another way, or keeps something else of it. All answers are then asked again.
pub const ANSWERS: u32 = 1;
/// Answers from before `ANSWERS` were kept under the text of all of `rattle.rs`, as it was then. They count while `ANSWERS` is 1.
const READER: &str = include_str!("reader-1.txt");

/// The file that holds the answer about a crate. Two crates with the same files, names and commands share one.
fn kept(folder: &Path, version: &str, name: &str, package: &std::sync::Arc<Package>) -> Result<PathBuf, Unavailable> {
    let sent = place(name, package, &mut Made::new())?;
    Ok(folder.join(format!("{}.json", sha256(format!("{version}\n{ANSWERS}\n{}\n{}", sent.hash, package.digest()).as_bytes()))))
}

/// What identifies the Rattle in use, and the code that starts it.
pub fn version() -> String {
    grotto_prover::fingerprint()
}

/// Ask `build` only about what it hasn't answered. The answers are in `folder`.
pub fn remembered(crates: &Crates, build: &Build, folder: &Path, version: &str) -> Result<Verdicts, Unavailable> {
    counted(crates, build, folder, version, &AtomicUsize::new(0))
}

/// Count answers loaded from the persistent cache, including speculative copies.
/// Several answers may come from one build. Neither count measures proved functions.
pub fn counted(crates: &Crates, build: &Build, folder: &Path, version: &str, hits: &AtomicUsize) -> Result<Verdicts, Unavailable> {
    let before = |package: &Package| folder.join(format!("{}.json", sha256(format!("{version}\n{}\n{READER}", package.digest()).as_bytes())));
    let (mut found, mut fresh, mut places) = (Verdicts::new(), Crates::new(), std::collections::BTreeMap::new());
    for (name, package) in crates {
        let place = kept(folder, version, name, package)?;
        // One that was late counts if it had at least the time that this one would get.
        let allowed = if package.quick > 0 { minutes().min(package.quick / 60) } else { minutes() };
        let known = load(&place, allowed).or_else(|| load(&before(package), allowed).inspect(|verdict| save(&place, verdict)));
        places.insert(name.clone(), place);
        match known {
            Some(verdict) => drop(found.insert(name.clone(), verdict)),
            None => drop(fresh.insert(name.clone(), package.clone())),
        }
    }
    hits.fetch_add(found.len(), Relaxed);
    let needed: Crates = fresh.iter().filter(|(name, _)| !name.contains(GUESS)).map(|(name, package)| (name.clone(), package.clone())).collect();
    // Nobody waits for a guess alone, and one that goes wrong takes nothing else with it.
    if !needed.is_empty() {
        let start = std::time::Instant::now();
        let answers = build(&fresh).or_else(|why| if needed.len() < fresh.len() { build(&needed) } else { Err(why) });
        timed(&fresh, start.elapsed().as_secs_f64(), answers.as_ref().ok());
        let answers = answers?;
        for (name, verdict) in answers {
            if verdict.proved || verdict.late || !verdict.problems.is_empty() && verdict.problems.iter().all(|p| !p.file.is_empty() && p.line > 0) {
                save(&places[&name], &verdict);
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

/// To see where a check's time goes: ROX_TIMES names a file that gets a line for each time Rattle is asked, with the seconds
/// that it took, waiting for other checks included, and the crates that were late.
fn timed(asked: &Crates, seconds: f64, answers: Option<&Verdicts>) {
    let Some(file) = std::env::var_os("ROX_TIMES") else { return };
    let late: Vec<&String> = answers.into_iter().flatten().filter(|(_, verdict)| verdict.late).map(|(name, _)| name).collect();
    let line =
        serde_json::json!({"seconds": (seconds * 10.0).round() / 10.0, "crates": asked.keys().collect::<Vec<_>>(), "late": late, "failed": answers.is_none()});
    let written = std::fs::OpenOptions::new().create(true).append(true).open(file);
    let _ = written.and_then(|mut file| std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes()));
}

fn load(place: &Path, allowed: u32) -> Option<Verdict> {
    let found: Verdict = serde_json::from_slice(&std::fs::read(place).ok()?).ok()?;
    let is_fresh = || std::fs::metadata(place).ok()?.modified().ok()?.elapsed().ok().map(|age| age.as_secs() < 24 * 60 * 60);
    (!found.late || found.minutes >= allowed && is_fresh() == Some(true)).then(|| found.explained())
}

/// Without room to write it, the answer is only asked again.
fn save(place: &Path, verdict: &Verdict) {
    let partial: PathBuf = place.with_extension(crate::rattle::unique());
    let written = place.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&partial, serde_json::to_vec(verdict)?));
    if written.and_then(|()| std::fs::rename(&partial, place)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}
