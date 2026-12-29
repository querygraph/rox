//! One set of interpretation rules for the CLI, editor and saved work lists.
use super::evidence::{Answer, Evidence, Witness};
use super::project::{IF_RETURNS, Project};
use grotto_verdicts::{Asked, Function, Verdict, Verdicts, Why};
use serde_json::{Value, json};

fn kernels(names: &[String]) -> bool {
    names.len() == 2 && names.iter().any(|n| n == "antt-new") && names.iter().any(|n| n == "antt-proved")
}

// Box prints either two booleans or two unsigned decimal words. Distinct
// spellings of one integer must never be shown as unequal results.
fn different(left: &str, right: &str) -> bool {
    let word = |s: &str| s.parse::<u64>().ok().filter(|v| v.to_string() == s);
    matches!((left, right), ("true", "false") | ("false", "true")) || matches!((word(left),word(right)),(Some(a),Some(b)) if a!=b)
}

impl Witness {
    fn explain(&self, row: &Answer) -> Result<String, String> {
        let inputs = self.inputs.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join(", ");
        if self.inputs.iter().any(|(k, v)| k.is_empty() || v.is_empty()) {
            return Err("Missing counterexample value.".into());
        }
        if row.kind == IF_RETURNS {
            if row.owner != "box" || !kernels(&self.checked_by) || !kernels(&row.checkers) || self.traps.is_some() || self.results.is_some() {
                return Err("A conditional postcondition needs a normal return and a failed clause checked by both kernels.".into());
            }
            let valid = |s: &str| !s.trim().is_empty() && !s.contains(char::is_control);
            let values =
                self.returned.as_ref().filter(|v| !v.is_empty() && v.iter().all(|(k, v)| valid(k) && valid(v))).ok_or("Box omitted the returned value.")?;
            // The theorem proves that a call returned and broke the clause.
            // The concrete return value comes from Box's evaluation.
            let shown = values.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join(", ");
            return Ok(format!("Both kernels confirmed a normal return and a failed postcondition at ({inputs}). Box computed {shown}."));
        }
        if self.returned.is_some() {
            return Err("Only a conditional postcondition can report a returned value.".into());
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
                && different(left, right)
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
        if self.verdict == Unknown && !self.checkers.is_empty() {
            return Err("No checker can certify an unknown claim.".into());
        }
        if self.verdict != Unknown && matches!(self.kind.as_str(), IF_RETURNS | "postcondition") {
            let conditional = self.statement.contains("if the function returns normally");
            if conditional != (self.kind == IF_RETURNS) {
                return Err("The statement and the claim disagree about whether normal return is required.".into());
            }
        }
        if self.owner == "rox" && self.kind == "safety" && (self.verdict != Unknown || !self.asked.is_empty()) {
            let [safe, panic] = self.asked.as_slice() else {
                return Err("The Rust safety claim requires both native answers.".into());
            };
            let expected = match (safe.verdict, panic.verdict) {
                (Proved, Proved) => Proved,
                (Unknown, _) | (_, Unknown) => Unknown,
                (Open, Open | Proved) | (Proved, Open) => Open,
                _ => return Err("Unexpected Rust safety or panic answer.".into()),
            };
            if safe.text != "safe" || panic.text != "never panics" || expected != self.verdict {
                return Err("The Rust safety and panic answers disagree with the verdict.".into());
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compare_words_as_box_prints_them() {
        assert!(different("false", "true"));
        assert!(different("18446744073709551615", "0"));
        for (a, b) in [("1", "01"), ("0", "false"), ("true", "true"), ("0", "-0"), ("", "1"), ("18446744073709551616", "0")] {
            assert!(!different(a, b));
        }
    }

    #[test]
    fn safety_alone_does_not_prove_the_absence_of_panics() {
        let mut row: Answer = serde_json::from_value(json!({"name":"half_safe","owner":"rox","kind":"safety","units":["half"],
            "statement":"half is safe and never panics","given":[],"source":{"file":"src/lib.rs","line":1},
            "verdict":"proved","checkers":["rattle"],"inputs":[],"artifacts":[],"tools":[],
            "asked":[{"text":"safe","verdict":"proved"},{"text":"never panics","verdict":"open"}]}))
        .unwrap();
        assert!(row.explain("half").is_err());
        row.verdict = Verdict::Open;
        row.checkers.clear();
        assert!(row.explain("half").unwrap().is_some());
        row.asked[1].verdict = Verdict::Proved;
        row.verdict = Verdict::Proved;
        row.checkers.push("rattle".into());
        assert_eq!(row.explain("half").unwrap(), None);
        row.asked[1].text = "always ends".into();
        assert!(row.explain("half").is_err());
    }
}
