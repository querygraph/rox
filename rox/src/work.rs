//! A portable work list. Keep the original evidence for review and comparison.
use crate::rules::sha256;
use grotto_verdicts::{Verdict, Verdicts, Why};
use serde_json::{Value, json};

/// Recompute portable verdicts from the same selected functions before using a combined report.
pub(crate) fn read(text: &str) -> Result<(Verdicts, Option<Value>), String> {
    let mut check: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if check["format"] == crate::claims::FORMAT {
        return Ok((crate::claims::saved(&check)?, Some(check)));
    }
    if matches!(check["format"].as_str(), Some("box-antt-1" | "lox-assessment-1" | "box-check-1")) {
        return Ok((crate::companion::read(&check)?, Some(check)));
    }
    if check["format"] != "rox-check-1" {
        return Ok((Verdicts::read(text).and_then(crate::companion::check_admission)?, None));
    }
    // A refused rule never reached the list of questions. Even a matching
    // reconstruction of that list cannot tell us what is missing.
    let refused = check["refused"].as_array().ok_or("Missing or malformed Rox refusal list")?;
    if !refused.is_empty() {
        return Err(format!("Incomplete Rust check. Rox refused {} input(s). Inspect `refused` and check again.", refused.len()));
    }
    if check.get("verdicts_error").is_some() {
        return Err("The Rust check could not produce portable verdicts. Inspect `verdicts_error`.".into());
    }
    let listed = Verdicts::from_value(&check["verdicts"])?;
    let folder = check["verdicts_folder"].as_str().ok_or("Missing portable verdicts folder")?.to_owned();
    if let Some(file) = check["verification"].get("selected_file").cloned() {
        if !file.is_string() || check["sources"].get(file.as_str().unwrap()).is_none() {
            return Err("Invalid file selection".into());
        }
        check["functions"].as_array_mut().ok_or("Missing functions")?.retain(|f| f["file"] == file);
    }
    let actual = grotto_verdicts::rox_check::verdicts(&check, listed.unit.as_deref().unwrap_or_default(), &folder)?;
    if actual != listed {
        return Err("Portable verdicts disagree with the Rust check".into());
    }
    Ok((actual, Some(check)))
}

pub fn work(text: &str) -> Result<Value, String> {
    let (mut report, check) = read(text)?;
    let mut jobs = vec![];
    crate::compare::entries(&report)?;
    for (i, message) in crate::companion::to_repeat(&report, check.as_ref()) {
        let f = &mut report.functions[i];
        if matches!(f.verdict, Verdict::Proved | Verdict::Partial) {
            f.verdict = Verdict::Unknown;
        }
        for q in &mut f.asked {
            if q.verdict == Verdict::Proved {
                q.verdict = Verdict::Unknown;
            }
        }
        f.why.push(Why { cause: "contract to be repeated".into(), message, file: f.file.clone(), line: f.line, waits_for: None });
    }
    for (index, f) in report.functions.iter().enumerate() {
        if f.verdict == Verdict::Proved {
            continue;
        }
        let open: Vec<_> = f.asked.iter().filter(|q| q.verdict != Verdict::Proved).collect();
        let keep: Vec<_> = f.asked.iter().filter(|q| q.verdict == Verdict::Proved).collect();
        let waits: std::collections::BTreeSet<_> = f.why.iter().filter_map(|w| w.waits_for.as_ref()).collect();
        let priority = match f.verdict {
            Verdict::Refuted => 0,
            Verdict::Open => 1,
            Verdict::Partial => 2,
            _ => 3,
        };
        let source = check.as_ref().map(|c| {
            if c["format"] == crate::claims::FORMAT {
                let statements: Vec<_> = c["statements"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|s| {
                        let subject = &s["contract"]["subjects"][0];
                        subject["source"] == f.file && subject["symbol"] == f.function
                    })
                    .collect();
                return json!({"file":f.file,"sha256":c["sources"][&f.file],"statements":statements});
            }
            if c["format"] != "rox-check-1" {
                return json!({"file":f.file,"sha256":crate::companion::sources(c)[&f.file],"promise":crate::companion::promise(c,index)});
            }
            let function = &c["functions"][index];
            let file = function["file"].as_str().unwrap_or_default();
            json!({"file":file, "sha256":c["sources"][file], "promise":function["promise"]})
        });
        jobs.push((
            priority,
            &f.file,
            &f.function,
            json!({"file":f.file,"line":f.line,"function":f.function,"verdict":f.verdict,
            "source":source,"given":f.given,"open":open,"preserve":keep,"why":f.why,"waitsFor":waits}),
        ));
    }
    jobs.sort_by_key(|(priority, file, name, _)| (*priority, *file, *name));
    let items: Vec<_> = jobs.into_iter().map(|(_, _, _, j)| j).collect();
    let mut scope = check.as_ref().map(|c| {
        if c["format"] != "rox-check-1" {
            let mut scope = crate::companion::identity(c);
            scope["sources"] = crate::companion::sources(c).clone();
            if c["format"] == crate::claims::FORMAT {
                scope["coverage"] = c["coverage"].clone();
                if let Some(review) = c.get("review") {
                    scope["review"] = review.clone();
                }
            }
            return scope;
        }
        json!({"program":c["program"],"target":c["target"],
        "features":c["features"],"cfgs":c["cfgs"],"uses":c["uses"],"workspace":c["workspace"],
        "generated":c["generated"],"sources":c["sources"],"verification":c["verification"]})
    });
    if report.tool == "lox" {
        let scope = scope.get_or_insert_with(|| json!({}));
        scope["lox"] = json!(crate::companion::lox_label(check.as_ref()));
        // A complete assessment can still depend on a live reference or
        // a precondition. Keep that context without inventing open work.
        let conditional: Vec<_> = report
            .functions
            .iter()
            .filter(|f| f.verdict == Verdict::Proved && !f.given.is_empty())
            .map(|f| json!({"file":f.file,"line":f.line,"function":f.function,"given":f.given,"asked":f.asked}))
            .collect();
        if !conditional.is_empty() {
            scope["proved_under"] = json!(conditional);
        }
    }
    Ok(
        json!({"format":"rox-work-1","scope":scope,"tool":report.tool,"unit":report.unit,"report_sha256":sha256(text.as_bytes()),"functions":report.functions.len(),"items":items}),
    )
}
