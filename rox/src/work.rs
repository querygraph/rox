//! A portable work list. Keep the original evidence for review and comparison.
use crate::rules::sha256;
use grotto_verdicts::{Verdict, Verdicts};
use serde_json::{Value, json};

/// Recompute portable verdicts from the same selected functions before using a combined report.
pub(crate) fn read(text: &str) -> Result<(Verdicts, Option<Value>), String> {
    let mut check: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if check["format"] != "rox-check-1" {
        return Ok((Verdicts::read(text)?, None));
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
    let (report, check) = read(text)?;
    let mut jobs = vec![];
    crate::compare::entries(&report)?;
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
    let scope = check.as_ref().map(|c| {
        json!({"program":c["program"],"target":c["target"],
        "features":c["features"],"cfgs":c["cfgs"],"uses":c["uses"],"workspace":c["workspace"],
        "generated":c["generated"],"sources":c["sources"],"verification":c["verification"]})
    });
    Ok(
        json!({"format":"rox-work-1","scope":scope,"tool":report.tool,"unit":report.unit,"report_sha256":sha256(text.as_bytes()),"functions":report.functions.len(),"items":items}),
    )
}
