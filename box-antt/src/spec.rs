//! A separate AnTT specification can add an exact result theorem to a
//! checked function. Its bytes are a promise. A proof term is evidence
//! for that promise and may change without changing the promise.
use crate::{
    blood::Function,
    circuit::Certificate,
    model::{Claim, Model, qualify},
    tools::sha,
    witness::Witness,
    word,
};
use anyhow::{Context, Result, ensure};
use std::{fs, path::PathBuf};

pub struct Companion {
    pub spec: String,
    pub proof: Option<String>,
    pub foreign: Option<crate::lox::Foreign>,
    paths: (PathBuf, Option<PathBuf>),
}

impl Companion {
    pub fn read(spec: &Option<PathBuf>, proof: &Option<PathBuf>) -> Result<Option<Self>> {
        let Some(p) = spec else {
            ensure!(proof.is_none(), "--proof needs --spec");
            return Ok(None);
        };
        let spec = fs::read_to_string(p).context("reading --spec")?;
        let proof_text = proof.as_ref().map(fs::read_to_string).transpose().context("reading --proof")?;
        ensure!(spec.len() <= 1 << 20 && proof_text.as_ref().is_none_or(|s| s.len() <= 1 << 20), "specification or proof too large");
        ensure!(
            !["Code", "Goals", "Proof"].iter().any(|m| spec.contains(&format!("boxproof.{m}"))),
            "a specification must stand apart from the implementation"
        );
        Ok(Some(Self { spec, proof: proof_text, foreign: None, paths: (p.to_owned(), proof.clone()) }))
    }

    pub fn unchanged(&self) -> Result<()> {
        if let Some(foreign) = &self.foreign {
            foreign.unchanged()?;
        }
        ensure!(
            self.spec == fs::read_to_string(&self.paths.0)? && self.proof == self.paths.1.as_ref().map(fs::read_to_string).transpose()?,
            "companion changed while checking"
        );
        Ok(())
    }

    pub fn question(&self, f: &Function) -> String {
        let extra = self.foreign.as_ref().map(|other| format!(", Lox {} SHA-256 {}", other.symbol, other.digest())).unwrap_or_default();
        format!("result agrees with Spec.{} (AnTT SHA-256 {}{extra})", f.name, sha(&self.spec))
    }

    pub fn extend(&self, f: &Function, m: &mut Model) {
        let id = format!("exact_{}", f.name);
        let name = &f.name;
        let params = &m.params;
        let premise = if f.pre.is_some() { format!("W.Same (Code.admitted_{name}{params}) W.on → ") } else { String::new() };
        let more = if f.pre.is_some() { " admitted" } else { "" };
        m.goals.insert_str(0, "use boxproof.Spec\n");
        m.goals
            .push_str(&format!("\nabbrev pub Goal_{id} : Type 0\nGoal_{id} = {}{premise}W.Same (Code.value_{name}{params}) (Spec.{name}{params})\n", m.quant));
        m.spec = Some(self.spec.clone());
        m.proof = self.proof.clone();
        m.foreign = self.foreign.clone();
        let term = if self.proof.is_some() { format!("  Proof.proof_{name}{params}{more}") } else { "  same".to_owned() };
        m.claims.push(Claim {
            id,
            text: self.question(f),
            cert: Ok(Certificate { answer: Ok(term), tables: Default::default(), nodes: 0, steps: 0 }),
            results: None,
            returned: vec![],
            broken: None,
        });
        m.extra = more;
    }

    /// State that one admitted input returns, and gives two different results. All parts
    /// compute, so the kernels need no authored proof.
    pub fn contradict(&self, f: &Function, w: &Witness, m: &mut Model) {
        let name = &f.name;
        let id = format!("exact_{name}");
        let literal = |width: u8, value: u64| format!("({})", qualify(&word::literal(width, value)));
        let inputs = f.args.iter().zip(&w.inputs).map(|((_, width), v)| format!(" {}", literal(*width, *v))).collect::<String>();
        let (blood, other) = (literal(f.ret, w.blood), literal(f.ret, w.specification));
        let admitted = if f.pre.is_some() { format!(" × (W.Same (Code.admitted_{name}{inputs}) W.on)") } else { String::new() };
        m.goals.insert_str(0, "use boxproof.Spec\n");
        m.goals.push_str(&format!(
            "\nabbrev pub Goal_counter_{id} : Type 0\nGoal_counter_{id} = (W.Same (Code.value_{name}{inputs}) {blood}) × (W.Same (Spec.{name}{inputs}) {other}) × (W.Same (W.eq{} {blood} {other}) W.off) × (W.Same (Code.safe_{name}{inputs}) W.on){admitted}\n",
            f.ret
        ));
        m.spec = Some(self.spec.clone());
        m.foreign = self.foreign.clone();
        m.extra = if f.pre.is_some() { " admitted" } else { "" };
        m.claims.push(Claim {
            id,
            text: self.question(f),
            cert: Ok(Certificate { answer: Err(w.inputs.clone()), tables: Default::default(), nodes: 0, steps: 0 }),
            results: Some((w.blood, w.specification)),
            returned: vec![],
            broken: None,
        });
    }
}
