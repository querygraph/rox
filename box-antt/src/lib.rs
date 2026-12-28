//! Box for Blood. AnTT replay for selected definitions, independent of
//! the existing Box connector's reports of Blood's individual checks.
mod blood;
mod circuit;
mod lox;
mod model;
mod package;
mod report;
mod spec;
mod tools;
mod word;

use anyhow::{Context, Result, ensure};
use clap::{Parser, ValueEnum};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

/// Keep setup, compiler checks, AnTT and the VM witness on one compiler.
pub fn blood_program() -> PathBuf {
    ["BOX_BLOOD", "BLOOD"].into_iter().filter_map(std::env::var_os).find(|p| !p.is_empty()).map_or_else(|| "blood".into(), PathBuf::from)
}

#[derive(Copy, Clone, ValueEnum, PartialEq, Eq)]
enum Action {
    /// Extract the executable AnTT model and generate proof candidates.
    Model,
    /// Check the package with Blood, then replay each claim in both AnTT kernels.
    Check,
    /// Print a verdicts-1 report for rox work and rox compare.
    Verdicts,
    /// Like check, keeping the complete evidence in a new directory.
    Build,
    /// Recreate the evidence independently and compare each file.
    Verify,
}

#[derive(Parser)]
#[command(version, about = "Check contracts on selected Blood functions with AnTT")]
struct Options {
    #[arg(value_enum)]
    action: Action,
    /// The package directory containing package.blood.
    #[arg(default_value = ".")]
    package: PathBuf,
    /// Existing evidence directory, only for verify.
    evidence: Option<PathBuf>,
    /// Fully qualified function name, repeat to check several.
    #[arg(long, required = true, value_name = "NAME")]
    only: Vec<String>,
    /// Check equality with a companion AnTT specification.
    #[arg(long, value_name = "FILE")]
    spec: Option<PathBuf>,
    /// Use an authored AnTT proof of the extra equality instead of reflexivity.
    #[arg(long, value_name = "FILE")]
    proof: Option<PathBuf>,
    /// Extract one C++ function with Lox for the companion theorem.
    #[arg(long,value_name="SOURCE.cpp",requires_all=["spec","cpp_symbol"])]
    lox: Option<PathBuf>,
    /// Qualified C++ name to supply as boxproof.Cpp.
    #[arg(long, requires = "lox")]
    cpp_symbol: Option<String>,
    /// A new directory to hold the exact generated files.
    #[arg(long, value_name = "DIR")]
    out: Option<PathBuf>,
    /// Include source hashes, theorem names and verdicts in JSON.
    #[arg(long)]
    json: bool,
    /// Seconds per compiler or checker invocation.
    #[arg(long,default_value_t=120,value_parser=clap::value_parser!(u64).range(1..=3600))]
    timeout: u64,
}

fn compare(expected: &Path, current: &Path) -> Result<()> {
    let a = report::inventory(expected)?;
    let b = report::inventory(current)?;
    for key in b.keys().chain(a.keys()) {
        ensure!(a.get(key) == b.get(key), "evidence has changed or is stale: {key}");
    }
    Ok(())
}

fn execute(o: Options) -> Result<i32> {
    ensure!(o.action != Action::Build || o.out.is_some(), "build requires --out DIR");
    ensure!((o.action == Action::Verify) == o.evidence.is_some(), "verify takes a package and an evidence directory");
    ensure!(o.action != Action::Model || !o.json, "model emits AnTT text");
    ensure!(o.action != Action::Verify || o.out.is_none(), "verify never writes into the evidence");
    let staging = if let Some(target) = &o.out {
        ensure!(!target.try_exists()?, "--out must name a new directory");
        let parent = target.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        tempfile::tempdir_in(parent)?
    } else {
        tempfile::tempdir()?
    };
    let mut companion = spec::Companion::read(&o.spec, &o.proof)?;
    if let (Some(c), Some(source), Some(symbol)) = (&mut companion, &o.lox, &o.cpp_symbol) {
        c.foreign = Some(lox::Foreign::load(source, symbol, o.timeout)?);
    }
    let package = package::checked(&o.package, &o.only, o.timeout)?;
    let (status, text) = if o.action == Action::Model {
        (0, report::models(&package, staging.path(), companion.as_ref())?)
    } else {
        let r = report::check(&package, staging.path(), o.timeout, companion.as_ref())?;
        if let Some(evidence) = o.evidence {
            ensure!(r.status != 2, "could not reproduce all requested checks");
            compare(&evidence, staging.path())?;
        }
        let text = if o.action == Action::Verdicts {
            report::pretty(&r.verdicts)?
        } else if o.json {
            report::pretty(&r.full)?
        } else {
            let mut text = String::new();
            for row in r.verdicts.functions {
                text.push_str(&format!("{}:{}  {}  {}\n", row.file, row.line, row.function, row.verdict.word()));
                for q in row.asked {
                    text.push_str(&format!("  {}  {}\n", q.verdict.word(), q.text));
                }
                for why in row.why {
                    text.push_str(&format!("  {}: {}\n", why.cause, why.message));
                }
            }
            text
        };
        (r.status, text)
    };
    package.unchanged()?;
    if let Some(c) = companion {
        c.unchanged()?;
    }
    if let Some(out) = o.out {
        ensure!(!out.try_exists()?, "output directory appeared during checking");
        fs::rename(staging.path(), &out).context("saving Box output")?;
    }
    print!("{text}");
    Ok(status)
}

/// Also used by the host Box executable as a subcommand.
pub fn run(args: impl Iterator<Item = OsString>) -> i32 {
    let opts = match Options::try_parse_from(args) {
        Ok(o) => o,
        Err(e) => {
            let _ = e.print();
            return e.exit_code();
        }
    };
    match execute(opts) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("box-antt: {e:#}");
            2
        }
    }
}
