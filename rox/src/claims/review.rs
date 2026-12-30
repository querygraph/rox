//! A decision concerns the statement and its assumptions. It can survive
//! a new proof or implementation, including one that fails to prove it.
use super::project::{Claim, Project, relative};
use crate::{krate, rules::sha256};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path};

#[derive(Serialize)]
pub(super) struct Statement {
    pub name: String,
    pub digest: Option<String>,
    pub contract: Value,
    proof: Option<String>,
}

fn digest(contract: &Value) -> String {
    // The same approved-rules-1 record should survive a JSON key reorder.
    let mut canonical = contract.clone();
    canonical.sort_all_objects();
    sha256(&serde_json::to_vec(&canonical).expect("JSON value"))
}

#[test]
fn approval_binds_the_specification_and_reported_definitions_but_leaves_the_proof_to_rat() {
    let project = Project::read(include_str!("../../../box-antt/examples/rox.toml")).unwrap();
    let claim = project.claim.iter().find(|c| c.name == "pair_is_under").unwrap();
    let record = |spec, proof, definition| {
        json!({"inputs":[
            {"path":"bridge/Spec.antt","sha256":sha256(spec)},
            {"path":"bridge/Proof.antt","sha256":sha256(proof)},
            {"path":"words/types.blood","sha256":sha256(definition)}
        ]})
    };
    let row = json!({"verdict":"proved","statement":"pair agrees with under","given":["pair(a: Key, b: Key)"]});
    let identity = |clause: &Value, inputs: Value| statement(&project, claim, clause, &inputs).digest.unwrap();
    let original = identity(&row, record(b"spec", b"proof", b"Key = u32"));
    assert_eq!(identity(&row, record(b"spec", b"new proof", b"Key = u32")), original);
    assert_ne!(identity(&row, record(b"new spec", b"proof", b"Key = u32")), original);

    // A file in the snapshot alone cannot tell the client which claims
    // use the definition. This is a limitation of today's record. When
    // an engine supplies the dependency, it must affect review.
    let changed = record(b"spec", b"proof", b"Key = u16");
    assert_eq!(identity(&row, changed.clone()), original);
    let with_definition = |text: &str| {
        let mut clause = row.clone();
        clause["given"].as_array_mut().unwrap().push(json!(text));
        clause
    };
    assert_ne!(identity(&with_definition("Key = u16"), changed), identity(&with_definition("Key = u32"), record(b"spec", b"proof", b"Key = u32")));
    let reference = |n| {
        let clause = with_definition(&format!("C++: parameter {n} denotes a live, initialized object with stable contents"));
        identity(&clause, record(b"spec", b"proof", b"Key = u32"))
    };
    assert_ne!(reference(1), original);
    assert_ne!(reference(1), reference(2));
}

#[test]
fn approval_depends_on_the_claim_kind_invariant_and_loop_rule() {
    let manifest = include_str!("../../tests/unirox/conditional/rox.toml");
    let project = Project::read(manifest).unwrap();
    let clause = json!({
        "statement":"words.after: if the function returns normally, the result satisfies ensures { r => r > n }",
        "given":["i <= n", "Preservation on every turn relies on the rule of Box."],
        "verdict":"proved"
    });
    let identity = |p: &Project, row: &Value| statement(p, &p.claim[0], row, &json!({})).digest.unwrap();
    let approved = identity(&project, &clause);
    let total = Project::read(&manifest.replace("postcondition-if-returns", "postcondition")).unwrap();
    assert_ne!(identity(&total, &clause), approved);
    for (index, change) in [(0, "i < n"), (1, "A different trusted rule.")] {
        let mut amended = clause.clone();
        amended["given"][index] = json!(change);
        assert_ne!(identity(&project, &amended), approved);
    }
    let mut new_proof = clause;
    new_proof["theorem"] = json!("a_new_proof");
    assert_eq!(identity(&project, &new_proof), approved);
}

pub(super) fn statement(project: &Project, claim: &Claim, row: &Value, evidence: &Value) -> Statement {
    let subjects: Vec<_> = claim.units.iter().map(|n| project.unit(n)).collect();
    let input =
        |file: &str| evidence["inputs"].as_array().and_then(|all| all.iter().find(|i| i["path"] == file)).map(|i| json!({"path":file,"sha256":i["sha256"]}));
    let spec = claim.spec.as_deref().and_then(input);
    // The set of compiler sites is implicit in the source, unlike an
    // explicitly stated contract. A new set needs a new decision.
    let sites = if claim.kind == "checks" { input(&subjects[0].source) } else { None };
    let mut scope = vec![];
    for subject in &subjects {
        for call in evidence["calls"].as_array().into_iter().flatten() {
            if call["engine"] == subject.engine && call["units"].as_array().is_some_and(|names| names.iter().any(|n| *n == subject.name)) {
                scope.push(json!({"unit":subject.name,"engine":subject.engine,"target":call["target"],"flags":call["flags"],"search":call["search"]}));
            }
        }
    }
    scope.sort_by_cached_key(Value::to_string);
    scope.dedup();
    let mut contract = json!({"name":claim.name,"owner":claim.owner,"kind":claim.kind,"subjects":subjects,
        "spec":spec,"sites":sites,"statement":row["statement"],"given":row["given"],"scope":scope});
    contract.sort_all_objects();
    let digest = (row["verdict"] != "unknown").then(|| digest(&contract));
    Statement { name: claim.name.clone(), digest, contract, proof: claim.proof.clone() }
}

/// Only this portable data is saved in the report. Reading it again for
/// `work` or `compare` never consults or updates a local approval store.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    require_reviewed: bool,
    baseline: BTreeMap<String, String>,
}

impl Policy {
    pub fn read(path: &Path, root: &Path, require_reviewed: bool) -> Result<Self, String> {
        let path = krate::resolve(path);
        let manifest = krate::relative(&root.join("rox.toml"), path.parent().ok_or("Missing review folder.")?);
        if !relative(&manifest) {
            return Err("Keep the exported review beside rox.toml or in a parent folder.".into());
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let record: Value = serde_json::from_slice(&bytes).map_err(|e| format!("Invalid review file: {e}"))?;
        if record["format"] != "approved-rules-1" || record["tool"] != "unirox" {
            return Err("Expected project decisions in approved-rules-1 for unirox.".into());
        }
        let mut baseline = BTreeMap::new();
        for rule in record["rules"].as_array().ok_or("Missing project decisions.")? {
            let name = rule["function"].as_str().ok_or("Missing claim name in review.")?;
            let approved = rule["digest"].as_str().ok_or("Missing statement digest.")?;
            if rule["file"] != manifest
                || rule.get("elsewhere").is_some()
                || rule.get("contract").is_some_and(|contract| contract["name"] != name || digest(contract) != approved)
                || baseline.insert(name.to_string(), approved.to_string()).is_some()
            {
                return Err(format!("Invalid, foreign or repeated decision about {name}."));
            }
        }
        let policy = Self { require_reviewed, baseline };
        policy.validate()?;
        Ok(policy)
    }

    fn validate(&self) -> Result<(), String> {
        if self
            .baseline
            .iter()
            .any(|(name, d)| name.trim().is_empty() || name.contains(char::is_control) || d.len() != 64 || !d.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return Err("Invalid statement identity in project approval.".into());
        }
        Ok(())
    }

    pub fn assess(&self, project: &Project, statements: &[Statement]) -> Result<(bool, Value), String> {
        // Also validate a saved policy reconstructed by work or compare.
        self.validate()?;
        let mut rows = vec![];
        let mut approved = 0;
        let mut compatible = true;
        for rule in statements {
            let standing = match (self.baseline.get(&rule.name), &rule.digest) {
                (None, _) => "missing",
                (Some(_), None) => "unknown",
                (Some(old), Some(now)) if old == now => "approved",
                _ => "changed",
            };
            approved += usize::from(standing == "approved");
            compatible &= matches!(standing, "missing" | "approved");
            rows.push(json!({"name":rule.name,"standing":standing}));
        }
        for name in self.baseline.keys().filter(|name| !statements.iter().any(|s| s.name == **name)) {
            let known = project.claim.iter().any(|c| c.name == *name);
            compatible &= known;
            rows.push(json!({"name":name,"standing":if known {"not checked"}else{"gone"}}));
        }
        let complete = compatible && approved == statements.len();
        let passed = if self.require_reviewed { complete } else { compatible };
        Ok((
            passed,
            json!({"policy":self,"passed":passed,"complete":complete,"approved":approved,
            "requested":statements.len(),"declared":project.claim.len(),"claims":rows}),
        ))
    }
}
