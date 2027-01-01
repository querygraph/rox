//! Optional records for comparing two checks. No clock or host data enters
//! the evidence directory. Only this invocation can supply a kernel result.
use crate::{
    package::Package,
    report::{self, Report},
    tools,
};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Recorder {
    destination: PathBuf,
    staged: tempfile::TempDir,
    callers: BTreeMap<String, String>,
    requests: BTreeMap<String, Value>,
    executable: String,
    start: Instant,
    utc: Duration,
    last: Duration,
    spans: Vec<Value>,
}

fn digest(value: &Value) -> Result<String> {
    Ok(tools::sha(serde_json::to_vec(value)?))
}

fn parent(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn planned(path: &Path) -> Result<PathBuf> {
    let mut head = path;
    let mut tail = vec![];
    while !head.try_exists()? {
        tail.push(head.file_name().context("expected a directory name")?);
        head = parent(head);
    }
    let mut full = head.canonicalize()?;
    full.extend(tail.into_iter().rev());
    Ok(full)
}

fn executable() -> Result<String> {
    Ok(tools::sha(fs::read(std::env::current_exe()?)?))
}

fn require_absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => anyhow::bail!("--record requires a new directory"),
    }
}

impl Recorder {
    pub fn start(destination: &Path, evidence: &Path) -> Result<Self> {
        require_absent(destination)?;
        // Canonicalize existing parents, including aliases through symlinks.
        // A verify may never create anything inside the evidence it compares.
        let destination = planned(destination)?;
        let evidence = planned(evidence)?;
        ensure!(!destination.starts_with(&evidence) && !evidence.starts_with(&destination), "record and evidence directories must be separate");
        fs::create_dir_all(parent(&destination))?;
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        Ok(Self {
            staged: builder.tempdir_in(parent(&destination))?,
            callers: BTreeMap::new(),
            requests: BTreeMap::new(),
            destination,
            executable: executable()?,
            utc: SystemTime::now().duration_since(UNIX_EPOCH)?,
            start: Instant::now(),
            last: Duration::ZERO,
            spans: vec![],
        })
    }

    /// Keep the exact compiler response. Blood reports the line of a caller's
    /// declaration, which cannot identify or discharge an individual call site.
    pub fn callers(&mut self, target: &str, cmd: &std::process::Command, raw: &str) -> Result<()> {
        let sha = tools::sha(raw);
        tools::write(self.staged.path(), &format!("callers/{sha}.json"), raw)?;
        let argv = std::iter::once(cmd.get_program()).chain(cmd.get_args()).map(|s| s.to_str()).collect::<Vec<_>>();
        let environment = cmd.get_envs().map(|(key, value)| (key.to_str().unwrap_or_default(), value.and_then(|s| s.to_str()))).collect::<BTreeMap<_, _>>();
        let request = json!({"argv":argv,"cwd":cmd.get_current_dir().and_then(Path::to_str),
            "environment_overrides":environment,"stdout_sha256":sha,"exit":0});
        self.requests.insert(target.to_owned(), request);
        self.callers.insert(target.to_owned(), sha);
        Ok(())
    }

    /// Non-overlapping intervals on one process clock. Checking a definition
    /// can replay a group of goals. It supplies no separate per-goal times.
    pub fn mark(&mut self, phase: &str, function: Option<&str>) {
        let end = self.start.elapsed();
        self.spans.push(json!({"phase":phase,"function":function,"start_offset_ns":self.last.as_nanos(),"wall_ns":(end-self.last).as_nanos()}));
        self.last = end;
    }

    pub fn save(mut self, package: &Package, evidence: &Path, report: &Report, verify: bool, timeout: u64) -> Result<()> {
        self.mark(if verify { "compare" } else { "save" }, None);
        ensure!(self.executable == executable()?, "Box executable changed during checking");
        let expected: BTreeMap<_, _> = self.callers.values().map(|sha| (format!("callers/{sha}.json"), sha.clone())).collect();
        ensure!(report::inventory(self.staged.path())? == expected, "caller responses changed during checking");
        let lineage = lineage(package, evidence, report, &self.executable, &self.callers)?;
        let bytes = report::pretty(&lineage)?;
        let invocation = report::pretty(&json!({
            "argv":std::env::args_os().map(|s| s.into_string().ok()).collect::<Vec<_>>(),
            "cwd":std::env::current_dir()?.to_str(),
            "compiler_program":package.compiler.to_str(), "package_root":package.root.to_str(),
            "caller_requests":self.requests
        }))?;
        let timing = json!({
            "format":"box-observation-1", "lineage_sha256":tools::sha(&bytes),
            "command":if verify { "verify" } else { "build" },
            "invocation_sha256":tools::sha(&invocation),
            "status":if verify { "replayed" } else { "fresh" }, "exit":report.status,
            "started_unix_seconds":self.utc.as_secs(), "started_subsec_ns":self.utc.subsec_nanos(),
            "clock":"monotonic", "wall_ns":self.last.as_nanos(), "spans":self.spans,
            "boundary":"in process from setup through evidence save or comparison, before writing this record",
            "host":{"os":std::env::consts::OS,"arch":std::env::consts::ARCH},
            "limits":{"timeout_seconds_per_invocation":timeout,"kernel_jobs":1,"blood_jobs":1,"blood_threads":1},
            "kernel_cache":"fresh per replay", "blood_cache":"new store, BLOOD_NO_VERDICT_CACHE=1"
        });
        tools::write(self.staged.path(), "lineage.json", bytes)?;
        tools::write(self.staged.path(), "invocation.json", invocation)?;
        tools::write(self.staged.path(), "timing.json", report::pretty(&timing)?)?;
        require_absent(&self.destination)?;
        fs::rename(self.staged.path(), self.destination).context("saving Box record")
    }
}

/// Identify a role by the goal that Box generated, never by display text.
/// A refutation checks a counterexample to the same question.
fn role(claim: &Value, loops: bool) -> Result<&'static str> {
    let goal = claim["goal"].as_str().or_else(|| claim["theorem"].as_str()?.strip_prefix("boxproof.checked_")).context("missing claim identity")?;
    let goal = goal.strip_prefix("counter_").unwrap_or(goal);
    match goal.split_once('_').map(|(kind, _)| kind) {
        Some("safe") => Ok("safety"),
        Some("post") if loops => Ok("postcondition_if_returned"),
        Some("post") => Ok("postcondition"),
        Some("returned") => Ok("postcondition_if_returned"),
        Some("exact") => Ok("companion_equality"),
        _ => anyhow::bail!("unrecognized proof goal {goal}"),
    }
}

fn lineage(package: &Package, evidence: &Path, report: &Report, executable: &str, callers: &BTreeMap<String, String>) -> Result<Value> {
    let inventory = fs::read(evidence.join("files.json"))?;
    let files: BTreeMap<String, String> = serde_json::from_slice(&inventory)?;
    let mut seen = report::inventory(evidence)?;
    let inventory_sha = tools::sha(&inventory);
    ensure!(seen.remove("files.json").as_ref() == Some(&inventory_sha), "missing or changed file inventory");
    ensure!(files == seen, "evidence changed before recording");
    let report_sha = tools::sha(report::pretty(&report.full)?);
    let verdicts_sha = tools::sha(report::pretty(&report.verdicts)?);
    ensure!(files.get("report.json") == Some(&report_sha) && files.get("verdicts.json") == Some(&verdicts_sha), "reports changed before recording");
    let selected = package.definitions.iter().map(|d| &d.name).collect::<Vec<_>>();
    let basis = json!({
        "unit":package.unit,"selected":selected,"visible_blood_sources":package.files,
        "blood":package.input,"checker":report.full["checker"],
        "compiler_sha256_scope":"invoked program, possibly a launcher",
        "box_executable_sha256":executable,
        "direct_callers_sha256":callers,
        "callers_query":["--db","<fresh store>","--json","show","--callers","--kind=all","<binding>"],
        "caller_locations":"declarations only", "call_site_discharge":"unresolved",
        "files_sha256":inventory_sha,"report_sha256":report_sha,"verdicts_sha256":verdicts_sha
    });
    let binding = digest(&basis)?;
    let mut functions = vec![];
    ensure!(package.definitions.len() == report.verdicts.functions.len(), "incomplete record");
    for (d, row) in package.definitions.iter().zip(&report.verdicts.functions) {
        ensure!(d.name == row.function, "wrong definition for record");
        let prefix = format!("{}/", d.name);
        let artifacts = files.iter().filter_map(|(path, sha)| path.strip_prefix(&prefix).map(|p| (p, sha))).collect::<BTreeMap<_, _>>();
        let model = d.model().ok();
        let facts = model.map(|f| {
            json!({
                "signature":f.signature,"requires":f.requires,"ensures":f.ensures,
                "service_requirements":f.services,"independent_service_replies":f.replies,
                "export":f.exported,"checks_callee_contracts_in_safety":f.obliged,
                "references":f.edges,"rules":f.loops,"contract_dependencies":f.meaning
            })
        });
        let raw = &report.full["definitions"][&d.name]["claims"];
        let embedded = raw["embedded"].as_array();
        let checked = embedded.or_else(|| raw.as_array()).context("missing model claims")?;
        ensure!(row.asked.len() == checked.len() + usize::from(embedded.is_some()), "wrong number of claims");
        let mut claims = vec![];
        for (i, asked) in row.asked.iter().enumerate() {
            let detail = checked.get(i);
            let kind = match detail {
                Some(c) => role(c, model.is_some_and(|f| !f.loops.is_empty()))?,
                None if embedded.is_some() && i == checked.len() => "companion_equality",
                None => anyhow::bail!("missing record for claim"),
            };
            let proof = detail.and_then(|x| x["theorem"].as_str());
            if let Some(c) = detail.filter(|_| proof.is_some()) {
                ensure!(c["verdict"] == json!(asked.verdict), "claim and verdict disagree");
            }
            let log = if embedded.is_some() { "embedded/kernels.log" } else { "kernels.log" };
            ensure!(proof.is_none() || artifacts.contains_key(log), "missing kernel evidence");
            let result = if proof.is_some() {
                "accepted"
            } else if detail.is_some() {
                "not_run"
            } else {
                "unknown"
            };
            let statement = json!({"function":d.name,"role":kind,"asked":asked.text,"given":row.given});
            let identity = json!({"binding_sha256":binding,"statement_sha256":digest(&statement)?,"record":detail,"verdict":asked.verdict});
            claims.push(json!({
                "role":kind,"asked":asked.text,"verdict":asked.verdict,"statement_sha256":identity["statement_sha256"],
                "evidence_sha256":digest(&identity)?,"record":detail,
                "kernels":{"new":result,"proved":result},
                "kernel_log":proof.map(|_|log)
            }));
        }
        let unasked = if row.asked.is_empty() {
            let status = if row.why.iter().any(|w| w.cause == "unsupported Blood definition") { "not_run" } else { "unknown" };
            Some(json!({"new":status,"proved":status}))
        } else {
            None
        };
        functions.push(json!({
            "function":d.name,"file":d.file,"line":d.line,"definition":d.hash,"model":facts,
            "kernels_if_no_claims":unasked,
            "given":row.given,"claims":claims,"verdict":row.verdict,"why":row.why,"artifacts":artifacts
        }));
    }
    Ok(json!({"format":"box-lineage-1","basis":basis,"binding_sha256":binding,"functions":functions}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_follow_generated_goals_even_without_proofs() {
        for (goal, loops, expected) in [
            ("safe_a_b", true, "safety"),
            ("counter_post_x", false, "postcondition"),
            ("post_x", true, "postcondition_if_returned"),
            ("returned_x", false, "postcondition_if_returned"),
            ("counter_exact_x", false, "companion_equality"),
        ] {
            assert_eq!(role(&json!({"goal":goal,"error":"open"}), loops).unwrap(), expected);
            assert_eq!(role(&json!({"theorem":format!("boxproof.checked_{goal}")}), loops).unwrap(), expected);
        }
        assert!(role(&json!({"asked":"post_x"}), false).is_err());
        assert!(role(&json!({"goal":"unknown_x"}), false).is_err());
    }

    #[test]
    fn directories_must_be_new_and_separate() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let evidence = root.join("evidence");
        let nested = evidence.join("nested/record");
        assert!(Recorder::start(&nested, &evidence).is_err());
        assert!(Recorder::start(&evidence, &nested).is_err());
        assert!(Recorder::start(&evidence, &evidence).is_err());
        assert!(!evidence.exists());
        fs::create_dir(&evidence)?;
        assert!(Recorder::start(&evidence, &root.join("other")).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            let alias = root.join("alias");
            symlink(&evidence, &alias)?;
            assert!(Recorder::start(&alias.join("new"), &evidence).is_err());
            symlink(root.join("missing"), root.join("dangling"))?;
            assert!(Recorder::start(&root.join("dangling"), &evidence).is_err());
            let record = Recorder::start(&root.join("private"), &evidence)?;
            assert_eq!(record.staged.path().metadata()?.permissions().mode() & 0o077, 0);
        }
        Ok(())
    }
}
