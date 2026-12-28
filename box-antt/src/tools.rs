//! Use a fresh store and a fresh proof project on each replay. Only the
//! generated project crosses the Docker boundary, never a source checkout.
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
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
pub fn find(executable: &str) -> Result<PathBuf> {
    let p = Path::new(executable);
    if p.components().count() > 1 {
        return Ok(p.canonicalize()?);
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .map(|d| d.join(p))
        .find(|file| file.is_file())
        .with_context(|| format!("{executable} missing on PATH"))?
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
        bail!("{app} exceeded {seconds} seconds")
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
    // The shared extension provides the same archive as Lux and Vox. Never replace a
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
// names passed to --show come from the generated theorem list.
const REPLAY: &str = r#"
set -eu
tar xf -
export ANTT_CACHE_DIR=/tmp/cache
sha256sum /antt/bin/antt /antt/bin/antt-core
/antt/bin/antt check -j 1 src
echo '===== Box kernel replay ====='
/antt/bin/antt-core --kernel both -j 1 "$@" cache
"#;

pub fn check_evidence(log: &str, claims: &[String]) -> Result<String> {
    let (prefix, core) = log.split_once("===== Box kernel replay =====\n").context("missing kernel replay")?;
    let mut start = prefix.lines();
    for (hash, binary) in TOOLS.iter().zip(["antt", "antt-core"]) {
        ensure!(start.next() == Some(format!("{hash}  /antt/bin/{binary}").as_str()), "AnTT binary identity mismatch");
    }
    let kernels: Vec<_> = core.lines().filter_map(|s| s.strip_prefix("kernel: ")).collect();
    ensure!(
        kernels == ["new", "proved"]
            && core.ends_with("\npassed\n")
            && core.matches("not checked: 0 files with statements alone, 0 second files").count() == 2
            && core.contains("native extensions enabled: none; items that took an answer from native code: 0"),
        "incomplete or untrusted kernel replay"
    );
    let lines: Vec<_> = core.lines().collect();
    ensure!(
        !claims.is_empty() && lines.iter().filter(|s| s.starts_with("\"boxproof.checked_") && s.contains("\" : ")).count() == claims.len(),
        "unexpected kernel theorem count"
    );
    for claim in claims {
        let signature = format!("\"boxproof.checked_{claim}\" : \"boxproof.Goals.Goal_{claim}\"");
        ensure!(
            lines
                .windows(2)
                .filter(|pair| pair[0] == signature
                    && pair[1].starts_with("-- it rests on ")
                    && pair[1].ends_with("; items that took an answer from native code: 0; axioms: none"))
                .count()
                == 1,
            "missing or untrusted theorem checked_{claim}"
        );
    }
    Ok(core.to_owned())
}

pub fn replay(dir: &Path, claims: &[String], seconds: u64) -> Result<String> {
    let id = image()?;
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
    fn replay_text() -> String {
        let modules = "\"cache\": 4 modules checked; not checked: 0 files with statements alone, 0 second files with the same items";
        format!(
            "{}  /antt/bin/antt\n{}  /antt/bin/antt-core\n===== Box kernel replay =====\nkernel: new\n{modules}\nkernel: proved\n{modules}\nnative extensions enabled: none; items that took an answer from native code: 0\n\"boxproof.checked_post_f\" : \"boxproof.Goals.Goal_post_f\"\n-- it rests on 4 other items; items that took an answer from native code: 0; axioms: none\npassed\n",
            TOOLS[0], TOOLS[1]
        )
    }

    #[test]
    fn only_an_exact_both_kernel_answer_counts() {
        let claims = vec!["post_f".to_owned()];
        let log = replay_text();
        assert!(check_evidence(&log, &claims).is_ok());
        for (old, new) in [
            (TOOLS[0], "unknown"),
            (TOOLS[1], "unknown"),
            ("kernel: new", ""),
            ("kernel: proved", "kernel: new"),
            ("not checked: 0 files", "not checked: 1 file"),
            ("0 second files", "1 second file"),
            ("native extensions enabled: none", "native extensions enabled: something"),
            ("items that took an answer from native code: 0", "items that took an answer from native code: 3"),
            ("axioms: none", "axioms: X"),
            ("Goal_post_f", "Goal_safe_f"),
            ("checked_post_f", "checked_counter_post_f"),
            ("passed\n", ""),
            ("passed\n", "passed\nand another log\n"),
        ] {
            assert!(log.contains(old));
            assert!(check_evidence(&log.replacen(old, new, 1), &claims).is_err(), "accepted {old} -> {new}");
        }
        assert!(check_evidence(&log, &[]).is_err());
        assert!(check_evidence(&log, &["post_f".into(), "post_g".into()]).is_err());
    }
}
