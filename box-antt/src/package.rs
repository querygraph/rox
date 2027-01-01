//! Bind each requested theorem to an actual checked declaration. The
//! compiler locates the definition. A textual search alone would also
//! find functions inside a literal, doc comment, or inactive namespace.
mod locked;

use crate::{
    blood::{self, Function, Known, Needs},
    tools::{self, sha},
};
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

#[derive(Deserialize, Serialize)]
pub struct Definition {
    pub name: String,
    pub file: String,
    pub hash: String,
    pub text: String,
    #[serde(skip)]
    pub line: u64,
    /// The model of the function, or why Box has none.
    #[serde(skip)]
    pub function: Option<Result<Function, String>>,
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub uses: Vec<Used>,
    /// Blood shows a service member separately, with its owner's hash.
    #[serde(default, skip_deserializing, skip_serializing_if = "Vec::is_empty")]
    pub service_operations: Vec<Used>,
}

impl Definition {
    pub fn model(&self) -> Result<&Function> {
        self.function.as_ref().context("the definition wasn't read")?.as_ref().map_err(|why| anyhow::anyhow!("{why}"))
    }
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

/// A definition that a selected function refers to, as Blood shows it.
#[derive(Serialize, Debug, Clone)]
pub struct Used {
    pub name: String,
    pub file: String,
    pub hash: String,
    pub text: String,
}

// A caller edge to a service can come from the needs clause alone. Also
// confirm the exact member whose arguments and result the model relies on.
fn confirm_operations(f: &Function, used: &BTreeMap<String, Used>, mut show: impl FnMut(&str) -> Result<Value>) -> Result<Vec<Used>> {
    f.replies
        .iter()
        .map(|(name, reply)| {
            let service = used.get(&reply.owner).with_context(|| format!("missing service for {name}"))?;
            let member = show(name).with_context(|| format!("Blood did not show service operation {name}"))?;
            ensure!(member["ok"] == true && member["name"] == *name, "Blood did not confirm service operation {name}");
            ensure!(member["hash"] == service.hash, "service hash mismatch for {name}");
            let text = member["text"].as_str().with_context(|| format!("missing signature for {name}"))?;
            ensure!(reply.matches(text), "service signature mismatch for {name}");
            Ok(Used { name: name.clone(), file: service.file.clone(), hash: service.hash.clone(), text: text.to_owned() })
        })
        .collect()
}

/// Fetch what the function refers to, until the parser has it all. Then ask Blood
/// whether each reference is what the names suggest. Return the function, or why it has no model.
fn follow(
    d: &Definition,
    prove: bool,
    known: &mut Known,
    used: &mut BTreeMap<String, Used>,
    fetch: &mut Fetch,
    callers: &mut Callers,
) -> Result<Result<Function, String>> {
    let f = loop {
        match blood::read(&d.name, &d.text, known) {
            Ok(f) => break f,
            Err(e) => {
                let Some(Needs(name)) = e.downcast_ref::<Needs>() else { return Ok(Err(format!("{e:#}"))) };
                ensure!(known.len() < 1 << 14, "too many definitions");
                let found = fetch(name)?;
                if let Ok(found) = &found {
                    used.insert(name.clone(), found.clone());
                }
                known.insert(name.clone(), found.map(|u| u.text));
            }
        }
    };
    for (user, name) in &f.edges {
        if !callers(name)?.contains(user) {
            return Ok(Err(format!("Blood doesn't confirm that {user} refers to {name}")));
        }
    }
    if !prove {
        return Ok(Ok(f));
    }
    let settled = blood::settle(&d.name, &d.text, known).map_err(|e| format!("{e:#}"));
    if let Ok(model) = &settled {
        for (user, name) in model.edges.difference(&f.edges) {
            if !callers(name)?.contains(user) {
                return Ok(Err(format!("Blood doesn't confirm that {user} refers to {name}")));
            }
        }
    }
    Ok(settled)
}

type Fetch<'a> = dyn FnMut(&str) -> Result<Result<Used, String>> + 'a;
type Callers<'a> = dyn FnMut(&str) -> Result<BTreeSet<String>> + 'a;

pub struct Package {
    pub root: PathBuf,
    pub input: Value,
    pub files: Files,
    pub definitions: Vec<Definition>,
    pub compiler: PathBuf,
    pub unit: String,
    /// The text of each name that a selected function refers to, or why there is none.
    pub known: Known,
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Read the selected functions, or every function of the package if none is selected.
/// To prove them, find the invariants of their loops too.
pub fn checked(dir: &Path, names: &[String], seconds: u64, prove: bool, mut record: Option<&mut crate::record::Recorder>) -> Result<Package> {
    let root = dir.canonicalize()?;
    let files = sources(&root)?;
    let lock = locked::read(&root)?;
    let compiler = tools::find(crate::blood_program())?;
    let digest = sha(fs::read(&compiler)?);
    let version = tools::run(Command::new(&compiler).arg("--version").current_dir(&root), seconds)?.trim().to_string();
    let known =
        version.strip_prefix("blood ").and_then(|v| v.split_ascii_whitespace().next()).is_some_and(|v| ["0.0.25", "0.0.26", "0.0.28", "0.0.29"].contains(&v));
    ensure!(known, "expected Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29, found {version}");
    let store = tempfile::tempdir()?;
    let command = |words: &[&str]| {
        let mut cmd = Command::new(&compiler);
        cmd.current_dir(&root)
            .env("BLOOD_NO_VERDICT_CACHE", "1")
            .env("BLOOD_CALLS", "off")
            .env("BLOOD_THREADS", "1")
            .env("BLOOD_JOBS", "1")
            .arg("--db")
            .arg(store.path())
            .arg("--json")
            .args(words);
        cmd
    };
    let query_any = |words: &[&str]| -> Result<Value> { Ok(serde_json::from_str(&tools::run(&mut command(words), seconds)?)?) };
    let query = |words: &[&str]| -> Result<Value> {
        let j = query_any(words)?;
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
    let unit = locked::unit(&root, &files, &check["packages"], lock.as_deref())?;
    let mut wanted = BTreeSet::new();
    for name in names {
        ensure!(name.split('.').all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')), "expected a Blood definition name");
        let key = if name.contains('.') { name.clone() } else { format!("{unit}.{name}") };
        ensure!(wanted.insert(key), "duplicate selection {name}");
    }
    if names.is_empty() {
        let listed = query_any(&["map", ".", "--kind=fn", "--names", "--all"])?;
        for f in listed.as_array().context("unexpected answer to blood map")? {
            let (Some(name), Some(file)) = (f["name"].as_str(), f["file"].as_str()) else { bail!("unexpected answer to blood map") };
            if files.contains_key(file) {
                wanted.insert(name.to_owned());
            }
        }
    }
    ensure!(!wanted.is_empty(), "the package has no functions");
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
    ensure!(items.len() == wanted.len(), "missing definition");
    let mut known = Known::new();
    let mut used = BTreeMap::new();
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut fetch = |name: &str| -> Result<Result<Used, String>> {
        let mut j = match query(&["show", name, name]) {
            Ok(j) => j,
            Err(e) if format!("{e:#}").contains(&format!("\"missing\":[{name:?}")) => return Ok(Err("Blood knows no such definition".into())),
            Err(e) => return Err(e),
        };
        let mut entries: Vec<Definition> = serde_json::from_value(j["items"].take())?;
        let (Some(d), true) = (entries.pop(), entries.is_empty()) else { bail!("incomplete response to blood show") };
        ensure!(is_hash(&d.hash), "unexpected Blood binding");
        if d.name != name {
            // Blood also finds a name of its library without `std`.
            return Ok(Err(format!("Blood takes it for {}", d.name)));
        }
        if !files.contains_key(&d.file) {
            return Ok(Err("it belongs to another package".into()));
        }
        located(&root, &files, &d)?;
        Ok(Ok(Used { name: d.name, file: d.file, hash: d.hash, text: d.text }))
    };
    let mut callers = |name: &str| -> Result<BTreeSet<String>> {
        if let Some(found) = edges.get(name) {
            return Ok(found.clone());
        }
        let mut cmd = command(&["show", "--callers", "--kind=all", name]);
        let raw = tools::run(&mut cmd, seconds)?;
        let j: Value = serde_json::from_str(&raw)?;
        ensure!(j["binding"] == name && j["mode"] == "direct" && j["edges"] == "all", "unexpected answer about the callers of {name}");
        if let Some(record) = &mut record {
            record.callers(name, &cmd, &raw)?;
        }
        let found =
            j["callers"].as_array().context("missing callers")?.iter().filter_map(|c| c["binding"].as_str().map(str::to_owned)).collect::<BTreeSet<_>>();
        edges.insert(name.to_owned(), found.clone());
        Ok(found)
    };
    let mut members = BTreeMap::new();
    for d in items.values_mut() {
        let function = follow(d, prove, &mut known, &mut used, &mut fetch, &mut callers)?.and_then(|f| {
            d.service_operations = confirm_operations(&f, &used, |name| {
                let found = members.entry(name.to_owned()).or_insert_with(|| query(&["show", name]).map_err(|e| format!("{e:#}")));
                found.clone().map_err(anyhow::Error::msg)
            })
            .map_err(|e| format!("{e:#}"))?;
            let names = f.edges.iter().map(|(_, name)| name).collect::<BTreeSet<_>>();
            d.uses = names.into_iter().filter_map(|name| used.get(name).cloned()).collect();
            Ok(f)
        });
        d.function = Some(function);
    }
    let mut input = json!({"version":version,"compiler_sha256":digest,"head":check["head"],"roots":check["roots"],"bindings":check["bindings"]});
    if check["packages"].as_array().is_some_and(|p| p.len() > 1) {
        input["checked_packages"] = check["packages"].clone();
        input["package_lock_sha256"] = json!(sha(lock.context("missing package.lock")?));
    }
    let package = Package { root, input, files, compiler, definitions: items.into_values().collect(), unit, known };
    Ok(package)
}

impl Package {
    pub fn unchanged(&self) -> Result<()> {
        if let Some(expected) = self.input.get("package_lock_sha256") {
            ensure!(locked::read(&self.root)?.is_some_and(|file| *expected == sha(file)), "package.lock changed during proof");
        }
        ensure!(
            self.files == sources(&self.root)? && self.input["compiler_sha256"] == sha(fs::read(&self.compiler)?),
            "Blood or the package changed during proof"
        );
        Ok(())
    }
}

#[test]
fn service_operation_must_match_its_declaration() {
    let name = "reading.Meter";
    let text = "namespace reading; pub service Meter { fn at(i: u8) -> u8; }";
    let known = Known::from([(name.to_owned(), Ok(text.into()))]);
    let used = BTreeMap::from([(name.to_owned(), Used { name: name.into(), file: "reading.blood".into(), hash: "owner".into(), text: text.into() })]);
    let f = blood::read("reading.get", "namespace reading; pub fn get() -> u8 needs { Meter } { Meter.at(3) }", &known).unwrap();
    let answer = json!({"ok":true, "name":"reading.Meter.at","hash":"owner","text":"fn at(i:u8)->u8;"});
    let found = confirm_operations(&f, &used, |requested| {
        assert_eq!(requested, "reading.Meter.at");
        Ok(answer.clone())
    })
    .unwrap();
    assert_eq!(found[0].text, "fn at(i:u8)->u8;");
    for (key, wrong) in [("ok", json!(false)), ("name", json!("reading.Other.at")), ("hash", json!("other")), ("text", json!("fn at(i: u16) -> u8;"))] {
        let mut response = answer.clone();
        response[key] = wrong;
        assert!(confirm_operations(&f, &used, |_| Ok(response.clone())).is_err(), "{key}");
    }
    assert!(confirm_operations(&f, &used, |_| bail!("missing")).is_err());
    assert!(confirm_operations(&f, &BTreeMap::new(), |_| Ok(answer.clone())).is_err());
}
