//! Portable verdicts are for review. The project, input identities and a
//! repeat of both kernel checks are what the "verify" command uses.
use crate::{
    blood::{self, Function},
    model::{self, Model},
    package::{Definition, Package},
    spec::Companion,
    tools,
};
use anyhow::{Result, ensure};
use grotto_verdicts::{Asked, Function as Row, Verdict, Verdicts, Why};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

pub fn pretty(value: &impl serde::Serialize) -> Result<String> {
    Ok(format!("{}\n", serde_json::to_string_pretty(value)?))
}

fn reason(d: &Definition, cause: &str, message: String) -> Why {
    Why { cause: cause.into(), message, file: d.file.clone(), line: d.line, waits_for: None }
}

fn empty(d: &Definition) -> Row {
    Row { file: d.file.clone(), function: d.name.clone(), line: d.line, verdict: Verdict::Unknown, given: vec![], asked: vec![], why: vec![] }
}

fn combine(row: &Row) -> Verdict {
    if row.asked.iter().any(|a| a.verdict == Verdict::Refuted) {
        Verdict::Refuted
    } else if row.asked.is_empty() || row.asked.iter().all(|a| a.verdict == Verdict::Unknown) {
        Verdict::Unknown
    } else if row.asked.iter().all(|a| a.verdict == Verdict::Proved) {
        Verdict::Proved
    } else if row.asked.iter().any(|a| a.verdict == Verdict::Proved) {
        Verdict::Partial
    } else {
        Verdict::Open
    }
}

fn evidence(d: &Definition, f: &Function, m: &Model, dir: &Path, timeout: u64) -> Result<(Row, Value)> {
    let mut row = empty(d);
    // The typed domain is part of what was assumed. Widening a type
    // while leaving the same postcondition visible must be reviewed.
    row.given.push(f.signature.clone());
    if !f.requires.is_empty() {
        row.given.push(f.requires.clone());
    }
    let mut results = vec![];
    let mut ids = vec![];
    for claim in &m.claims {
        let mut id = claim.id.clone();
        let text = claim.text.clone();
        let (verdict, record) = match &claim.cert {
            Err(e) => {
                row.why.push(reason(d, "proof limit", e.to_string()));
                (Verdict::Open, json!({"goal":id,"error":e.to_string()}))
            }
            Ok(c) => {
                let mut witness = BTreeMap::new();
                let verdict = match &c.answer {
                    Ok(_) => Verdict::Proved,
                    Err(vs) => {
                        id = format!("counter_{id}");
                        let mut call = vec![];
                        for ((arg, w), value) in f.args.iter().zip(vs) {
                            let literal = if *w == 1 { (*value != 0).to_string() } else { value.to_string() };
                            witness.insert(arg, literal.clone());
                            call.push(format!("{arg} = {literal}"));
                        }
                        row.why.push(reason(d, "counterexample", format!("{}({}) breaks {text} in the Blood model", d.name, call.join(", "))));
                        Verdict::Refuted
                    }
                };
                ids.push(id.clone());
                (
                    verdict,
                    json!({"theorem":format!("boxproof.checked_{id}"),"type":format!("boxproof.Goals.Goal_{id}"),"verdict":verdict,"counterexample":witness,"nodes":c.nodes,"steps":c.steps}),
                )
            }
        };
        results.push(record);
        row.asked.push(Asked { text, verdict });
    }
    // Construction of candidate terms is not a positive result. On any
    // failure of either kernel discard the entire candidate row.
    if !ids.is_empty() {
        let replay = tools::replay(dir, &ids, timeout)?;
        if let Some(cpp) = &m.foreign {
            ensure!(replay.contains(&format!("\"boxproof.Cpp.{}\" : ", cpp.name)), "companion did not use the extracted Lox function");
        }
        tools::write(dir, "kernels.log", replay)?;
    }
    row.verdict = combine(&row);
    Ok((row, json!(results)))
}

pub fn write_project(dir: &Path, m: &Model) -> Result<()> {
    tools::write(dir, "antt-project.json", "{\"name\":\"boxproof\"}\n")?;
    tools::write(dir, "src/Word.antt", &m.library)?;
    tools::write(dir, "src/Code.antt", &m.code)?;
    tools::write(dir, "src/Goals.antt", &m.goals)?;
    tools::write(dir, "src/Lib.antt", m.lib())?;
    if let Some(cpp) = &m.foreign {
        cpp.emit(dir)?;
    }
    if let Some(spec) = &m.spec {
        tools::write(dir, "src/Spec.antt", spec)?;
    }
    if let Some(proof) = &m.proof {
        tools::write(dir, "src/Proof.antt", proof)?;
    }
    Ok(())
}

pub fn models(package: &Package, out: &Path, companion: Option<&Companion>) -> Result<String> {
    let mut code = String::new();
    for d in &package.definitions {
        let f = blood::parse(&d.name, &d.text)?;
        let mut m = model::lower(&f)?;
        if let Some(c) = companion {
            c.extend(&f, &mut m);
        }
        write_project(&out.join(&d.name), &m)?;
        code.push_str(&format!("-- {} (Blood {})\n{}", d.name, d.hash, m.code));
    }
    Ok(code)
}

pub struct Report {
    pub verdicts: Verdicts,
    pub full: Value,
    pub status: i32,
}

pub fn check(package: &Package, out: &Path, timeout: u64, companion: Option<&Companion>) -> Result<Report> {
    let mut rows = vec![];
    let mut details = BTreeMap::new();
    let mut status = 0;
    for d in &package.definitions {
        let dir = out.join(&d.name);
        tools::write(&dir, "definition.json", pretty(d)?)?;
        let prepared = blood::parse(&d.name, &d.text).and_then(|f| model::lower(&f).map(|m| (f, m)));
        let result = match prepared {
            Ok((f, mut m)) => {
                if let Some(c) = companion {
                    c.extend(&f, &mut m);
                }
                write_project(&dir, &m)?;
                let mut checked = evidence(d, &f, &m, &dir, timeout);
                // An unfinished companion needn't hide proofs already made for
                // the embedded clauses. Recreate those in a separate clean project.
                if let (Err(error), Some(c)) = (&checked, companion) {
                    let diagnostic = format!("{error:#}");
                    let standalone = dir.join("embedded");
                    let base = model::lower(&f)?;
                    write_project(&standalone, &base)?;
                    if let Ok((mut row, mut results)) = evidence(d, &f, &base, &standalone, timeout) {
                        let verdict = if diagnostic.contains("exit status: 1") { Verdict::Open } else { Verdict::Unknown };
                        row.asked.push(Asked { text: c.question(&f), verdict });
                        row.why.push(reason(d, "unproved specification", diagnostic));
                        row.verdict = combine(&row);
                        results = json!({"embedded":results,"path":"embedded","specification":verdict});
                        checked = Ok((row, results));
                    }
                }
                checked.map_err(|e| ("AnTT unavailable or refused a proof", e))
            }
            Err(e) => Err(("unsupported Blood definition", e)),
        };
        let (row, claims) = match result {
            Ok(r) => r,
            Err((category, e)) => {
                let mut unknown = empty(d);
                unknown.why.push(reason(d, category, format!("{e:#}")));
                (unknown, json!([]))
            }
        };
        let outcome = if row.asked.iter().any(|q| q.verdict == Verdict::Unknown) {
            2
        } else {
            match row.verdict {
                Verdict::Proved => 0,
                Verdict::Unknown => 2,
                _ => 1,
            }
        };
        status = status.max(outcome);
        details.insert(&d.name, json!({"binding":d.hash,"claims":claims,"project":d.name}));
        rows.push(row);
    }
    let verdicts = Verdicts::new("box-antt", &package.unit, rows).checked().map_err(anyhow::Error::msg)?;
    tools::write(out, "verdicts.json", pretty(&verdicts)?)?;
    let full = json!({"format":"box-antt-1","selection":"named Blood definitions","version":env!("CARGO_PKG_VERSION"),"blood":package.input,
        "sources":package.files,"checker":{"image_layer":tools::LAYER,"binaries":tools::TOOLS,"kernels":["new","proved"]},
        "definitions":details,"verdicts":verdicts});
    tools::write(out, "report.json", pretty(&full)?)?;
    let manifest = inventory(out)?;
    tools::write(out, "files.json", pretty(&manifest)?)?;
    Ok(Report { full, verdicts, status })
}

pub fn inventory(root: &Path) -> Result<BTreeMap<String, String>> {
    fn walk(dir: &Path, root: &Path, m: &mut BTreeMap<String, String>) -> Result<()> {
        for child in fs::read_dir(dir)? {
            let child = child?;
            let path = child.path();
            let ty = child.file_type()?;
            if ty.is_dir() {
                walk(&path, root, m)?;
            } else {
                ensure!(ty.is_file(), "unexpected non-file in evidence");
                let key = path.strip_prefix(root)?.to_str().ok_or_else(|| anyhow::anyhow!("non UTF-8 evidence name"))?.to_owned();
                m.insert(key, tools::sha(fs::read(path)?));
            }
        }
        Ok(())
    }
    ensure!(fs::symlink_metadata(root)?.file_type().is_dir(), "expected an evidence directory");
    let mut m = BTreeMap::new();
    walk(root, root, &mut m)?;
    Ok(m)
}
