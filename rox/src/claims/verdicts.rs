//! One set of interpretation rules for the CLI, editor and saved work lists.
use super::evidence::{Answer, Evidence, Witness};
use super::project::Project;
use grotto_verdicts::{Asked, Function, Verdict, Verdicts, Why};
use serde_json::{Value, json};

fn kernels(names: &[String]) -> bool {
    names.len() == 2 && names.iter().any(|n| n == "antt-new") && names.iter().any(|n| n == "antt-proved")
}

impl Witness {
    fn explain(&self, row: &Answer) -> Result<String, String> {
        let inputs = self.inputs.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join(", ");
        if self.inputs.iter().any(|(k, v)| k.is_empty() || v.is_empty()) {
            return Err("Missing counterexample value.".into());
        }
        if row.kind == "equality" {
            if !kernels(&self.checked_by) || !kernels(&row.checkers) {
                return Err("Both kernels must check a refuted equality.".into());
            }
            if self.traps == Some(true) && self.results.is_none() {
                return Ok(format!("Both kernels confirmed a trap at ({inputs})."));
            }
            if let Some(results) = &self.results
                && self.traps.is_none()
                && results.len() == 2
                && let (Some(left), Some(right)) = (results.get(&row.units[0]), results.get("specification"))
                && !left.is_empty()
                && !right.is_empty()
                && left != right
            {
                return Ok(format!("Both kernels confirmed ({inputs}) gives {left} for {} and {right} for the specification.", row.units[0]));
            }
            return Err("Expected either a trap or two distinct results.".into());
        }
        if self.traps.is_some() || self.results.is_some() {
            return Err("Only an equality reports a trap or two results.".into());
        }
        match row.owner.as_str() {
            "vox" if self.checked_by == ["vox"] && row.checkers.is_empty() => Ok(format!("Refuted in the Vox model at ({inputs}).")),
            "box" if kernels(&self.checked_by) && kernels(&row.checkers) => Ok(format!("Both kernels confirmed ({inputs}).")),
            "rox" if self.checked_by == ["rattle"] && row.checkers == ["rattle"] => Ok(format!("Rattle confirmed ({inputs}).")),
            _ => Err("Missing or inconsistent witness checkers.".into()),
        }
    }
}

impl Answer {
    fn explain(&self, symbol: &str) -> Result<Option<String>, String> {
        use Verdict::*;
        if self.witness.is_some() != (self.verdict == Refuted) || self.returns.is_some() && (self.kind != "equality" || self.verdict != Proved) {
            return Err("Witness or return theorem contradicts the verdict.".into());
        }
        if self.kind == "checks" {
            let expected = match &self.counts {
                None => Unknown,
                Some(c) if c.remaining != 0 => Open,
                Some(c) if c.proved != 0 => Proved,
                _ => Unknown,
            };
            if self.verdict != expected || expected != Unknown && self.checkers != ["blood"] {
                return Err("Blood site counts disagree with the claim.".into());
            }
            if expected != Unknown
                && self.statement != format!("{symbol}: {}", crate::companion::SITES)
                && self.statement != format!("Every overflow and bounds check that Blood lists in {symbol} can't fail.")
            {
                return Err("Blood site counts cannot establish this statement.".into());
            }
        } else if self.counts.is_some() {
            return Err("Unexpected site counts.".into());
        } else if self.verdict == Proved {
            let checked = match self.owner.as_str() {
                "box" | "vox" => kernels(&self.checkers),
                "rox" => self.checkers == ["rattle"],
                _ => false,
            };
            if !checked {
                return Err("A required proof checker is missing.".into());
            }
            if self.kind == "equality" {
                let name = symbol.rsplit('.').next().unwrap_or_default();
                if self.returns.as_deref() != Some(&format!("boxproof.checked_safe_{name}"))
                    || self.theorem.as_deref() != Some(&format!("boxproof.checked_exact_{name}"))
                {
                    return Err("Equality needs the value theorem and the matching return theorem.".into());
                }
            }
        }
        let mut messages = vec![];
        if let Some(witness) = &self.witness {
            messages.push(witness.explain(self)?);
        }
        for reason in &self.why {
            if let Some(message) = reason["message"].as_str().filter(|s| !s.trim().is_empty()) {
                messages.push(message.to_owned());
            }
        }
        if self.verdict == Proved {
            return if messages.is_empty() { Ok(None) } else { Err("A proved claim also has a failure.".into()) };
        }
        if messages.is_empty() {
            messages.push(match self.verdict {
                Unknown => "No answer for this claim.".into(),
                _ => "The claim remains open.".into(),
            });
        }
        Ok(Some(messages.join(" ")))
    }
}

pub(super) fn project(project: &Project, evidence: &Evidence) -> Result<(Verdicts, u8, Value), String> {
    use Verdict::*;
    let mut functions = Vec::new();
    let mut exit = 0;
    let mut counts = json!({"declared":project.claim.len(),"requested":evidence.claims.len(),"proved":0,"refuted":0,"open":0,"partial":0,"unknown":0});
    for unit in &project.unit {
        let mut function =
            Function { file: unit.source.clone(), function: unit.symbol.clone(), line: 0, verdict: Unknown, given: vec![], asked: vec![], why: vec![] };
        let mut sites_only = true;
        for row in evidence.claims.iter().filter(|r| r.units[0] == unit.name) {
            let name = &row.name;
            let reason = row.explain(&unit.symbol).map_err(|msg| format!("{name}: {msg}"))?;
            let verdict = row.verdict;
            counts[verdict.word()] = json!(counts[verdict.word()].as_u64().unwrap() + 1);
            exit = exit.max(match verdict {
                Proved => 0,
                Unknown => 2,
                _ => 1,
            });
            sites_only &= row.kind == "checks";
            // A postcondition can point to its own line below the function.
            // Preserve that line on the claim and use the earliest one for the outline.
            if let Some(line) = row.source.line
                && (function.line == 0 || line < function.line)
            {
                function.line = line;
            }
            function.asked.push(Asked { text: format!("{name} · {}", row.statement), verdict });
            for assumption in &row.given {
                if !function.given.contains(assumption) {
                    function.given.push(assumption.clone());
                }
            }
            if let Some(message) = reason {
                function.why.push(Why {
                    cause: verdict.word().into(),
                    message: format!("{name} · {message}"),
                    file: row.source.file.clone(),
                    line: row.source.line.unwrap_or(1),
                    waits_for: None,
                });
            }
        }
        if function.asked.is_empty() {
            continue;
        }
        function.line = function.line.max(1);
        let has = |v| function.asked.iter().any(|q| q.verdict == v);
        function.verdict = if has(Refuted) {
            Refuted
        } else if function.asked.iter().all(|q| q.verdict == Unknown) {
            Unknown
        } else if function.asked.iter().all(|q| q.verdict == Proved) && !sites_only {
            Proved
        } else if has(Proved) || has(Partial) {
            Partial
        } else {
            Open
        };
        if sites_only && function.why.is_empty() {
            function.why.push(Why {
                cause: "site checks".into(),
                message: "Only Blood's listed checks were requested.".into(),
                file: unit.source.clone(),
                line: function.line,
                waits_for: None,
            });
        }
        functions.push(function);
    }
    Ok((Verdicts::new("unirox", "rox.toml", functions).checked()?, exit, counts))
}
