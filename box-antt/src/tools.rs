//! Use a fresh store and a fresh proof project on each replay. Only the
//! generated project crosses the Docker boundary, never a source checkout.
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    env,
    fs::{self, File},
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};
use wait_timeout::ChildExt;

pub const LAYER: &str = "sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f";
pub const TOOLS: [&str; 2] =
    ["61008ed2c260628a2a73fdce1643d9cdcaeb02d94f9e0acd66c128da80c577f8", "388fc89b22a125f72d275cb5bb737d1a2d8ff206ea02c2fe69ac8119aa8a3be7"];
const IMAGE: &str = "vox-antt:3dd03629a8f8903a0cfb";
const ARCHIVE: &str = "9eed10cb494f9a5b7b0c7551765ea4f341ee1efc4f582ee9faee5582cc852dc3";

pub fn sha(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes.as_ref()))
}
pub fn find(executable: impl AsRef<Path>) -> Result<PathBuf> {
    let p = executable.as_ref();
    if p.components().count() > 1 {
        return Ok(p.canonicalize()?);
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(p))
        .find(|file| file.is_file())
        .with_context(|| format!("{} missing on PATH", p.display()))?
        .canonicalize()
        .map_err(Into::into)
}

fn read_log(mut f: File, limit: u64) -> Result<String> {
    ensure!(f.metadata()?.len() <= limit, "tool output exceeds {} MiB", limit >> 20);
    f.rewind()?;
    let mut log = String::new();
    f.take(limit).read_to_string(&mut log)?;
    Ok(log)
}

/// A program was stopped because its time was up. That says nothing about what it was asked.
#[derive(Debug)]
pub struct Late {
    app: String,
    seconds: u64,
}

impl std::fmt::Display for Late {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Self { app, seconds } = self;
        write!(
            f,
            "{app} had not finished after {seconds} seconds and was stopped, so nothing is said about this claim. Try again when the computer is less busy"
        )?;
        // The option takes at most an hour.
        if *seconds < 3600 { write!(f, ", or allow more time with --timeout {}", (seconds * 5).min(3600)) } else { Ok(()) }
    }
}

impl std::error::Error for Late {}

pub fn run(cmd: &mut Command, seconds: u64) -> Result<String> {
    let stdout = tempfile::tempfile()?;
    let stderr = tempfile::tempfile()?;
    let app = cmd.get_program().to_string_lossy().into_owned();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut ch = cmd.stdout(stdout.try_clone()?).stderr(stderr.try_clone()?).spawn().with_context(|| format!("starting {app}"))?;
    let Some(status) = ch.wait_timeout(Duration::from_secs(seconds))? else {
        #[cfg(unix)]
        let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", ch.id())]).status();
        let _ = ch.kill();
        let _ = ch.wait();
        bail!(Late { app, seconds })
    };
    let out = read_log(stdout, 64 << 20)?;
    if !status.success() {
        let mut err = read_log(stderr, 8 << 20)?;
        if !out.is_empty() {
            err.push('\n');
            err.push_str(&out);
        }
        bail!("{app} {status}\n{}", err.chars().take(4000).collect::<String>())
    }
    Ok(out)
}

fn docker() -> Result<Command> {
    let socket = match env::var("DOCKER_HOST") {
        Ok(s) => s,
        Err(_) => run(Command::new("docker").args(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"]), 10)?.trim().to_owned(),
    };
    ensure!(socket.starts_with("unix:///"), "select a local Docker socket");
    let mut cmd = Command::new("docker");
    cmd.env_remove("DOCKER_CONTEXT").arg("--host").arg(socket);
    Ok(cmd)
}

fn image() -> Result<String> {
    let image = env::var("BOX_ANTT_IMAGE").unwrap_or_else(|_| IMAGE.to_owned());
    let inspect = || run(docker()?.args(["image", "inspect", "--", &image]), 15);
    let mut found = inspect();
    // The shared extension provides the same archive as Lox and Vox. Never replace a
    // local tag, load an unverified archive, pull an image, or ignore a tag override.
    if found.is_err()
        && image == IMAGE
        && let Some(archive) = env::var_os("BOX_ANTT_ARCHIVE")
    {
        let tags = run(docker()?.args(["image", "ls", "--quiet", "--no-trunc", IMAGE]), 15)?;
        if tags.trim().is_empty() {
            let mut data = File::open(archive).context("opening the Vox AnTT archive")?;
            ensure!(data.metadata()?.len() <= 64 << 20, "unexpected AnTT archive size");
            let mut bytes = Vec::new();
            data.read_to_end(&mut bytes)?;
            ensure!(sha(&bytes) == ARCHIVE, "unexpected AnTT archive digest");
            let mut verified = tempfile::tempfile()?;
            std::io::Write::write_all(&mut verified, &bytes)?;
            verified.rewind()?;
            run(docker()?.args(["image", "load", "--quiet"]).stdin(Stdio::from(verified)), 120)?;
            found = inspect();
        }
    }
    let result = found.with_context(|| format!("load the pinned Vox AnTT image {image} locally"))?;
    let value: Value = serde_json::from_str(&result)?;
    let v = &value[0];
    let id = v["Id"].as_str().context("expected image id")?;
    let cfg = &v["Config"];
    let empty = |v: &Value| v.is_null() || v.as_array().is_some_and(Vec::is_empty) || v.as_object().is_some_and(|m| m.is_empty());
    ensure!(
        id.strip_prefix("sha256:").is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            && v["RootFS"]["Layers"] == serde_json::json!([LAYER])
            && v["Architecture"] == "amd64"
            && v["Os"] == "linux"
            && cfg["Env"] == serde_json::json!(["PATH=/antt/bin:/bin", "HOME=/tmp"])
            && empty(&cfg["Volumes"])
            && empty(&cfg["Entrypoint"]),
        "unexpected portable Vox AnTT image"
    );
    Ok(id.to_owned())
}

// No caller-controlled shell substitutions. The cache starts empty, and the
// names passed to --show come from the generated theorem list. AnTT refuses
// a wrong proof with 1. Status 3 means that a kernel refused what AnTT took,
// so the tools disagree and nobody has an answer.
const REPLAY: &str = r#"
set -eu
tar xf -
export ANTT_CACHE_DIR=/tmp/cache
sha256sum /antt/bin/antt /antt/bin/antt-core
/antt/bin/antt check -j 1 src
echo '===== Box kernel replay ====='
/antt/bin/antt-core --kernel both -j 1 "$@" cache || exit 3
"#;

pub fn check_evidence(log: &str, claims: &[String]) -> Result<String> {
    let (prefix, core) = log.split_once("===== Box kernel replay =====\n").context("missing kernel replay")?;
    let mut start = prefix.lines();
    for (hash, binary) in TOOLS.iter().zip(["antt", "antt-core"]) {
        ensure!(start.next() == Some(format!("{hash}  /antt/bin/{binary}").as_str()), "AnTT binary identity mismatch");
    }
    // Parse the two ordered summaries separately. Two clean lines from one
    // kernel cannot stand in for a missing or incomplete second check.
    let summary = Regex::new(concat!(
        r#"^"cache": ([1-9][0-9]*) modules checked; (?:left for last: [1-9][0-9]* large proofs?; )?"#,
        r#"not checked: 0 files with statements alone, 0 second files with the same items"#,
        r#"(?:; not read: 1 other file, the folder "cache/records")?$"#
    ))?;
    let mut lines = core.strip_suffix("\npassed\n").context("kernel replay did not pass")?.lines();
    let mut modules = None;
    for kernel in ["kernel: new", "kernel: proved"] {
        ensure!(lines.next() == Some(kernel), "expected {kernel}");
        let counts = lines.next().and_then(|s| summary.captures(s)).with_context(|| format!("incomplete check by {kernel}"))?;
        let count = counts[1].parse::<u64>()?;
        ensure!(*modules.get_or_insert(count) == count, "kernels checked different module counts");
    }
    let items = Regex::new(r"^checked: [1-9][0-9]* items$")?;
    ensure!(lines.next().is_some_and(|s| items.is_match(s)), "missing checked items");
    ensure!(lines.next() == Some("native extensions enabled: none; items that took an answer from native code: 0"), "unexpected native answers");

    let trust = Regex::new(r"^-- it rests on [0-9]+ other items?; items that took an answer from native code: 0; axioms: none$")?;
    let reserved = Regex::new(
        r#"^\s*(?:kernel:|checked:|"cache":|"boxproof\.checked_|-- it rests on|===== Box kernel replay|passed|failed)|not checked:|native extensions enabled:|from native code:|axioms:"#,
    )?;
    let mut pending: BTreeSet<_> = claims.iter().map(|id| format!("\"boxproof.checked_{id}\" : \"boxproof.Goals.Goal_{id}\"")).collect();
    ensure!(pending.len() == claims.len(), "duplicate requested theorem");
    let (mut reported, mut proved) = (0, 0);
    while let Some(line) = lines.next() {
        if line.starts_with("\"boxproof.checked_") {
            reported += 1;
            ensure!(pending.remove(line), "unexpected, duplicate or mistyped theorem: {line}");
            if lines.next().is_some_and(|s| trust.is_match(s)) {
                proved += 1;
            }
        } else {
            ensure!(!reserved.is_match(line), "unexpected kernel report line: {line}");
        }
    }
    ensure!(rats_script::complete(claims.len() as u64, reported, proved), "incomplete or untrusted theorem set");
    Ok(core.to_owned())
}

pub fn replay(dir: &Path, claims: &[String], seconds: u64, image_used: &mut Option<String>) -> Result<String> {
    let id = image()?;
    *image_used = Some(id.clone());
    let mut files = tar::Builder::new(tempfile::tempfile()?);
    files.append_path_with_name(dir.join("antt-project.json"), "antt-project.json")?;
    files.append_dir_all("src", dir.join("src"))?;
    let mut input = files.into_inner()?;
    input.rewind()?;
    let control = tempfile::tempdir()?;
    let cid = control.path().join("container");
    let mut cmd = docker()?;
    cmd.args(["run", "--rm", "-i", "--cidfile"]).arg(&cid).args([
        "--platform",
        "linux/amd64",
        "--pull=never",
        "--user",
        "10001:10001",
        "--init",
        "--network",
        "none",
        "--read-only",
        "--security-opt",
        "no-new-privileges",
        "--cap-drop",
        "ALL",
        "--cpus",
        "2",
        "--tmpfs",
        "/tmp:rw,nosuid,nodev,mode=1777,size=512m",
        "--workdir",
        "/tmp",
        &id,
        "sh",
        "-c",
        REPLAY,
        "box-antt",
    ]);
    for id in claims {
        cmd.arg("--show").arg(format!("boxproof.checked_{id}"));
    }
    let result = run(cmd.stdin(Stdio::from(input)), seconds);
    if result.is_err()
        && let Ok(name) = fs::read_to_string(cid)
        && name.len() == 64
        && name.bytes().all(|b| b.is_ascii_hexdigit())
        && let Ok(mut stop) = docker()
    {
        let _ = run(stop.args(["rm", "-f", &name]), 10);
    }
    check_evidence(&result?, claims)
}

pub fn write(dir: &Path, file: &str, bytes: impl AsRef<[u8]>) -> Result<()> {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().context("no parent")?)?;
    fs::write(path, bytes)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_out_of_time_says_nothing() {
        let e = run(Command::new("sleep").arg("20"), 1).context("checking").unwrap_err();
        assert!(e.is::<Late>());
        let text = format!("{e:#}");
        assert!(text.contains("sleep had not finished after 1 seconds") && text.contains("nothing is said about this claim"), "{text}");
        assert!(text.ends_with("--timeout 5"), "{text}");
        let most = Late { app: "docker".into(), seconds: 3600 }.to_string();
        assert!(most.ends_with("less busy"), "{most}");
        assert!(Late { app: "docker".into(), seconds: 900 }.to_string().ends_with("--timeout 3600"));
        assert!(!run(&mut Command::new("false"), 5).unwrap_err().is::<Late>());
    }

    #[test]
    fn only_an_exact_both_kernel_answer_counts() {
        // Run the same log mutations in the VS Code reader.
        #[derive(serde::Deserialize)]
        struct Cases {
            claims: Vec<String>,
            lines: Vec<String>,
            reject: Vec<[String; 2]>,
        }
        let Cases { claims, mut lines, reject } = serde_json::from_str(include_str!("../tests/reports/kernel-cases.json")).unwrap();
        let prefix = format!("{}  /antt/bin/antt\n{}  /antt/bin/antt-core\n===== Box kernel replay =====\n", TOOLS[0], TOOLS[1]);
        let log = format!("{prefix}{}\n", lines.join("\n"));
        check_evidence(&log, &claims).unwrap();
        for [old, new] in reject {
            assert!(log.contains(&old));
            assert!(check_evidence(&log.replacen(&old, &new, 1), &claims).is_err(), "accepted {old} -> {new}");
        }
        for hash in TOOLS {
            assert!(check_evidence(&log.replacen(hash, "unknown", 1), &claims).is_err());
        }
        assert!(check_evidence(&log, &[]).is_err());
        assert!(check_evidence(&log, &claims[..1]).is_err());
        assert!(check_evidence(&log, &[claims[0].clone(), claims[0].clone()]).is_err());
        let duplicate = log.replace("post_pair", "safe_pair");
        assert!(check_evidence(&duplicate, &claims).is_err());
        // Two clean summaries, both belonging to the first kernel.
        lines.swap(2, 3);
        assert!(check_evidence(&format!("{prefix}{}\n", lines.join("\n")), &claims).is_err());
    }
}
