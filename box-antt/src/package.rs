//! Bind each requested theorem to an actual checked declaration. The
//! compiler locates the definition. A textual search alone would also
//! find functions inside a literal, doc comment, or inactive namespace.
use crate::tools::{self, sha};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

type Files = BTreeMap<String, String>;

fn record(root: &Path, dir: &Path, out: &mut Files) -> Result<()> {
    for ent in fs::read_dir(dir)? {
        let ent = ent?;
        let path = ent.path();
        let ty = ent.file_type()?;
        // Same visible files as the Box connector, VS Code and linux-blood.sh.
        if ent.file_name().as_encoded_bytes().starts_with(b".") {
            continue;
        }
        ensure!(!ty.is_symlink(), "symlink in package: {}", path.display());
        if ty.is_dir() {
            record(root, &path, out)?;
        }
        if path.extension().is_some_and(|s| s == "blood") {
            ensure!(ty.is_file(), "expected a regular file");
            let key = path.strip_prefix(root)?.to_str().context("non UTF-8 filename")?.to_owned();
            out.insert(key, sha(fs::read(path)?));
        }
    }
    Ok(())
}

pub fn sources(root: &Path) -> Result<Files> {
    let mut files = BTreeMap::new();
    record(root, root, &mut files)?;
    ensure!(files.contains_key("package.blood"), "pass the directory containing package.blood");
    Ok(files)
}

#[derive(Deserialize, Serialize, Debug)]
pub struct Definition {
    pub name: String,
    pub file: String,
    pub hash: String,
    pub text: String,
    #[serde(skip)]
    pub line: u64,
}

fn located(root: &Path, files: &Files, d: &Definition) -> Result<u64> {
    let expected = files.get(&d.file).context("Blood did not name a file in this package")?;
    let file = fs::read(root.join(&d.file))?;
    ensure!(&sha(&file) == expected, "{} changed while reading", d.file);
    let source = std::str::from_utf8(&file)?.replace("\r\n", "\n");
    let declaration = d.text.replace("\r\n", "\n");
    let body = if declaration.starts_with("namespace ") { declaration.split_once(";\n").context("unexpected Blood namespace")?.1 } else { &declaration };
    let mut matches = source.match_indices(body);
    let (pos, _) = matches.next().with_context(|| format!("{} does not contain the compiler's declaration of {}", d.file, d.name))?;
    ensure!(matches.next().is_none(), "ambiguous declaration location for {}", d.name);
    let lines = source[..pos].bytes().filter(|b| *b == b'\n').count();
    let index = body
        .lines()
        .position(|s| {
            let mut ts = s.split_ascii_whitespace();
            match ts.next() {
                Some("fn") => true,
                Some("pub" | "priv") => ts.next() == Some("fn"),
                _ => false,
            }
        })
        .unwrap_or(0);
    Ok((lines + index + 1) as u64)
}

pub struct Package {
    pub root: PathBuf,
    pub input: Value,
    pub files: Files,
    pub definitions: Vec<Definition>,
    pub compiler: PathBuf,
    pub unit: String,
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn checked(dir: &Path, names: &[String], seconds: u64) -> Result<Package> {
    let root = dir.canonicalize()?;
    let files = sources(&root)?;
    let compiler = tools::find(crate::blood_program())?;
    let digest = sha(fs::read(&compiler)?);
    let version = tools::run(Command::new(&compiler).arg("--version").current_dir(&root), seconds)?.trim().to_string();
    ensure!(version.split_ascii_whitespace().take(2).eq(["blood", "0.0.25"]), "expected Blood 0.0.25, found {version}");
    let store = tempfile::tempdir()?;
    let query = |words: &[&str]| -> Result<Value> {
        let output = tools::run(
            Command::new(&compiler)
                .current_dir(&root)
                .env("BLOOD_NO_VERDICT_CACHE", "1")
                .env("BLOOD_CALLS", "off")
                .env("BLOOD_THREADS", "1")
                .env("BLOOD_JOBS", "1")
                .arg("--db")
                .arg(store.path())
                .arg("--json")
                .args(words),
            seconds,
        )?;
        let j: Value = serde_json::from_str(&output)?;
        ensure!(j["ok"] == true, "Blood did not accept {}", words[0]);
        Ok(j)
    };
    let check = query(&["check", "."])?;
    ensure!(
        check["stage"] == "check"
            && check["head"] == check["evaluated"]
            && ["head", "bindings", "roots"].iter().all(|k| check[*k].as_str().is_some_and(is_hash)),
        "unexpected Blood check report"
    );
    let unit = check["packages"].as_array().filter(|l| l.len() == 1).and_then(|l| l[0].as_str()).context("select one Blood package")?.to_owned();
    let mut wanted = BTreeSet::new();
    for name in names {
        ensure!(name.split('.').all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')), "expected a Blood definition name");
        let key = if name.contains('.') { name.clone() } else { format!("{unit}.{name}") };
        ensure!(wanted.insert(key), "duplicate selection {name}");
    }
    ensure!(!wanted.is_empty(), "select one or more definitions with --only");
    let mut items = BTreeMap::new();
    let selections = wanted.iter().map(String::as_str).collect::<Vec<_>>();
    for chunk in selections.chunks(64) {
        let mut args = vec!["show"];
        args.extend_from_slice(chunk);
        // Single-symbol show omits the path. In the list form Blood deduplicates
        // selections, and includes the file, definition hash and exact text.
        if chunk.len() == 1 {
            args.push(chunk[0]);
        }
        let mut j = query(&args)?;
        let entries: Vec<Definition> = serde_json::from_value(j["items"].take())?;
        ensure!(j["count"] == entries.len() && entries.len() == chunk.len(), "incomplete response to blood show");
        for mut d in entries {
            ensure!(wanted.contains(&d.name) && is_hash(&d.hash), "unexpected Blood binding");
            d.line = located(&root, &files, &d)?;
            if items.insert(d.name.clone(), d).is_some() {
                bail!("duplicate Blood definition");
            }
        }
    }
    ensure!(items.len() == names.len(), "missing definition");
    let input = json!({"version":version,"compiler_sha256":digest,"head":check["head"],"roots":check["roots"],"bindings":check["bindings"]});
    let package = Package { root, input, files, compiler, definitions: items.into_values().collect(), unit };
    Ok(package)
}

impl Package {
    pub fn unchanged(&self) -> Result<()> {
        ensure!(
            self.files == sources(&self.root)? && self.input["compiler_sha256"] == sha(fs::read(&self.compiler)?),
            "Blood or the package changed during proof"
        );
        Ok(())
    }
}
