//! Box for Blood. AnTT replay for selected definitions, independent of
//! the existing Box connector's reports of Blood's individual checks.
mod blood;
mod circuit;
mod expr;
mod lox;
mod model;
mod package;
mod record;
mod report;
mod requires;
mod spec;
mod tools;
mod witness;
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

/// A specification for one function, with its proof and the model that Lox made of a C++ function.
pub struct Beside {
    pub spec: PathBuf,
    pub proof: Option<PathBuf>,
    pub model: Option<Supplied>,
}

/// A model that Lox made earlier, with its report as Lox wrote it.
#[derive(Clone, PartialEq, Eq)]
pub struct Supplied {
    pub report: PathBuf,
    /// The files that the report names, wherever they lie now. Each is known by its file name and has the digest in the report.
    pub files: Vec<PathBuf>,
    pub symbol: String,
    /// The C++ file that the project declares. The model has to name the same one.
    pub source: String,
}

pub use model::RETURNING;

/// One function to prove for another part of Box. This starts no Lox.
pub struct Job<'a> {
    pub package: &'a Path,
    pub name: &'a str,
    pub beside: Option<Beside>,
    /// Also ask whether the clause holds if the function returns.
    pub returning: bool,
    /// A new folder for the evidence.
    pub out: &'a Path,
    pub timeout: u64,
}

/// Definitions nest, and so do the calls that read them. This is only reserved, not used.
const STACK: usize = 1 << 30;

fn roomy<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, work)?;
        thread.join().map_err(|_| anyhow::anyhow!("Box stopped with an error of its own"))?
    })
}

/// Prove one function and keep the evidence. An answer can be negative. An error means that there is none.
pub fn prove(job: Job) -> Result<serde_json::Value, String> {
    let work = || -> Result<serde_json::Value> {
        ensure!(!job.out.try_exists()?, "the evidence needs a new folder");
        fs::create_dir_all(job.out)?;
        let mut companion = None;
        if let Some(beside) = &job.beside {
            companion = spec::Companion::read(&Some(beside.spec.clone()), &beside.proof)?;
            if let (Some(c), Some(model)) = (&mut companion, &beside.model) {
                c.foreign = Some(lox::Foreign::supplied(model)?);
            }
        }
        let package = package::checked(job.package, &[job.name.to_owned()], job.timeout, true, None)?;
        let report = report::check(&package, job.out, job.timeout, companion.as_ref(), job.returning, None)?;
        package.unchanged()?;
        if let Some(c) = companion {
            c.unchanged()?;
        }
        Ok(report.full)
    };
    roomy(work).map_err(|error| format!("{error:#}"))
}

/// The program of Blood that every part of Box runs.
pub fn blood_path() -> Result<PathBuf, String> {
    tools::find(blood_program()).map_err(|error| format!("{error:#}"))
}

/// The digests of `antt` and `antt-core`, which each run compares with the programs in the container.
pub const KERNEL_DIGESTS: [&str; 2] = tools::TOOLS;

/// The digest of each file in a folder of evidence.
pub fn inventory(folder: &Path) -> Result<std::collections::BTreeMap<String, String>, String> {
    report::inventory(folder).map_err(|error| format!("{error:#}"))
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
    /// Say which functions of the package Box can read, and what stops it at the others. No kernel runs.
    Coverage,
    /// Propose a `requires` for each function that has a proof only with one. No kernel runs.
    Requires,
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
    #[arg(long, value_name = "NAME")]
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
    /// On build or verify, write lineage and timings outside the replay evidence.
    #[arg(long, value_name = "NEW_DIR")]
    record: Option<PathBuf>,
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
    ensure!(!o.only.is_empty() || matches!(o.action, Action::Coverage | Action::Requires), "select one or more functions with --only");
    ensure!(o.action != Action::Build || o.out.is_some(), "build requires --out DIR");
    ensure!((o.action == Action::Verify) == o.evidence.is_some(), "verify takes a package and an evidence directory");
    ensure!(o.action != Action::Model || !o.json, "model emits AnTT text");
    ensure!(o.action != Action::Verify || o.out.is_none(), "verify never writes into the evidence");
    let mut record = if let Some(path) = &o.record {
        ensure!(matches!(o.action, Action::Build | Action::Verify), "--record requires build or verify");
        let evidence = o.out.as_ref().or(o.evidence.as_ref()).context("missing evidence path")?;
        Some(record::Recorder::start(path, evidence)?)
    } else {
        None
    };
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
    let package = package::checked(&o.package, &o.only, o.timeout, !matches!(o.action, Action::Coverage | Action::Requires), record.as_mut())?;
    if matches!(o.action, Action::Coverage | Action::Requires) {
        ensure!(o.out.is_none() && o.spec.is_none(), "this takes no --out or --spec");
        let text = if o.action == Action::Coverage { report::coverage(&package, o.json)? } else { requires::report(&package, o.json)? };
        package.unchanged()?;
        print!("{text}");
        return Ok(0);
    }
    if let Some(record) = &mut record {
        record.mark("read_and_model", None);
    }
    let (status, text, report) = if o.action == Action::Model {
        (0, report::models(&package, staging.path(), companion.as_ref())?, None)
    } else {
        let r = report::check(&package, staging.path(), o.timeout, companion.as_ref(), false, record.as_mut())?;
        if let Some(record) = &mut record {
            record.mark("inventory", None);
        }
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
            for row in &r.verdicts.functions {
                text.push_str(&format!("{}:{}  {}  {}\n", row.file, row.line, row.function, row.verdict.word()));
                for q in &row.asked {
                    text.push_str(&format!("  {}  {}\n", q.verdict.word(), q.text));
                }
                for why in &row.why {
                    text.push_str(&format!("  {}: {}\n", why.cause, why.message));
                }
            }
            text
        };
        (r.status, text, Some(r))
    };
    package.unchanged()?;
    if let Some(c) = companion {
        c.unchanged()?;
    }
    if let Some(out) = &o.out {
        ensure!(!out.try_exists()?, "output directory appeared during checking");
        fs::rename(staging.path(), out).context("saving Box output")?;
    }
    if let (Some(record), Some(report)) = (record, report) {
        record.save(&package, o.out.as_deref().unwrap_or(staging.path()), &report, o.action == Action::Verify, o.timeout)?;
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
    match roomy(|| execute(opts)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("box-antt: {e:#}");
            2
        }
    }
}
