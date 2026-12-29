//! Mixed projects use a single Rat request, whether started in VS Code or a terminal.
mod comparison;
pub(crate) mod engine;
mod evidence;
pub(crate) use comparison::compare;
mod project;
mod review;
mod verdicts;

use crate::rules::sha256;
use evidence::{Evidence, Run};
use project::Project;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const FORMAT: &str = "rox-claims-1";
const RAT_SETUP: &str =
    "Choose a Rat with `claims` using ROX_RAT in the terminal or rox.ratExecutable in VS Code. You can still inspect the manifest with `rox list-claims`.";

#[derive(Default)]
pub(crate) struct Options {
    pub names: Vec<String>,
    pub file: Option<String>,
    pub overlay: Option<PathBuf>,
    pub out: Option<PathBuf>,
}

impl Options {
    pub fn given(&self) -> bool {
        self.out.is_some() || self.overlay.is_some() || self.file.is_some() || !self.names.is_empty()
    }
}

fn directory(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize().ok().filter(|p| p.is_dir()).ok_or_else(|| format!("Expected a project or overlay directory at {}.", path.display()))
}

fn present(manifest: &str, run: &Value, record: &Value, policy: Option<&review::Policy>) -> Result<Value, String> {
    let project = Project::read(manifest)?;
    let info: Run = serde_json::from_value(run.clone()).map_err(|e| format!("Rat run: {e}"))?;
    let selected = project.select(&info.selection)?;
    info.validate(&info.operation, &selected, info.exit)?;
    let evidence: Evidence = serde_json::from_value(record.clone()).map_err(|e| format!("Rat evidence: {e}"))?;
    evidence.validate(&project, &info, &selected, manifest)?;
    let (verdicts, exit, mut coverage) = verdicts::project(&project, &evidence)?;
    coverage["units"] = project.unit_coverage(&selected);
    if exit != info.exit {
        return Err("Rat's exit status disagrees with the selected verdicts.".into());
    }
    let statements: Vec<_> = selected.iter().enumerate().map(|(i, c)| review::statement(&project, c, &record["claims"][i], record)).collect();
    let mut report = json!({"format":FORMAT,"manifest":manifest,"run":run,"evidence":record,"sources":evidence.sources(),
        "exit":exit,"coverage":coverage,"verdicts":verdicts,"statements":statements});
    if let Some(policy) = policy {
        let (passed, review) = policy.assess(&project, &statements)?;
        report["review"] = review;
        report["exit"] = json!(exit.max(u8::from(!passed)));
    }
    Ok(report)
}

/// Offline inspection rechecks the projection. Only Rat can replay the underlying evidence.
pub(crate) fn saved(check: &Value) -> Result<grotto_verdicts::Verdicts, String> {
    let manifest = check["manifest"].as_str().ok_or("Missing project description.")?;
    let policy = check.get("review").map(|r| serde_json::from_value(r["policy"].clone())).transpose().map_err(|e| format!("Invalid review policy: {e}"))?;
    let mut rebuilt = present(manifest, &check["run"], &check["evidence"], policy.as_ref())?;
    // Earlier rox-claims-1 reports predate the editor's review commands.
    if policy.is_none() && check.get("statements").is_none() {
        rebuilt.as_object_mut().unwrap().remove("statements");
    }
    // Unit counts were added after the first client reports.
    if check["coverage"].get("units").is_none() {
        rebuilt["coverage"].as_object_mut().unwrap().remove("units");
    }
    if check["evidence"].get("example").is_some() || rebuilt != *check {
        return Err("The saved project report disagrees with its evidence.".into());
    }
    grotto_verdicts::Verdicts::from_value(&check["verdicts"])
}

pub(crate) fn run(path: &Path, operation: &str, opts: &Options, approvals: Option<(&Path, bool)>) -> Result<(u8, Value), String> {
    let root = directory(path)?;
    let overlay = opts.overlay.as_deref().map(directory).transpose()?;
    let from = evidence::source(&root, overlay.as_deref(), "rox.toml")?;
    let manifest = String::from_utf8(evidence::read(from, "rox.toml")?).map_err(|e| e.to_string())?;
    let project = Project::read(&manifest)?;
    let selected = match opts.file.as_deref() {
        Some(_) if !opts.names.is_empty() => return Err("Choose either --file or named --claim arguments.".into()),
        Some(file) => project.select_file(file)?,
        None => project.select(&opts.names)?,
    };
    if operation == "list-claims" {
        if opts.out.is_some() {
            return Err("Listing claims does not create evidence. Omit --out.".into());
        }
        return Ok((
            0,
            json!({"format":"rox-claim-list-1","claims":selected,"declared":project.claim.len(),
            "units":project.unit,"unit_coverage":project.unit_coverage(&selected),"manifest_sha256":sha256(manifest.as_bytes())}),
        ));
    }
    let policy = approvals.map(|(file, required)| review::Policy::read(file, &root, required)).transpose()?;
    let out = match &opts.out {
        Some(path) => crate::krate::resolve(path),
        None => {
            let key = serde_json::to_vec(&(&root, selected.iter().map(|c| &c.name).collect::<Vec<_>>())).map_err(|e| e.to_string())?;
            crate::krate::resolve(&crate::rattle::cache().join("claims").join(sha256(&key)))
        }
    };
    if out.starts_with(&root) || root.starts_with(&out) || overlay.as_ref().is_some_and(|o| out.starts_with(o) || o.starts_with(&out)) {
        return Err("Keep --out outside the project and its overlay.".into());
    }
    if opts.out.is_none() && operation != "replay" {
        let base = out.parent().ok_or("Missing claims cache folder.")?;
        std::fs::create_dir_all(base).map_err(|e| format!("{}: {e}", base.display()))?;
    }
    let program = std::env::var_os("ROX_RAT").filter(|v| !v.is_empty()).unwrap_or_else(|| "rat".into());
    let mut command = Command::new(&program);
    command.args(["claims", operation]).arg(&root);
    if !opts.names.is_empty() || opts.file.is_some() {
        for c in &selected {
            command.arg("--claim").arg(&c.name);
        }
    }
    if let Some(dir) = &overlay {
        command.arg("--overlay").arg(dir);
    }
    let output = command.arg("--out").arg(&out).arg("--json").stdin(Stdio::null()).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("Could not find Rat at {program:?}. {RAT_SETUP}")
        } else {
            format!("Could not start {program:?} for rat claims: {e}")
        }
    })?;
    let exit = output.status.code().and_then(|n| u8::try_from(n).ok()).ok_or("Rat was interrupted.")?;
    let run: Value = serde_json::from_slice(&output.stdout).map_err(|e| {
        let detail = String::from_utf8_lossy(&output.stderr);
        // Older Rat versions suggest the unrelated command `clean`.
        if exit == 2 && detail.contains("unrecognized subcommand 'claims'") {
            return format!("Rat at {program:?} has no `claims` command. {RAT_SETUP}");
        }
        format!("Expected rat-claims-1 from {program:?} ({e}). {}", detail.trim())
    })?;
    let info: Run = serde_json::from_value(run.clone()).map_err(|e| format!("Invalid Rat response: {e}"))?;
    info.validate(operation, &selected, exit)?;
    let record = info.load(&out)?;
    let report = present(&manifest, &run, &record, policy.as_ref())?;
    let evidence: Evidence = serde_json::from_value(record).map_err(|e| e.to_string())?;
    evidence.current(&root, overlay.as_deref(), &out)?;
    let status = report["exit"].as_u64().ok_or("Missing project status.")? as u8;
    Ok((status, report))
}

pub(crate) fn describe(report: &Value) -> String {
    let mut lines = vec![];
    if let Some(rows) = report["evidence"]["claims"].as_array() {
        for (index, row) in rows.iter().enumerate() {
            let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            let name = text(&row["name"]);
            let state = text(&report["run"]["claims"][index]["run"]);
            let source = &row["source"];
            let line = source["line"].as_u64().map(|n| format!(":{n}")).unwrap_or_default();
            lines.push(format!(
                "{}  {name}  ({state})  {}{line}  {} {}  {}",
                text(&row["verdict"]),
                text(&source["file"]),
                text(&row["owner"]),
                text(&row["kind"]),
                text(&row["statement"])
            ));
            if let Some(checkers) = row["witness"]["checked_by"].as_array().or_else(|| row["checkers"].as_array()).filter(|v| !v.is_empty()) {
                let label =
                    if row["kind"] == project::IF_RETURNS && row["verdict"] == "refuted" { "Normal return and failed clause checked by" } else { "Checked by" };
                lines.push(format!("  {label} {}", checkers.iter().map(text).collect::<Vec<_>>().join(", ")));
            }
            if let Some(given) = row["given"].as_array().filter(|v| !v.is_empty()) {
                lines.push(format!("  Given {}", given.iter().map(text).collect::<Vec<_>>().join(", ")));
            }
            if let Some(counts) = row["counts"].as_object() {
                lines.push(format!("  Blood checks  {} proved  {} remaining", counts["proved"], counts["remaining"]));
            }
            for answer in row["asked"].as_array().into_iter().flatten() {
                lines.push(format!("  {}  {}", text(&answer["verdict"]), text(&answer["text"])));
            }
        }
    }
    for function in report["verdicts"]["functions"].as_array().into_iter().flatten() {
        for why in function["why"].as_array().into_iter().flatten() {
            lines.push(why["message"].as_str().unwrap_or_default().to_owned());
        }
    }
    let counts = &report["coverage"];
    lines.push(format!("{} of {} requested claims proved ({} declared).", counts["proved"], counts["requested"], counts["declared"]));
    let units = &counts["units"];
    lines.push(format!("Selected claims mention {} of {} units declared in rox.toml.", units["selected"], units["declared"]));
    for unit in units["without_claim"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        lines.push(format!("No declared claim mentions {unit}."));
    }
    if let Some(review) = report.get("review") {
        for row in review["claims"].as_array().into_iter().flatten() {
            lines.push(format!("Review  {}  {}", row["name"].as_str().unwrap_or_default(), row["standing"].as_str().unwrap_or_default()));
        }
        lines.push(format!("{} of {} requested statements approved.", review["approved"], review["requested"]));
    }
    lines.join("\n")
}
