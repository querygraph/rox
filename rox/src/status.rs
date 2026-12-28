//! Compare a fresh Rat admission replay to the Den history obtained by Rat.
//! Inputs must come from trusted runs. This comparison neither signs nor dates a proof.
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn string<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    v[key].as_str().filter(|x| !x.trim().is_empty()).ok_or_else(|| format!("Missing or invalid {key}"))
}
fn number(v: &Value, key: &str) -> Result<u64, String> {
    v[key].as_u64().filter(|x| *x > 0).ok_or_else(|| format!("Missing or invalid {key}"))
}
fn array<'a>(v: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    v[key].as_array().ok_or_else(|| format!("Missing or invalid {key}"))
}
fn digest(v: &Value, key: &str) -> bool {
    v[key].as_str().is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
}
fn inputs(v: &Value) -> bool {
    v["scope"] == "library"
        && v["target"] == "x86_64-linux"
        && ["unproved", "axioms"].iter().all(|k| v.get(k).is_none_or(|a| a.as_array().is_some_and(Vec::is_empty)))
        && ["source_sha256", "inputs_sha256", "recipe_sha256", "prover_sha256"].iter().all(|k| digest(v, k))
}
fn revisions(v: &Value) -> Result<Value, String> {
    let map = v.get("revisions").cloned().unwrap_or_else(|| json!({}));
    if !map.as_object().is_some_and(|m| m.iter().all(|(k, r)| v["with"].get(k).is_some() && r.as_u64().is_some_and(|n| n > 0))) {
        return Err("Invalid revision map".into());
    }
    Ok(map)
}

pub fn status(replay: &Value, info: &Value, since: u64) -> Result<Value, String> {
    if replay["format"] != "rat-replay-1" || info["format"] != "rat-info-1" {
        return Err("Expected rat-replay-1 and rat-info-1".into());
    }
    let name = string(replay, "name")?;
    let version = string(replay, "version")?;
    let rattle = string(replay, "rattle")?;
    let admission = &replay["admission"];
    string(admission, "rattle")?;
    if !matches!(string(admission, "by")?, "publisher" | "den") {
        return Err("Unknown admission authority".into());
    }
    let started = number(replay, "started")?;
    if number(replay, "ended")? < started || started < number(replay, "published")? {
        return Err("Invalid replay interval".into());
    }
    let deps = admission["with"].as_object().ok_or("Missing admission dependencies")?;
    let copies = revisions(admission)?;
    let matches: Vec<_> = array(info, "versions")?.iter().filter(|r| r["version"] == version).collect();
    if info["name"] != name || matches.len() != 1 || !digest(replay, "archive_sha256") {
        return Err("Expected one matching release and a valid archive digest".into());
    }
    let release = matches[0];
    let published = number(release, "published")?;
    let mut seen = BTreeSet::new();
    let mut root = None;
    let mut local = true;
    for p in array(replay, "packages")? {
        let id = string(p, "name")?;
        string(p, "version")?;
        if !seen.insert(id) {
            return Err("Duplicate package in replay".into());
        }
        if id == name {
            root = Some(p)
        } else if deps.get(id) != Some(&p["version"]) {
            return Err("Unexpected replay dependency".into());
        }
        local &= p["result"] == "proved" && p["proved"] == true && p["cached"] == false && inputs(&p["inputs"]);
    }
    let package = root.ok_or("Missing replay root")?;
    if seen.len() != deps.len() + 1 || package["version"] != version {
        return Err("Incomplete replay or wrong version".into());
    }
    for record in [release, replay] {
        if !matches!(record.get("yanked"), Some(Value::Null | Value::String(_))) {
            return Err("Missing or malformed withdrawal status".into());
        }
    }
    let mut latest = None;
    let mut conclusive = None;
    let mut success = None;
    let mut last = published;
    for c in array(info, "checks")? {
        if string(c, "version")? != version || string(&c["prover"], "name")? != "Rattle" {
            continue;
        }
        let first = number(c, "first")?;
        let end = number(c, "last")?;
        number(c, "runs")?;
        if first < last || end < first {
            return Err("Out-of-order recheck history".into());
        }
        last = end;
        latest = Some(c);
        match string(c, "result")? {
            "failed" | "proved" => conclusive = Some(c),
            "unfinished" => (),
            _ => return Err("Unknown recheck outcome".into()),
        }
        if c["result"] == "proved"
            && inputs(&c["inputs"])
            && c["inputs"] == package["inputs"]
            && c["prover"]["version"] == rattle
            && c["with"] == admission["with"]
            && revisions(c)? == copies
        {
            success = Some(c)
        }
    }
    let state = if release.get("yanked") != Some(&Value::Null) || replay.get("yanked") != Some(&Value::Null) {
        "withdrawn"
    } else if release["sha256"] != replay["archive_sha256"] || release["published"] != replay["published"] || release["proof"] != *admission {
        "changed"
    } else if !local || package["covers_code"] != true {
        "replay-incomplete"
    } else if let Some(c) = latest {
        if c["result"] == "unfinished" {
            "unfinished"
        } else if !inputs(&c["inputs"]) {
            "unknown"
        } else if c["inputs"] != package["inputs"] || c["prover"]["version"] != rattle || c["with"] != admission["with"] || revisions(c)? != copies {
            "changed"
        } else if c["result"] == "failed" {
            "failed"
        } else if last < since || started < since {
            "stale"
        } else {
            "proved"
        }
    } else {
        "no-observation"
    };
    Ok(json!({"format":"rox-status-1","status":state,"name":name,"version":version,"archive_sha256":replay["archive_sha256"],
        "since":since,"replay_started":started,"replay_ended":replay["ended"],"packages":replay["packages"],"inputs":package["inputs"],"admission":admission,"latest":latest,"conclusive":conclusive,"last_matching_success":success}))
}
