//! Read the native reports from Lox and both Box commands for review.
//! Require the same answers in the portable projection. None of these
//! checks substitutes for rerunning the compiler and checking the proof.
use grotto_verdicts::{Function, Verdict, Verdicts};
use serde_json::{Value, json};

const LAYER: &str = "sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f";
const SAFETY: &str = "entry is defined and admitted inputs cause no arithmetic or shift trap, including in the exit predicate";
const LOOP_SAFETY: &str =
    "entry is defined and admitted inputs cause no arithmetic or shift trap at any turn of a loop or depth of a call, including in the exit predicate";
/// The same question about code that calls a function with a contract.
const OBLIGED: &str = ", and meet the contract of each called function";
const ADMISSION: &str = "unknown whether an input is admitted";
pub(crate) const SITES: &str = "the checks that Blood lists in it can't fail";
const KERNELS: [&str; 2] =
    ["61008ed2c260628a2a73fdce1643d9cdcaeb02d94f9e0acd66c128da80c577f8", "388fc89b22a125f72d275cb5bb737d1a2d8ff206ea02c2fe69ac8119aa8a3be7"];

fn hash(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn sites(detail: &Value, f: &Function) -> bool {
    use Verdict::*;
    if detail["file"] != f.file || detail["function"] != f.function || detail.get("checks").is_none() {
        return false;
    }
    let counts = &detail["checks"];
    let (whole, claim) = match (counts["proved"].as_u64(), counts["remaining"].as_u64()) {
        (None, None) if counts.is_null() => (Unknown, Some(Unknown)),
        (Some(0), Some(0)) => (Partial, None),
        (Some(_), Some(0)) => (Partial, Some(Proved)),
        (Some(0), Some(_)) => (Open, Some(Open)),
        (Some(_), Some(_)) => (Partial, Some(Open)),
        _ => return false,
    };
    // The counts are about these sites. They answer no other question.
    f.asked.iter().all(|q| q.text == SITES) && f.verdict == whole && f.asked.iter().map(|q| q.verdict).eq(claim)
}

/// The kernels can check a conditional theorem even if Box cannot find
/// an admitted input. The reason applies to every positive answer for
/// this function, including in a standalone export without proof terms.
pub(crate) fn check_admission(report: Verdicts) -> Result<Verdicts, String> {
    if report.tool != "box-antt" {
        return Ok(report);
    }
    for f in &report.functions {
        for why in f.why.iter().filter(|why| why.cause == ADMISSION) {
            if why.file != f.file || why.line != f.line || why.message.trim().is_empty() || f.asked.iter().any(|q| q.verdict == Verdict::Proved) {
                return Err(format!("Inconsistent Box report for {}. Check whether the precondition admits an input.", f.function));
            }
        }
    }
    Ok(report)
}

fn antt(detail: &Value, f: &Function) -> bool {
    use Verdict::*;
    if detail["project"] != f.function || !hash(&detail["binding"]) {
        return false;
    }
    let claims = &detail["claims"];
    let answers = f.asked.iter().map(|q| q.verdict).collect::<Vec<_>>();
    let safety = f.asked.first().map(|q| q.text.strip_suffix(OBLIGED).unwrap_or(&q.text));
    if safety.is_some() && (f.given.is_empty() || !matches!(safety, Some(SAFETY | LOOP_SAFETY))) {
        return false;
    }
    // Other unknowns (e.g. an embedded Spec) have no such term.
    let admission = f.why.iter().any(|why| why.cause == ADMISSION);
    let combined = if answers.contains(&Refuted) {
        Refuted
    } else if answers.iter().all(|a| *a == Unknown) {
        Unknown
    } else if answers.iter().all(|a| *a == Proved) {
        Proved
    } else if answers.contains(&Proved) {
        Partial
    } else {
        Open
    };
    let embedded = claims["path"] == "embedded";
    let Some(rows) = (if embedded { &claims["embedded"] } else { claims }).as_array() else { return false };
    if combined != f.verdict || rows.len() + usize::from(embedded) != answers.len() {
        return false;
    }
    if embedded && !answers.last().is_some_and(|v| matches!(v, Open | Unknown) && claims["specification"] == v.word()) {
        return false;
    }
    let name = f.function.rsplit('.').next().unwrap_or_default();
    let exact = format!("result agrees with Spec.{name} (AnTT SHA-256 ");
    if embedded && !f.asked.last().is_some_and(|q| q.text.starts_with(&exact)) {
        return false;
    }
    // A loop postcondition promises a property only when the call returns.
    let post = |text: &str| match safety {
        Some(LOOP_SAFETY) => text.starts_with("satisfies ensures ") && text.ends_with(" whenever it returns"),
        _ => text.starts_with("returns and satisfies ensures "),
    };
    let mut seen = std::collections::BTreeSet::new();
    rows.iter().zip(&f.asked).enumerate().all(|(index, (row, q))| {
        let kind = if index == 0 {
            "safe"
        } else if index == 1 && post(&q.text) {
            "post"
        } else if !embedded && index + 1 == answers.len() && q.text.starts_with(&exact) {
            "exact"
        } else {
            return false;
        };
        if !seen.insert(kind) {
            return false;
        }
        if q.verdict == Open {
            return row["goal"] == format!("{kind}_{name}") && row["error"].is_string() && row.get("theorem").is_none();
        }
        let prefix = if q.verdict == Refuted { "counter_" } else { "" };
        let goal = format!("{prefix}{kind}_{name}");
        let uncertain = q.verdict == Unknown && admission && row["counterexample"].as_object().is_some_and(|w| w.is_empty());
        (matches!(q.verdict, Proved | Refuted) || uncertain)
            && row["verdict"] == q.verdict.word()
            && row["theorem"] == format!("boxproof.checked_{goal}")
            && row["type"] == format!("boxproof.Goals.Goal_{goal}")
    })
}

fn lox(detail: &Value, f: &Function) -> bool {
    let Some(questions) = detail["asked"].as_array() else { return false };
    if detail["id"] != f.function
        || detail["line"] != f.line
        || detail["verdict"] != f.verdict.word()
        || detail["given"] != json!(f.given)
        || questions.len() != f.asked.len()
        || !questions.iter().zip(&f.asked).all(|(text, q)| *text == q.text && q.verdict == f.verdict)
    {
        return false;
    }
    // Lox lists explicit preconditions first, followed by the conditions
    // imposed by the C++ types. Don't lose a condition from both views.
    let contract = &detail["rule"]["contract"];
    if let Some(domain) = contract.get("domain") {
        let (Some(domain), Some(rules)) = (domain.as_array(), contract["rules"].as_array()) else { return false };
        if !rules.iter().all(Value::is_string) || !domain.iter().all(|s| s.as_str().is_some_and(|s| !s.trim().is_empty())) {
            return false;
        }
        let requires = rules.iter().filter_map(Value::as_str).filter(|r| r.starts_with("requires "));
        if !requires.chain(domain.iter().filter_map(Value::as_str)).eq(f.given.iter().map(String::as_str)) {
            return false;
        }
    }
    if f.verdict != Verdict::Proved {
        return f.why.len() == 1 && detail["message"] == f.why[0].message && f.why[0].file == f.file && f.why[0].line == f.line;
    }
    let proof = &detail["evidence"];
    !questions.is_empty()
        && detail.get("approval").is_none_or(|approved| approved == "approved")
        && hash(&detail["rule"]["digest"])
        && detail["export"].as_str().is_some_and(|name| !name.is_empty() && proof["claim"] == format!("lox.checked_{name}"))
        && proof["kernels"] == json!(["new", "proved"])
        && proof["tools"] == json!(KERNELS)
        && ["src/Code.antt", "src/Goals.antt", "src/Lib.antt", "src/Spec.antt", "src/Word.antt", "kernels.log"].iter().all(|file| hash(&proof["sha256"][file]))
}

// `compiler` is the FTLC executable, not the version of the reader of
// inline C++ contracts. Portable projections do not identify that reader.
fn lox_version(check: Option<&Value>) -> Option<([u64; 3], Option<&str>)> {
    let producer = check?.get("lox")?;
    let version = producer.get("version")?.as_str()?;
    let mut parts = version.split('.');
    let mut number = [0; 3];
    for part in &mut number {
        let word = parts.next()?;
        if word.len() > 1 && word.starts_with('0') || !word.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *part = word.parse().ok()?;
    }
    if parts.next().is_some() {
        return None;
    }
    let commit = match producer.get("commit")? {
        Value::Null => None,
        Value::String(id) if id.len() == 40 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) => Some(id.as_str()),
        _ => return None,
    };
    Some((number, commit))
}

pub(crate) fn lox_label(check: Option<&Value>) -> String {
    match lox_version(check) {
        Some(([a, b, c], Some(commit))) => format!("Lox {a}.{b}.{c} ({commit})"),
        Some(([a, b, c], None)) => format!("Lox {a}.{b}.{c} (commit unknown)"),
        None => "Lox version unknown".into(),
    }
}

// Lox generates this single question for a separately authored Spec.
// Inline rules, including a safety-only rule, use its C++ contract reader.
fn companion_spec(f: &Function, detail: Option<&Value>) -> bool {
    let [question] = f.asked.as_slice() else { return false };
    let Some(name) = question.text.strip_prefix("equals Spec.").and_then(|s| s.strip_suffix(" on every input")) else { return false };
    !name.is_empty() && detail.is_none_or(|d| d["export"] == name && d["rule"]["contract"]["rules"] == json!([question.text]))
}

/// Apply only after validating the original evidence. Keep the original
/// report intact so the reason for withholding an answer can be reviewed.
pub(crate) fn to_repeat(report: &Verdicts, check: Option<&Value>) -> Vec<(usize, String)> {
    // Before Box be8c181 this warning appeared in given while the
    // corresponding checked terms could still say proved.
    const WARNING: &str = "a clause about every element: Box found no input that meets it, and no proof that there is none.";
    // This sentence occurs in both versions of Box's rule, also on
    // callers. The Blood version identifies the compiler, not Box.
    // No accepted standalone format identifies a corrected producer yet.
    const EVERY: &str = ": Box assumes the clause about every element for those that the code reads.";
    let lox = match report.tool.as_str() {
        "box-antt" => None,
        "lox" if lox_version(check).is_none_or(|(version, _)| version < [0, 1, 1]) => Some(lox_label(check)),
        _ => return vec![],
    };
    let mut repeat = vec![];
    for (i, f) in report.functions.iter().enumerate() {
        if f.verdict != Verdict::Proved && !f.asked.iter().any(|q| q.verdict == Verdict::Proved) {
            continue;
        }
        if let Some(label) = &lox {
            // Older Lox could read a different type in an inline rule
            // than the program declared.
            if !companion_spec(f, check.map(|c| &c["functions"][i])) {
                repeat.push((i, format!("{label}. Inline contract for {} is to be repeated with Lox 0.1.1 or newer.", f.function)));
            }
        } else if f.given.iter().any(|g| g.starts_with(WARNING)) {
            repeat.push((i, format!("Box could not establish whether any input meets the precondition. The check for {} is to be repeated.", f.function)));
        } else if f.given.iter().any(|g| g.contains(EVERY)) {
            repeat.push((i, format!("Box revision unknown. The proof for {} relies on a condition about every element and is to be repeated.", f.function)));
        }
    }
    repeat
}

pub(crate) fn read(c: &Value) -> Result<Verdicts, String> {
    let report = Verdicts::from_value(&c["verdicts"]).and_then(check_admission)?;
    let count = report.functions.len();
    let length = c["functions"].as_array().map(Vec::len);
    let files = sources(c);
    let agrees = count != 0 && files.as_object().is_some_and(|m| m.values().all(hash)) && report.functions.iter().all(|f| hash(&files[&f.file]));
    let blood = &c["blood"];
    let valid = match c["format"].as_str() {
        Some("box-check-1") if report.tool == "box" => length == Some(count) && report.functions.iter().enumerate().all(|(i, f)| sites(&c["functions"][i], f)),
        Some("box-antt-1") if report.tool == "box-antt" => {
            c["version"] == "0.1.0"
                && c["selection"] == "named Blood definitions"
                && blood["version"].as_str().is_some_and(|v| ["0.0.25", "0.0.26"].iter().any(|known| v.split_ascii_whitespace().take(2).eq(["blood", known])))
                && ["compiler_sha256", "head", "bindings", "roots"].iter().all(|k| hash(&blood[k]))
                && c["checker"] == json!({"kernels":["new","proved"],"image_layer":LAYER,"binaries":KERNELS})
                && c["definitions"].as_object().is_some_and(|m| m.len() == count)
                && report.functions.iter().all(|f| antt(&c["definitions"][&f.function], f))
        }
        Some("lox-assessment-1") if report.tool == "lox" => {
            let status = if report.functions.iter().any(|f| matches!(f.verdict, Verdict::Refuted | Verdict::Open)) {
                "refused"
            } else if report.functions.iter().any(|f| f.verdict != Verdict::Proved) {
                "inconclusive"
            } else {
                "checked"
            };
            length == Some(count)
                && hash(&c["compiler"])
                && c["ftlc"].is_string()
                && c["libclang"].is_string()
                && c["status"] == status
                && report.functions.iter().enumerate().all(|(i, f)| c["file"] == f.file && c["source"] == files[&f.file] && lox(&c["functions"][i], f))
        }
        _ => false,
    };
    if !valid || !agrees {
        return Err("Missing or inconsistent companion report. Keep the complete check and export verdicts from the same run.".into());
    }
    Ok(report)
}

pub(crate) fn sources(c: &Value) -> &Value {
    if c["format"] == "lox-assessment-1" { &c["inputs"] } else { &c["sources"] }
}

pub(crate) fn promise(c: &Value, i: usize) -> &Value {
    if c["format"] == "lox-assessment-1" { &c["functions"][i]["rule"] } else { &c["functions"][i]["promise"] }
}

/// Include tool identities and selection scope, excluding the changing source.
pub(crate) fn identity(c: &Value) -> Value {
    match c["format"].as_str() {
        Some(crate::claims::FORMAT) => json!({"format":c["format"],"selection":c["run"]["selection"],"digest":c["run"]["evidence"]["sha256"],
            "tools":c["evidence"]["tools"],"calls":c["evidence"]["calls"]}),
        Some("lox-assessment-1") => json!({"format":c["format"],"compiler":c["compiler"],"ftlc":c["ftlc"],"libclang":c["libclang"],"file":c["file"]}),
        Some("box-antt-1") => {
            json!({"format":c["format"],"version":c["version"],"blood":c["blood"]["version"],"compiler":c["blood"]["compiler_sha256"],"checker":c["checker"]})
        }
        _ => json!({"format":c["format"],"blood":c["blood"]}),
    }
}
