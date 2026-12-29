//! Put the two extractors in the *same* proof. Keep both mathematical
//! word libraries, even where their names and definitions seem to agree.
//! The user's specification supplies the map between the two bit types.
use crate::Supplied;
use crate::tools::{find, run, sha, write};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, PartialEq, Eq)]
pub struct Foreign {
    source: PathBuf,
    pub symbol: String,
    pub name: String,
    word: String,
    code: String,
    record: String,
    /// What Lox takes for granted about the inputs, in its words.
    pub domain: Vec<String>,
    seconds: u64,
    supplied: Option<Supplied>,
}

/// Read what `lox model` wrote: its report, the name of the function, its words and its code.
fn extraction(record: &str, files: &[PathBuf], symbol: &str) -> Result<(Value, String, String, String)> {
    let report: Value = serde_json::from_str(record).context("reading the Lox model")?;
    let unit = &report["units"][0];
    let name = report["functions"][0]["name"].as_str().context("missing Lox function")?.to_string();
    ensure!(
        report["format"] == "lox-check-1"
            && report["status"] == "model"
            && report["units"].as_array().is_some_and(|u| u.len() == 1)
            && report["functions"].as_array().is_some_and(|fs| fs.len() == 1)
            && unit["selected"] == json!([symbol])
            && symbol.rsplit("::").next() == Some(&name)
            && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()),
        "unexpected selection from Lox"
    );
    let read = |path: &str| -> Result<String> {
        let mut named = files.iter().filter(|file| file.file_name() == Path::new(path).file_name());
        let (Some(file), None) = (named.next(), named.next()) else { bail!("expected one {path} with the Lox model") };
        let s = fs::read_to_string(file)?;
        ensure!(report["sha256"][path] == sha(&s), "Lox model digest mismatch in {path}");
        Ok(s)
    };
    let word = read("src/Word.antt")?;
    let code = read("src/Code.antt")?;
    ensure!(code.starts_with("from lox.Word use ") && code.contains(&format!("\nabbrev pub {name} : ")), "unexpected Lox code");
    Ok((report, name, word, code))
}

/// The assumptions behind the model. A Lox that doesn't write them has none to tell, but a list that Box can't read must not go unseen.
fn domain(report: &Value) -> Result<Vec<String>> {
    let mut all = vec![];
    for binding in report["units"][0]["bindings"].as_array().into_iter().flatten() {
        let Some(found) = binding.get("domain") else { continue };
        for one in found.as_array().context("the Lox model states its assumptions in an unknown form")? {
            all.push(format!("C++: {}", one.as_str().context("the Lox model states its assumptions in an unknown form")?));
        }
    }
    Ok(all)
}

impl Foreign {
    pub fn load(input: &Path, symbol: &str, seconds: u64) -> Result<Self> {
        let source = input.canonicalize()?;
        ensure!(source.is_file() && !symbol.is_empty(), "expected a C++ translation unit and a symbol");
        let binary = find(env::var_os("LOX").unwrap_or_else(|| "lox".into()))?;
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("extraction");
        let emitted = run(Command::new(&binary).arg("model").arg(&source).args(["--only", symbol, "--out"]).arg(&dir), seconds)?;
        let (mut report, name, word, code) =
            extraction(&fs::read_to_string(dir.join("report.json"))?, &["src/Word.antt", "src/Code.antt"].map(|file| dir.join(file)), symbol)?;
        ensure!(report["units"][0]["source"] == json!(source) && code == emitted, "unexpected selection from Lox");
        report["lox_sha256"] = json!(sha(fs::read(binary)?));
        report["source_sha256"] = json!(sha(fs::read(&source)?));
        let record = crate::report::pretty(&report)?;
        Ok(Self { source, symbol: symbol.to_owned(), name, word, code, record, domain: domain(&report)?, seconds, supplied: None })
    }

    /// Take a model that Lox made earlier. Whoever supplies it answers for the C++ inputs, and Box starts no Lox.
    pub fn supplied(model: &Supplied) -> Result<Self> {
        let record = fs::read_to_string(&model.report).context("reading the Lox model")?;
        let (report, name, word, code) = extraction(&record, &model.files, &model.symbol)?;
        ensure!(report["units"][0]["source"] == model.source, "the Lox model is of another source than the project declares");
        let source = PathBuf::from(&model.source);
        Ok(Self { source, symbol: model.symbol.clone(), name, word, code, record, domain: domain(&report)?, seconds: 0, supplied: Some(model.clone()) })
    }

    pub fn unchanged(&self) -> Result<()> {
        // Repeat preprocessing, including headers. A digest of the .cpp
        // file alone would miss a change to an inline method in a header.
        let now = match &self.supplied {
            Some(model) => Self::supplied(model)?,
            None => Self::load(&self.source, &self.symbol, self.seconds)?,
        };
        ensure!(*self == now, "Lox inputs or extraction changed during proof");
        Ok(())
    }

    pub fn digest(&self) -> String {
        sha(format!("{}:{}:{}", self.symbol, sha(&self.word), sha(&self.code)))
    }

    /// The C++ words and code as they stand in the proof project.
    pub fn modules(&self) -> (&str, String) {
        (&self.word, self.code.replacen("from lox.Word use ", "from boxproof.CppWord use ", 1))
    }

    pub fn emit(&self, dir: &Path) -> Result<()> {
        write(dir, "lox.json", &self.record)?;
        write(dir, "lox/Code.antt", &self.code)?;
        let (word, renamed) = self.modules();
        write(dir, "src/CppWord.antt", word)?;
        write(dir, "src/Cpp.antt", renamed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assumptions_of_the_model() {
        let with = |binding: Value| domain(&json!({"units": [{"bindings": [binding]}]}));
        assert!(with(json!({"symbol": "f", "inputs": []})).unwrap().is_empty());
        assert_eq!(with(json!({"domain": ["x is live"], "output_signed": false})).unwrap(), ["C++: x is live"]);
        for bad in [json!({"domain": "x is live"}), json!({"domain": [3]}), json!({"domain": null})] {
            assert!(with(bad).is_err());
        }
    }
}
