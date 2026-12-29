//! Which claims the person or agent asked Rat to check.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Project {
    format: String,
    pub unit: Vec<Unit>,
    pub claim: Vec<Claim>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Unit {
    pub name: String,
    pub engine: String,
    pub source: String,
    pub symbol: String,
    pub target: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Claim {
    pub name: String,
    pub owner: String,
    pub kind: String,
    pub units: Vec<String>,
    pub spec: Option<String>,
    pub proof: Option<String>,
}

pub(super) fn relative(path: &str) -> bool {
    grotto_verdicts::portable(path) && !path.contains([':', '\0', '\r', '\n']) && path.split('/').all(|s| !matches!(s, "" | "." | ".."))
}

fn named(text: &str) -> bool {
    !text.trim().is_empty() && !text.starts_with('-') && !text.contains(char::is_control)
}

impl Project {
    pub fn read(text: &str) -> Result<Self, String> {
        let project: Self = toml::from_str(text).map_err(|e| format!("rox.toml: {e}"))?;
        if project.format != "rox-project-1" || project.unit.is_empty() || project.claim.is_empty() {
            return Err("Expected rox-project-1 with at least one unit and one claim.".into());
        }
        let mut names = BTreeSet::new();
        for u in &project.unit {
            if !named(&u.name)
                || !names.insert(&u.name)
                || !relative(&u.source)
                || !named(&u.symbol)
                || !matches!(u.engine.as_str(), "box" | "lox" | "vox" | "rox")
                || u.target.as_ref().is_some_and(|t| !named(t))
            {
                return Err(format!("Invalid or duplicate unit {:?} in rox.toml.", u.name));
            }
        }
        names.clear();
        for c in &project.claim {
            let mut units = BTreeSet::new();
            let valid = c.units.iter().all(|n| units.insert(n) && project.unit.iter().any(|u| u.name == *n));
            let owner = c.units.first().and_then(|n| project.unit.iter().find(|u| &u.name == n));
            let fields = match (c.owner.as_str(), c.kind.as_str()) {
                ("box", "equality") => c.units.len() == 2 && c.spec.as_deref().is_some_and(relative) && c.proof.as_deref().is_some_and(relative),
                ("box", "checks" | "safety" | "postcondition") | ("vox", "contract" | "property" | "safety") | ("rox", "contract" | "safety" | "property") => {
                    c.units.len() == 1 && c.spec.is_none() && c.proof.is_none()
                }
                _ => false,
            };
            if !named(&c.name) || !names.insert(&c.name) || !valid || !fields || owner.is_none_or(|u| u.engine != c.owner) {
                return Err(format!("Invalid or duplicate claim {:?} in rox.toml. Check the owner, kind, units and companion.", c.name));
            }
        }
        Ok(project)
    }

    /// Repeated --claim arguments never reorder the manifest or silently narrow a request.
    pub fn select(&self, requested: &[String]) -> Result<Vec<&Claim>, String> {
        let names: BTreeSet<_> = requested.iter().collect();
        let chosen: Vec<_> = self.claim.iter().filter(|c| names.is_empty() || names.contains(&c.name)).collect();
        if !requested.is_empty() && chosen.len() != requested.len() {
            return Err("Unknown or duplicate --claim. Use each name from rox.toml once.".into());
        }
        Ok(chosen)
    }

    pub fn unit(&self, name: &str) -> &Unit {
        self.unit.iter().find(|u| u.name == name).expect("all unit references validated by read")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &str = include_str!("../../../box-antt/examples/rox.toml");

    #[test]
    fn choose_in_manifest_order() {
        let project = Project::read(EXAMPLE).unwrap();
        assert_eq!(project.select(&[]).unwrap().len(), 4);
        let selected = project.select(&["pair_is_under".into(), "pair_checks".into()]).unwrap();
        assert_eq!(selected[0].name, "pair_checks");
        assert_eq!(selected[1].units, ["pair", "under"]);
        assert!(project.select(&["pair_safe".into(), "pair_safe".into()]).is_err());
        assert!(project.select(&["unknown".into()]).is_err());
    }

    #[test]
    fn refuse_ambiguous_claims_and_unbound_companions() {
        for (old, new) in [
            ("rox-project-1", "rox-project-2"),
            ("pair_safe", "pair_post"),
            ("pair_safe", ""),
            ("name = \"under\"", "name = \"pair\""),
            ("owner = \"box\"", "owner = \"lox\""),
            ("\"pair\", \"under\"", "\"under\", \"pair\""),
            ("\"pair\", \"under\"", "\"pair\", \"missing\""),
            ("bridge/Proof.antt", "../secret"),
            ("bridge/Spec.antt", "/tmp/rule"),
            ("postcondition", "typo"),
        ] {
            assert!(Project::read(&EXAMPLE.replace(old, new)).is_err(), "{old}");
        }
    }
}
