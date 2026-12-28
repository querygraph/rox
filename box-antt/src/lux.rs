//! Put the two extractors in the *same* proof. Keep both mathematical
//! word libraries, even where their names and definitions seem to agree.
//! The user's specification supplies the map between the two bit types.
use crate::tools::{find, run, sha, write};
use anyhow::{Context, Result, ensure};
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
    seconds: u64,
}

impl Foreign {
    pub fn load(input: &Path, symbol: &str, seconds: u64) -> Result<Self> {
        let source = input.canonicalize()?;
        ensure!(source.is_file() && !symbol.is_empty(), "expected a C++ translation unit and a symbol");
        let binary = find(&env::var("LUX").unwrap_or_else(|_| "lux".to_owned()))?;
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("extraction");
        let emitted = run(Command::new(&binary).arg("model").arg(&source).args(["--only", symbol, "--out"]).arg(&dir), seconds)?;
        let mut report: Value = serde_json::from_slice(&fs::read(dir.join("report.json"))?)?;
        let unit = &report["units"][0];
        let name = report["functions"][0]["name"].as_str().context("missing Lux function")?.to_string();
        ensure!(
            report["format"] == "lux-check-1"
                && report["status"] == "model"
                && report["units"].as_array().is_some_and(|u| u.len() == 1)
                && report["functions"].as_array().is_some_and(|fs| fs.len() == 1)
                && unit["selected"] == json!([symbol])
                && unit["source"] == json!(source)
                && symbol.rsplit("::").next() == Some(&name)
                && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric()),
            "unexpected selection from Lux"
        );
        let read = |path: &str| -> Result<String> {
            let s = fs::read_to_string(dir.join(path))?;
            ensure!(report["sha256"][path] == sha(&s), "Lux model digest mismatch in {path}");
            Ok(s)
        };
        let word = read("src/Word.antt")?;
        let code = read("src/Code.antt")?;
        ensure!(code == emitted && code.starts_with("from lux.Word use ") && code.contains(&format!("\nabbrev pub {name} : ")), "unexpected Lux code");
        report["lux_sha256"] = json!(sha(fs::read(binary)?));
        report["source_sha256"] = json!(sha(fs::read(&source)?));
        let record = crate::report::pretty(&report)?;
        Ok(Self { source, symbol: symbol.to_owned(), name, word, code, record, seconds })
    }

    pub fn unchanged(&self) -> Result<()> {
        // Repeat preprocessing, including headers. A digest of the .cpp
        // file alone would miss a change to an inline method in a header.
        ensure!(*self == Self::load(&self.source, &self.symbol, self.seconds)?, "Lux inputs or extraction changed during proof");
        Ok(())
    }

    pub fn digest(&self) -> String {
        sha(format!("{}:{}:{}", self.symbol, sha(&self.word), sha(&self.code)))
    }

    pub fn emit(&self, dir: &Path) -> Result<()> {
        write(dir, "lux.json", &self.record)?;
        write(dir, "lux/Code.antt", &self.code)?;
        write(dir, "src/CppWord.antt", &self.word)?;
        let renamed = self.code.replacen("from lux.Word use ", "from boxproof.CppWord use ", 1);
        write(dir, "src/Cpp.antt", renamed)
    }
}
