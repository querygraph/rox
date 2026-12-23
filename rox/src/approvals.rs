//! Hold a crate to the rules that a person approved and exported from the editor.
//!
//! The file is the same on every machine: it names each source by its path from the file's own folder. A person
//! approves by putting a digest in it, and sees the change in review. This only compares, and never writes it.

use crate::krate::{Crate, relative, resolve};
use crate::source::get;
use crate::{Unavailable, at};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

const FORMAT: &str = "approved-rules-1";

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Approval {
    pub file: String,
    pub function: String,
    /// `approved`, `changed`, `gone`, or `not checked` if its file isn't in this crate.
    pub standing: &'static str,
}

/// How each approved rule stands. `digest` finds that of a function's rules now, by its file and its id.
pub fn compare(path: &Path, of: &Crate, digest: impl Fn(&str, &str) -> Option<String>) -> Result<Vec<Approval>, Unavailable> {
    let path = resolve(path);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let refuse = |why: String| Err(Unavailable(format!("{name} {why}")));
    let data: Value = serde_json::from_slice(&std::fs::read(&path).map_err(at(&path))?).map_err(|error| Unavailable(format!("{name}: {error}")))?;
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
        let inside = source.strip_prefix(&of.folder).ok().map(|_| relative(&source, &of.folder));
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
