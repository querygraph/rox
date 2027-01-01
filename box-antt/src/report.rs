//! Portable verdicts are for review. The project, input identities and a
//! repeat of both kernel checks are what the "verify" command uses.
use crate::{
    blood::Function,
    model::{self, Model},
    package::{Definition, Package},
    record::Trace,
    spec::Companion,
    tools, witness,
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

fn decimal(width: u8, value: u64) -> String {
    if width == 1 { (value != 0).to_string() } else { value.to_string() }
}

/// Settle an equality by a checked difference, if a simple input shows one.
/// A refusal here says nothing about the equality, so try its proof next.
fn difference(d: &Definition, f: &Function, c: &Companion, dir: &Path, timeout: u64, trace: &mut Trace) -> Result<Option<(Row, Value)>> {
    let mut m = trace.measure("difference_model", || model::lower(f))?;
    m.foreign = c.foreign.clone();
    let Some(found) = witness::find(f, &m, &c.spec) else { return Ok(None) };
    c.contradict(f, &found, &mut m);
    let trial = tempfile::tempdir()?;
    trace.measure("difference_project", || write_project(trial.path(), &m))?;
    let result = match evidence(d, f, &m, trial.path(), timeout, trace) {
        Ok(result) => result,
        Err(error) if format!("{error:#}").contains("exit status: 3\n") => return Err(error.context("the kernels disagree with AnTT")),
        Err(_) => return Ok(None),
    };
    trace.measure("write_project", || write_project(dir, &m))?;
    tools::write(dir, "kernels.log", fs::read(trial.path().join("kernels.log"))?)?;
    // Keep the authored proof with the evidence, outside the checked project.
    if let Some(proof) = &c.proof {
        tools::write(dir, "unused/Proof.antt", proof)?;
    }
    Ok(Some(result))
}

fn evidence(d: &Definition, f: &Function, m: &Model, dir: &Path, timeout: u64, trace: &mut Trace) -> Result<(Row, Value)> {
    let mut row = empty(d);
    // The typed domain is part of what was assumed. Widening a type
    // while leaving the same postcondition visible must be reviewed.
    row.given.push(f.signature.clone());
    row.given.extend(f.requires.iter().cloned());
    if !f.services.is_empty() {
        row.given.push(format!(
            "needs {{ {} }}: Box checks the caller assuming normal service replies. Provider safety, wiring and termination are outside this claim",
            f.services.iter().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    // Blood's compiler checks a call in Blood against each `requires`, and nothing checks a call from C. So the proof is
    // for a caller that keeps them.
    if let Some(symbol) = &f.exported {
        let conditions = if f.requires.is_empty() { "" } else { " that meet every requires" };
        row.given.push(format!("@export({symbol}): a caller in C, which Blood's compiler can't check, passes values of these types{conditions}"));
    }
    row.given.extend(f.loops.iter().cloned());
    // A constant or function in a clause is part of what the clause says.
    row.given.extend(f.meaning.iter().cloned());
    if f.filled || m.inputs.iter().any(|i| i.length) {
        row.given.push(model::LENGTHS.into());
    }
    if let Some(cpp) = &m.foreign {
        row.given.extend(cpp.domain.iter().cloned());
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
                let mut results_at = None;
                let verdict = match &c.answer {
                    // An empty promise is nothing to rely on, and nobody reads that in a note.
                    Ok(_) if m.unsure.is_some() => Verdict::Unknown,
                    Ok(_) => Verdict::Proved,
                    Err(vs) => {
                        id = format!("counter_{id}");
                        let mut call = vec![];
                        for (name, value) in m.describe(vs, &c.tables) {
                            call.push(format!("{name} = {value}"));
                            witness.insert(name, value);
                        }
                        let call = format!("{}({})", d.name, call.join(", "));
                        let message = match claim.results {
                            None => match &claim.broken {
                                // Blood checks the clauses in their order, and this is where it would stop.
                                Some(clause) => format!("{call} breaks {text} in the Blood model. The clause that is false there is {clause}"),
                                None => format!("{call} breaks {text} in the Blood model"),
                            },
                            Some((blood, other)) => {
                                let (blood, other) = (decimal(f.ret, blood), decimal(f.ret, other));
                                results_at = Some(json!({"blood":blood,"specification":other}));
                                format!("{call} gives {blood} in the Blood model and {other} in Spec.{}", f.name)
                            }
                        };
                        row.why.push(reason(d, "counterexample", message));
                        Verdict::Refuted
                    }
                };
                ids.push(id.clone());
                let mut record = json!({"theorem":format!("boxproof.checked_{id}"),"type":format!("boxproof.Goals.Goal_{id}"),"verdict":verdict,"counterexample":witness,"nodes":c.nodes,"steps":c.steps});
                if let Some(both) = results_at {
                    record["results"] = both;
                }
                if !claim.returned.is_empty() {
                    record["returned"] = json!(claim.returned.iter().cloned().collect::<BTreeMap<_, _>>());
                }
                (verdict, record)
            }
        };
        results.push(record);
        row.asked.push(Asked { text, verdict });
    }
    // Construction of candidate terms is not a positive result. On any
    // failure of either kernel discard the entire candidate row.
    if !ids.is_empty() {
        let replay = trace.replay(dir, &ids, timeout)?;
        if let Some(cpp) = &m.foreign {
            ensure!(replay.contains(&format!("\"boxproof.Cpp.{}\" : ", cpp.name)), "companion did not use the extracted Lox function");
        }
        tools::write(dir, "kernels.log", replay)?;
        trace.first_false = m.first_false;
    }
    if let Some(why) = &m.unsure {
        row.why.push(reason(d, "unknown whether an input is admitted", why.clone()));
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
        let f = d.model()?;
        let mut m = model::lower(f)?;
        if let Some(c) = companion {
            ensure!(f.plain(), "a specification needs a function of single words");
            c.extend(f, &mut m);
        }
        write_project(&out.join(&d.name), &m)?;
        code.push_str(&format!("-- {} (Blood {})\n{}", d.name, d.hash, m.code));
    }
    Ok(code)
}

/// Which functions have a model, and the first thing that stops Box at each of the others. This proves nothing.
pub fn coverage(package: &Package, json: bool) -> Result<String> {
    let mut rows = vec![];
    let mut causes: BTreeMap<String, usize> = BTreeMap::new();
    for d in &package.definitions {
        let model = d.model().and_then(|f| model::lower(f).map(|_| f));
        let why = model.as_ref().err().map(|e| format!("{e:#}"));
        if let Some(why) = &why {
            *causes.entry(why.clone()).or_default() += 1;
        }
        let contract = model.is_ok_and(|f| f.post.is_some());
        rows.push(json!({"function":d.name,"file":d.file,"line":d.line,"model":why.is_none(),"contract":contract,"why":why}));
    }
    let read = rows.iter().filter(|r| r["model"] == true).count();
    if json {
        return pretty(&json!({"format":"box-coverage-1","unit":package.unit,"functions":rows.len(),"models":read,"rows":rows}));
    }
    let mut text = format!("{}: Box can read {read} of {} functions. Nothing was proved here.\n", package.unit, rows.len());
    let mut causes = causes.into_iter().collect::<Vec<_>>();
    causes.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    for (why, count) in causes {
        text.push_str(&format!("{count:6}  {why}\n"));
    }
    Ok(text)
}

pub struct Report {
    pub verdicts: Verdicts,
    pub full: Value,
    pub status: i32,
}

pub fn check(
    package: &Package,
    out: &Path,
    timeout: u64,
    companion: Option<&Companion>,
    returning: bool,
    mut record: Option<&mut crate::record::Recorder>,
) -> Result<Report> {
    let mut rows = vec![];
    let mut details = BTreeMap::new();
    let mut status = 0;
    for d in &package.definitions {
        let dir = out.join(&d.name);
        tools::write(&dir, "definition.json", pretty(d)?)?;
        let mut trace = Trace::new(record.as_deref());
        let prepared = trace.measure("lower_model", || {
            let f = d.model()?;
            ensure!(companion.is_none() || f.plain(), "a specification needs a function of single words");
            model::lower_with(f, returning).map(|m| (f, m))
        });
        let result = match prepared {
            Ok((f, mut m)) => {
                let refuted = companion.map(|c| difference(d, f, c, &dir, timeout, &mut trace)).transpose()?.flatten();
                if let Some(c) = companion {
                    c.extend(f, &mut m);
                }
                if refuted.is_none() {
                    trace.measure("write_project", || write_project(&dir, &m))?;
                }
                let mut checked = refuted.map_or_else(|| evidence(d, f, &m, &dir, timeout, &mut trace), Ok);
                // An unfinished companion needn't hide proofs already made for
                // the embedded clauses. Recreate those in a separate clean project.
                if let (Err(error), Some(c)) = (&checked, companion) {
                    let diagnostic = format!("{error:#}");
                    let standalone = dir.join("embedded");
                    let base = trace.measure("embedded_model", || model::lower(f))?;
                    trace.measure("embedded_project", || write_project(&standalone, &base))?;
                    if let Ok((mut row, mut results)) = evidence(d, f, &base, &standalone, timeout, &mut trace) {
                        let verdict = if diagnostic.contains("exit status: 1\n") { Verdict::Open } else { Verdict::Unknown };
                        row.asked.push(Asked { text: c.question(f), verdict });
                        row.why.push(reason(d, "unproved specification", diagnostic));
                        row.verdict = combine(&row);
                        results = json!({"embedded":results,"path":"embedded","specification":verdict});
                        checked = Ok((row, results));
                    }
                }
                checked.map_err(|e| (if e.is::<crate::tools::Late>() { "the time for a check ran out" } else { "AnTT unavailable or refused a proof" }, e))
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
        if let Some(record) = &mut record {
            record.checked(&d.name, trace);
        }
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
