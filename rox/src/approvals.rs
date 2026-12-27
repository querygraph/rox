//! Hold a crate to the rules that a person approved and exported from the editor.
//!
//! The file is the same on every machine: it names each source by its path from the file's own folder. A person
//! approves by putting a digest in it, and sees the change in review. This only compares, and never writes it.

use crate::krate::{Crate, relative, resolve};
use crate::report::Verdict;
use crate::source::get;
use crate::{Unavailable, at};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

const FORMAT: &str = "approved-rules-1";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Approval {
    pub file: String,
    pub function: String,
    /// `approved`, `changed`, `gone`, `not checked` for another file, or `missing` for a promise absent from a required review.
    pub standing: &'static str,
}

/// Counts functions with a caller-facing rule, once per function. Proof results are independent of review.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Review {
    pub promises: usize,
    pub approved: usize,
    pub complete: bool,
}

/// Check both directions. Every approval must still apply, and every promise must have an approval.
pub fn require_reviewed(path: &Path, of: &Crate, functions: &[Verdict]) -> Result<(Vec<Approval>, Review), Unavailable> {
    let path = resolve(path);
    let mut remaining = BTreeMap::new();
    for v in functions {
        if let Some(promise) = &v.promise {
            let digest = promise["digest"].as_str().ok_or_else(|| Unavailable(format!("{} has no digest for {}.", v.file, v.id)))?;
            remaining.insert((v.file.clone(), v.id.clone()), digest.to_string());
        }
    }
    let promises = remaining.len();
    let mut found = compare_in(&path, of, true, |file, id| remaining.remove(&(file.to_string(), id.to_string())))?;
    let folder = path.parent().unwrap_or(Path::new("/"));
    for (file, function) in remaining.into_keys() {
        let file = relative(&of.home.join(of.from_home(&file)), folder);
        found.push(Approval { file, function, standing: "missing" });
    }
    let approved = found.iter().filter(|each| each.standing == "approved").count();
    let complete = promises > 0 && approved == found.len() && approved == promises;
    Ok((found, Review { promises, approved, complete }))
}

/// How each approved rule stands. `digest` finds that of a function's rules now, by its file and its id.
pub fn compare(path: &Path, of: &Crate, digest: impl Fn(&str, &str) -> Option<String>) -> Result<Vec<Approval>, Unavailable> {
    compare_in(&resolve(path), of, false, digest)
}

fn compare_in(path: &Path, of: &Crate, all: bool, mut digest: impl FnMut(&str, &str) -> Option<String>) -> Result<Vec<Approval>, Unavailable> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let refuse = |why: String| Err(Unavailable(format!("{name} {why}")));
    let data: Value = serde_json::from_slice(&std::fs::read(path).map_err(at(path))?).map_err(|error| Unavailable(format!("{name}: {error}")))?;
    let Some(rules) = data["rules"].as_array().filter(|_| data["format"] == FORMAT && data["tool"] == "rox") else {
        return refuse("doesn't have rules approved for Rox.".to_string());
    };
    let mut found: Vec<Approval> = vec![];
    for rule in rules {
        let (Some(file), Some(function), Some(approved)) = (rule["file"].as_str(), rule["function"].as_str(), rule["digest"].as_str()) else {
            return refuse("has a rule without a file, a function or a digest.".to_string());
        };
        let twice = found.iter().any(|each| each.file == file && each.function == function);
        if file.contains('\\') || file.starts_with('/') || file.split('/').any(|part| part == "..") || twice {
            return refuse(format!("names {file} in a way that isn't portable, or twice."));
        }
        let source = path.parent().unwrap_or(Path::new("/")).join(file);
        // A #[path] module can be a checked file above src/. Keep the old folder scope for --approved.
        let inside = (all || source.starts_with(&of.folder)).then(|| relative(&source, &of.folder));
        let is_known = inside.as_ref().is_some_and(|inside| get(&of.files, inside).is_some());
        let standing = if source.exists() && !is_known {
            "not checked"
        } else {
            match inside.and_then(|inside| digest(&inside, function)) {
                None => "gone",
                Some(now) if now == approved => "approved",
                Some(_) => "changed",
            }
        };
        found.push(Approval { file: file.to_string(), function: function.to_string(), standing });
    }
    Ok(found)
}
