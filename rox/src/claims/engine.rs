//! The Rust engine called by Rat. Project commands never call this directly.
//! This first request covers safety and absence of panics in a standalone library.
use super::{directory, evidence::read, project::relative};
use crate::{cli, conditions, krate, rules::sha256, source, verdicts};
use grotto_verdicts::Verdict;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    format: String,
    engine: String,
    operation: String,
    root: PathBuf,
    target: String,
    units: Vec<Unit>,
    claims: Vec<Claim>,
    supplied: Vec<Value>,
    saved: Option<PathBuf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unit {
    name: String,
    source: String,
    symbol: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    name: String,
    kind: String,
    units: Vec<String>,
}

impl Request {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        let req: Self = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        if req.format != "engine-request-1"
            || req.engine != "rox"
            || !req.supplied.is_empty()
            || !matches!((req.operation.as_str(), req.saved.is_some()), ("check", false) | ("replay", true))
        {
            return Err("Expected a check or replay request for the Rust engine.".into());
        }
        if req.target != "x86_64-linux" && req.target != conditions::TARGET {
            return Err(format!("Rattle checks Rust for {}.", conditions::TARGET));
        }
        let ([unit], [claim]) = (req.units.as_slice(), req.claims.as_slice()) else {
            return Err("Send one Rust unit and one safety claim per request.".into());
        };
        if !relative(&unit.source)
            || !Path::new(&unit.source).ends_with("src/lib.rs")
            || [&unit.name, &unit.symbol, &claim.name].iter().any(|s| s.trim().is_empty() || s.contains(char::is_control))
            || claim.kind != "safety"
            || claim.units.as_slice() != std::slice::from_ref(&unit.name)
        {
            return Err("Expected one named safety claim about a function in src/lib.rs.".into());
        }
        Ok(req)
    }
}

type Output = BTreeMap<String, Vec<u8>>;

/// Keep the caller's statement independent of the implementation. A change
/// of signature or proof assumptions must still invalidate the old review.
fn check(req: &Request, root: &Path) -> Result<(u8, Output), String> {
    let unit = &req.units[0];
    let claim = &req.claims[0];
    let prefix = unit.source.strip_suffix("src/lib.rs").ok_or("Expected src/lib.rs.")?;
    let manifest = format!("{prefix}Cargo.toml");
    let build = format!("{prefix}build.rs");
    let cargo = read(root, &manifest)?;
    let bytes = read(root, &unit.source)?;
    let code = source::text(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?);
    let table: toml::Table = toml::from_str(std::str::from_utf8(&cargo).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut inputs = vec![json!({"path":manifest,"sha256":sha256(&cargo)}), json!({"path":unit.source,"sha256":sha256(&bytes)})];
    let script = match root.join(&build).symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            inputs.push(json!({"path":build,"absent":true}));
            false
        }
        Ok(_) => {
            inputs.push(json!({"path":build,"sha256":sha256(&read(root,&build)?)}));
            true
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut output = Output::new();
    let functions = source::functions(&code);
    let mut matches = functions.iter().filter(|f| f.name == unit.symbol);
    let function = matches.next();
    let line = function.map(|f| 1 + code[..f.name_at].iter().filter(|c| **c == '\n').count());
    let mut row = json!({
        "name":claim.name,"kind":claim.kind,"units":claim.units,
        "statement":format!("{} must be safe and never panic",unit.symbol),
        "given":[],"source":{"file":unit.source,"line":line},"verdict":"unknown",
        "inputs":[manifest,unit.source,build],"checkers":[],"artifacts":[],"tools":[],
        "why":[{"message":"Rox needs one ordinary function in a single-file library without dependencies or a build script."}]
    });
    let mut tools = vec![];
    let mut exit = 2;
    let supported = !script
        && table.keys().all(|k| matches!(k.as_str(), "package" | "workspace" | "profile" | "features"))
        && table.get("package").and_then(|p| p.get("build")).is_none_or(|v| v.as_bool() == Some(false))
        && !source::tokens(&code).iter().any(|t| t.is_in(&["mod", "include", "include_str", "include_bytes", "env", "option_env"]));
    if supported
        && let Some(fun) = function
        && matches.next().is_none()
        && !fun.generic
        && fun.owner.is_empty()
    {
        let signature = source::string(&code[fun.start..fun.body]).trim().to_string();
        row["statement"] = json!(format!("{signature} is safe and never panics"));
        let of = Arc::new(krate::find(&root.join(&manifest), &krate::Visible::new()).map_err(|e| e.0)?);
        if !of.uses.is_empty() || of.script || !of.unread.is_empty() || of.files.len() != 1 {
            return Err("Rox could not isolate this Rust library.".into());
        }
        let mut report = cli::fresh_for_claims(&of).map_err(|e| e.0)?;
        if report.sources.len() != 2
            || report.sources.get("lib.rs") != Some(&inputs[1]["sha256"])
            || report.sources.get("../Cargo.toml") != Some(&inputs[0]["sha256"])
        {
            return Err("The Rust source or manifest changed during verification.".into());
        }
        let native = report.verification.as_ref().ok_or("Missing Rattle run.")?;
        if !native.fresh || native.cache_hits != 0 || native.build_scripts || native.examples || report.target != conditions::TARGET {
            return Err("The Rattle run disagrees with the engine request.".into());
        }
        tools.push(json!({"name":"rattle","version":native.rattle,"sha256":native.prover_sha256,"measured_by":"rox"}));
        row["tools"] = json!(["rattle"]);
        row["artifacts"] = json!(["report.json"]);
        let rows = report.functions.iter().filter(|r| r.id == unit.symbol && r.file == "lib.rs").collect::<Vec<_>>();
        if let [rust] = rows.as_slice()
            && report.refused.is_empty()
            && report.aside.is_empty()
            && rust.rules.is_empty()
        {
            let list = verdicts::listed(&of.unit, "src", &rows, &report)?;
            let judged = &list.functions[0];
            let safe = judged.asked.iter().find(|q| q.text == "safe");
            let panics = judged.asked.iter().find(|q| q.text == "never panics");
            if let (Some(safe), Some(panics)) = (safe, panics) {
                let status = if [safe.verdict, panics.verdict].contains(&Verdict::Unknown) {
                    Verdict::Unknown
                } else if safe.verdict == Verdict::Proved && panics.verdict == Verdict::Proved && native.prover_batches > 0 {
                    Verdict::Proved
                } else {
                    Verdict::Open
                };
                exit = match status {
                    Verdict::Proved => 0,
                    Verdict::Unknown => 2,
                    _ => 1,
                };
                let mut given = judged.given.clone();
                given.push(format!("Rattle {} for {}, overflow checks and debug assertions enabled, panic aborts", native.rattle, report.target));
                row["given"] = json!(given);
                row["verdict"] = json!(status.word());
                row["asked"] = json!(judged.asked);
                row["why"] = json!(judged.why);
                if status == Verdict::Proved {
                    row["checkers"] = json!(["rattle"]);
                }
            }
        } else {
            row["why"] = json!([{"message":"Rox could not isolate an unconditional safety and panic claim. Inspect the Rust report."}]);
        }
        report.folder = "src".into();
        let bytes = serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?;
        if String::from_utf8_lossy(&bytes).contains(root.to_string_lossy().as_ref()) {
            return Err("The native report contains a snapshot path.".into());
        }
        output.insert("report.json".into(), bytes);
    }
    let result = json!({"format":"engine-claims-1","engine":"rox","version":env!("CARGO_PKG_VERSION"),
        "inputs":inputs,"tools":tools,"claims":[row]});
    output.insert("result.json".into(), serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?);
    Ok((exit, output))
}

fn differences(saved: &Path, files: &Output) -> Result<Vec<String>, String> {
    let mut names = files.keys().cloned().collect::<BTreeSet<_>>();
    for entry in fs::read_dir(saved).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        names.insert(entry.file_name().into_string().map_err(|_| "Expected a UTF-8 artifact name.")?);
    }
    Ok(names.into_iter().filter(|name| files.get(name).is_none_or(|bytes| read(saved, name).as_ref() != Ok(bytes))).collect())
}

pub(crate) fn run(args: &[String]) -> Result<(u8, Value), String> {
    let [file, flag, dest] = args else { return Err("Use rox claims REQUEST.json --out NEW-DIR.".into()) };
    if flag != "--out" || dest.is_empty() {
        return Err("Expected --out NEW-DIR.".into());
    }
    let request = Request::parse(&fs::read(file).map_err(|e| format!("{file}: {e}"))?)?;
    let root = directory(&request.root)?;
    let saved = request.saved.as_deref().map(directory).transpose()?;
    let out = krate::resolve(Path::new(dest));
    if out.starts_with(&root) || out.symlink_metadata().is_ok() || saved.as_ref().is_some_and(|s| out.starts_with(s) || s.starts_with(&root)) {
        return Err("Choose a new output folder outside the snapshot and saved evidence.".into());
    }
    let (exit, files) = check(&request, &root)?;
    let changed = saved.map(|dir| differences(&dir, &files)).transpose()?.unwrap_or_default();
    let exit = if changed.is_empty() { exit } else { 2 };
    fs::create_dir(&out).map_err(|e| e.to_string())?;
    for (name, bytes) in files {
        fs::write(out.join(name), bytes).map_err(|e| e.to_string())?;
    }
    Ok((exit, json!({"format":"engine-run-1","exit":exit,"roots":{},"changed":changed})))
}
