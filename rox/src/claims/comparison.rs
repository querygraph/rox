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
        let meaning = super::review::statement(&project, claim, answer, evidence).contract;
        let used = answer["tools"].as_array().ok_or("Missing claim tools.")?;
        // Rat qualifies a tool only when another engine reports a different
        // entry of the same name. Recover this claim's names as Evidence::parts
        // does, retaining every measurement and leaving the record untouched.
        let prefix = format!("{}:", claim.owner);
        let mut tools = BTreeMap::new();
        for tool in evidence["tools"].as_array().ok_or("Missing tools.")?.iter().filter(|t| used.contains(&t["name"])) {
            let full = tool["name"].as_str().ok_or("Missing tool name.")?;
            let name = full.strip_prefix(&prefix).unwrap_or(full);
            let mut entry = tool.clone();
            entry["name"] = json!(name);
            if tools.insert(name, entry).is_some() {
                return Err(format!("Ambiguous tool {name:?} for claim {}.", claim.name));
            }
        }
        items.insert(
            claim.name.clone(),
            Item {
                file: units[0].source.clone(),
                symbol: units[0].symbol.clone(),
                meaning,
                build: json!(tools),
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
                if x.meaning["scope"] != y.meaning["scope"] && x.meaning["subjects"] == y.meaning["subjects"] { "build changed" } else { "claim changed" }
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
        lox: None,
        withheld: vec![],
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

#[cfg(test)]
mod tests {
    use super::*;

    // Rat qualifies both kernel names when two engines measure the same binary.
    // A counterexample can let Vox answer without calling the kernel at all.
    fn report(name: &str, vox: Option<&str>) -> Value {
        let manifest =
            include_str!("../../tests/unirox/conditional/rox.toml").to_string() + include_str!("../../tests/unirox/vox/rox.toml").split_once('\n').unwrap().1;
        let kernel = |name: &str, owner: &str| json!({"name":name,"sha256":"a".repeat(64),"measured_by":owner,"version":"1"});
        let mut tools = vec![kernel(name, "box")];
        let mut claims = vec![json!({"owner":"box","name":"after_post","verdict":"proved","tools":[name]})];
        if let Some(verdict) = vox {
            let mut used = vec![];
            if verdict == "proved" {
                tools.push(kernel("vox:antt", "vox"));
                used.push("vox:antt");
            }
            claims.push(json!({"owner":"vox","name":"quote_standard","verdict":verdict,"tools":used}));
        }
        json!({"manifest":manifest,"evidence":{"claims":claims,"tools":tools}})
    }

    #[test]
    fn a_vox_counterexample_costs_only_the_vox_proof() {
        let diff = compare(&report("box:antt", Some("proved")), &report("antt", Some("refuted"))).unwrap();
        assert_eq!((diff.lost, diff.changes.len()), (1, 1));
        assert_eq!(diff.changes[0].claim.as_deref(), Some("quote_standard"));
        assert_eq!(diff.changes[0].reason, "verdict changed");
    }

    #[test]
    fn adding_or_removing_vox_leaves_the_box_build_alone() {
        let one = report("antt", None);
        let two = report("box:antt", Some("proved"));
        for (before, after, lost) in [(&one, &two, 0), (&two, &one, 1)] {
            let diff = compare(before, after).unwrap();
            assert_eq!((diff.lost, diff.changes.len()), (lost, 1));
            assert_eq!(diff.changes[0].claim.as_deref(), Some("quote_standard"));
        }
    }

    #[test]
    fn a_real_kernel_change_or_foreign_prefix_still_costs_the_proof() {
        let one = report("antt", None);
        let two = report("box:antt", Some("proved"));
        let check = |changed: &Value| {
            let diff = compare(&one, changed).unwrap();
            assert_eq!(diff.lost, 1);
            let lost = diff.changes.iter().find(|c| c.lost).unwrap();
            assert_eq!(lost.claim.as_deref(), Some("after_post"));
            assert_eq!(lost.reason, "build changed");
        };
        check(&report("vox:antt", None));
        for (key, value) in [("sha256", "b".repeat(64)), ("version", "2".into()), ("measured_by", "vox".into())] {
            let mut changed = two.clone();
            changed["evidence"]["tools"][0][key] = json!(value);
            check(&changed);
        }
    }

    #[test]
    fn two_tools_cannot_hide_under_one_comparison_name() {
        let mut mixed = report("box:antt", None);
        mixed["evidence"]["claims"][0]["tools"] = json!(["antt", "box:antt"]);
        let plain = report("antt", None);
        mixed["evidence"]["tools"].as_array_mut().unwrap().push(plain["evidence"]["tools"][0].clone());
        assert!(compare(&plain, &mixed).is_err());
    }
}
