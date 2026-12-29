//! A name tracks a claim between runs. Its subject and assumptions decide
//! whether an earlier review still covers what was checked.
use super::project::Project;
use crate::compare::{Change, Comparison, PromiseChange};
use grotto_verdicts::Verdict;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

struct Item {
    file: String,
    symbol: String,
    verdict: Verdict,
    meaning: Value,
    build: Value,
}

fn named(report: &Value) -> Result<BTreeMap<String, Item>, String> {
    let project = Project::read(report["manifest"].as_str().ok_or("Missing rox.toml")?)?;
    let evidence = &report["evidence"];
    let mut items = BTreeMap::new();
    for answer in evidence["claims"].as_array().ok_or("Missing claims.")? {
        let claim = project.claim.iter().find(|c| c.name == answer["name"]).ok_or("Unknown claim.")?;
        let units: Vec<_> = claim.units.iter().map(|n| project.unit(n)).collect();
        let spec = claim.spec.as_ref().and_then(|path| evidence["inputs"].as_array()?.iter().find(|i| i["path"] == *path));
        let meaning = json!({"owner":claim.owner,"kind":claim.kind,"subjects":units,"spec":spec,
            "statement":answer["statement"],"given":answer["given"]});
        let used = answer["tools"].as_array().ok_or("Missing claim tools.")?;
        let tools: BTreeMap<_, _> = evidence["tools"]
            .as_array()
            .ok_or("Missing tools.")?
            .iter()
            .filter(|t| used.contains(&t["name"]))
            .map(|t| (t["name"].as_str().unwrap_or_default(), t))
            .collect();
        // A C++ compiler or target can change the equality without affecting
        // the independent Blood claims. Ignore the order of the tool table.
        let calls: BTreeSet<_> = evidence["calls"]
            .as_array()
            .ok_or("Missing engine calls.")?
            .iter()
            .filter(|call| units.iter().any(|u| call["engine"] == u.engine && call["units"].as_array().is_some_and(|names| names.iter().any(|n| *n == u.name))))
            .map(|call| json!([call["engine"], call["target"], call["flags"], call["search"]]).to_string())
            .collect();
        items.insert(
            claim.name.clone(),
            Item {
                file: units[0].source.clone(),
                symbol: units[0].symbol.clone(),
                meaning,
                build: json!([tools, calls]),
                verdict: serde_json::from_value(answer["verdict"].clone()).map_err(|e| e.to_string())?,
            },
        );
    }
    Ok(items)
}

pub(crate) fn compare(before: &Value, after: &Value) -> Result<Comparison, String> {
    let a = named(before)?;
    let b = named(after)?;
    let count = |items: &BTreeMap<String, Item>| items.values().filter(|i| i.verdict == Verdict::Proved).count();
    if count(&a) == 0 {
        return Err("The baseline has no proved claim.".into());
    }
    let mut changes = vec![];
    let mut review = vec![];
    let mut gained = 0;
    for name in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        let (was, now) = (a.get(name), b.get(name));
        let (old, new) = (was.map(|i| i.verdict), now.map(|i| i.verdict));
        let item = now.or(was).unwrap();
        let reason = match (was, now) {
            (Some(x), Some(y)) if x.meaning != y.meaning => {
                review.push(PromiseChange {
                    file: item.file.clone(),
                    function: item.symbol.clone(),
                    before: Some(json!({"name":name,"claim":x.meaning})),
                    after: Some(json!({"name":name,"claim":y.meaning})),
                });
                "claim changed"
            }
            (None, _) => "added",
            (_, None) => "missing",
            _ if old != new => "verdict changed",
            (Some(x), Some(y)) if x.build != y.build => "build changed",
            _ => continue,
        };
        gained += usize::from(old != Some(Verdict::Proved) && new == Some(Verdict::Proved));
        changes.push(Change {
            file: item.file.clone(),
            function: item.symbol.clone(),
            claim: Some(name.clone()),
            old,
            new,
            reason,
            lost: old == Some(Verdict::Proved),
        });
    }
    let lost = changes.iter().filter(|c| c.lost).count();
    Ok(Comparison {
        format: "rox-compare-1",
        tool: "unirox".into(),
        before_unit: Some("rox.toml".into()),
        after_unit: Some("rox.toml".into()),
        passed: lost == 0 && review.is_empty(),
        proved_before: count(&a),
        proved_after: count(&b),
        lost,
        gained,
        changes,
        review: Some(review),
    })
}
