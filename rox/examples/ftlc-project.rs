//! Run Lox's project requests on Intel macOS with the Linux FTLC from
//! the combined extension. Keep the ordinary runner and compiler beside
//! this executable. Lox owns the dependency record and checks the unit.
use regex::Regex;
use rox::rules::sha256;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const RUNNER: &[u8] = include_bytes!("../../editors/continuous/ftlc-intel.sh");
const COMPILER: &str = "7244508f1d3121e284c6c90a952976ba20c1e3168bf7337dc977af154bb9aa7c";
const LAYER: &str = "sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f";

fn pinned(path: &Path, digest: &str) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if sha256(&bytes) != digest {
        return Err(io::Error::other(format!("unexpected FTLC input at {}", path.display())));
    }
    Ok(bytes)
}

fn regular(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && path.canonicalize()? == path => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        _ => Err(io::Error::other(format!("expected a regular file at {}", path.display()))),
    }
}

// Copy only the translation unit and the transitive quoted includes.
// Preserve the absolute names FTLC writes into its unit and dependency list.
fn inputs(root: &Path, source: &Path) -> io::Result<BTreeMap<PathBuf, Vec<u8>>> {
    if !root.is_dir()
        || root.canonicalize()? != root
        || !source.starts_with(root)
        || !["/private", "/Users", "/Volumes", "/tmp"].iter().any(|d| root.starts_with(d) && root != Path::new(d))
    {
        return Err(io::Error::other("expected an absolute project folder and a source inside it"));
    }
    let quoted = Regex::new(r#"^\s*#\s*include\s*"([^"]+)"\s*(?://.*)?$"#).unwrap();
    let mut files = BTreeMap::new();
    let mut todo = BTreeSet::from([source.to_owned()]);
    while let Some(path) = todo.pop_first() {
        if files.contains_key(&path) {
            continue;
        }
        if files.len() >= 1024 || !regular(&path)? {
            return Err(io::Error::other("too many or missing local headers"));
        }
        let text = fs::read_to_string(&path)?;
        for line in text.replace("\\\r\n", "").replace("\\\n", "").lines() {
            let Some(directive) = line.trim_start().strip_prefix('#').map(str::trim_start) else { continue };
            if !directive.starts_with("include") && !directive.starts_with("import") {
                continue;
            }
            let header = quoted.captures(line).ok_or_else(|| io::Error::other("expected a quoted project header"))?;
            let name = Path::new(&header[1]);
            if !name.components().all(|p| matches!(p, Component::Normal(_))) {
                return Err(io::Error::other("expected a project-relative header"));
            }
            for dir in [path.parent().unwrap(), root] {
                let candidate = dir.join(name);
                if regular(&candidate)? {
                    todo.insert(candidate);
                    break;
                }
            }
        }
        files.insert(path, text.into_bytes());
    }
    Ok(files)
}

fn output(cmd: &mut Command) -> io::Result<Vec<u8>> {
    let done = cmd.stderr(Stdio::inherit()).output()?;
    if !done.status.success() {
        return Err(io::Error::other(format!("{cmd:?} ended with {}", done.status)));
    }
    Ok(done.stdout)
}

fn docker(socket: &str) -> Command {
    let mut cmd = Command::new("docker");
    cmd.env_remove("DOCKER_CONTEXT").args(["--host", socket]);
    cmd
}

struct Guest {
    socket: String,
    id: String,
}

impl Drop for Guest {
    fn drop(&mut self) {
        let _ = docker(&self.socket).args(["rm", "-f", &self.id]).output();
    }
}

impl Guest {
    fn start() -> io::Result<Self> {
        let socket = match env::var("DOCKER_HOST") {
            Ok(s) => s,
            Err(_) => String::from_utf8_lossy(&output(Command::new("docker").args(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"]))?)
                .trim()
                .to_owned(),
        };
        if !socket.starts_with("unix:///") {
            return Err(io::Error::other("select a local Docker socket"));
        }
        let inspect = output(docker(&socket).args([
            "image",
            "inspect",
            "--format",
            r#"{{.Id}} {{.Os}} {{.Architecture}} {{join .RootFS.Layers ","}}"#,
            "vox-antt:3dd03629a8f8903a0cfb",
        ]))?;
        let info = String::from_utf8_lossy(&inspect);
        let Some((image, rest)) = info.trim().split_once(' ') else { return Err(io::Error::other("missing checker image")) };
        if !image.starts_with("sha256:") || rest != format!("linux amd64 {LAYER}") {
            return Err(io::Error::other("unexpected checker image"));
        }
        // The time limit also disposes of the guest if the request is canceled.
        let id = output(docker(&socket).args([
            "run",
            "-d",
            "--rm",
            "--init",
            "--pull=never",
            "--platform=linux/amd64",
            "--network=none",
            "--read-only",
            "--cap-drop=ALL",
            "--security-opt=no-new-privileges",
            "--user=10001:10001",
            "--cpus=1",
            "--memory=2g",
            "--pids-limit=64",
            "--tmpfs",
            "/tmp:rw,exec,nosuid,nodev,mode=1777,size=384m",
            "--tmpfs",
            "/private:rw,nosuid,nodev,mode=1777,size=128m",
            "--tmpfs",
            "/Users:rw,nosuid,nodev,mode=1777,size=128m",
            "--tmpfs",
            "/Volumes:rw,nosuid,nodev,mode=1777,size=128m",
            "--workdir",
            "/",
            "--entrypoint",
            "/bin/sleep",
            image,
            "120",
        ]))?;
        let id = String::from_utf8_lossy(&id).trim().to_owned();
        if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::other("no container id"));
        }
        Ok(Self { socket, id })
    }

    fn exec(&self, args: &[&str]) -> Command {
        let mut cmd = docker(&self.socket);
        cmd.args(["exec", "-i", &self.id]).args(args);
        cmd
    }

    fn copy(&self, compiler: &[u8], files: BTreeMap<PathBuf, Vec<u8>>) -> io::Result<()> {
        let mut child = self.exec(&["tar", "xf", "-"]).stdin(Stdio::piped()).spawn()?;
        let sent = (|| {
            let mut tar = tar::Builder::new(child.stdin.take().unwrap());
            let mut add = |name: &Path, bytes: &[u8], mode| {
                let mut h = tar::Header::new_gnu();
                h.set_size(bytes.len() as u64);
                h.set_mode(mode);
                tar.append_data(&mut h, name, bytes)
            };
            add(Path::new("tmp/ftlc"), compiler, 0o755)?;
            for (path, bytes) in files {
                add(path.strip_prefix("/").unwrap(), &bytes, 0o444)?;
            }
            tar.finish()
        })();
        let finished = child.wait()?;
        sent?;
        if !finished.success() {
            return Err(io::Error::other("could not copy the project inputs"));
        }
        Ok(())
    }
}

fn run() -> io::Result<ExitCode> {
    let home = env::current_exe()?.parent().unwrap().to_owned();
    let args = env::args().skip(1).collect::<Vec<_>>();
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    if !words.contains(&"-I") {
        let runner = home.join("ftlc");
        pinned(&runner, &sha256(RUNNER))?;
        return Ok(ExitCode::from(Command::new(runner).args(args).status()?.code().unwrap_or(2) as u8));
    }
    let ["-std=c++23", "-O3", mode, "-I", root, source, rest @ ..] = words.as_slice() else { return Err(io::Error::other("unexpected project command")) };
    let out = match (*mode, rest) {
        ("-E", []) => None,
        ("-c", ["-o", out]) if Path::new(out).is_absolute() => Some(*out),
        _ => return Err(io::Error::other("expected -E or -c and an absolute output")),
    };
    let files = inputs(Path::new(root), Path::new(source))?;
    let compiler = pinned(&home.join("ftlc-x64-linux"), COMPILER)?;
    let guest = Guest::start()?;
    guest.copy(&compiler, files)?;
    let mut cmd = guest.exec(&["/tmp/ftlc"]);
    cmd.args(&words[..6]);
    if let Some(dest) = out {
        output(cmd.args(["-o", "/tmp/unit.o"]))?;
        let object = output(&mut guest.exec(&["cat", "/tmp/unit.o"]))?;
        if object.is_empty() {
            return Err(io::Error::other("FTLC produced an empty unit"));
        }
        OpenOptions::new().create_new(true).write(true).open(dest)?.write_all(&object)?;
    } else {
        io::stdout().write_all(&output(&mut cmd)?)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    run().unwrap_or_else(|error| {
        eprintln!("Lox FTLC: {error}");
        ExitCode::from(2)
    })
}

#[cfg(all(unix, test))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Project(PathBuf);

    impl Project {
        fn new() -> Self {
            let root = Path::new("/tmp").canonicalize().unwrap().join(format!("Rox FTLC {}", rox::rattle::unique()));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("bridge")).unwrap();
            Self(root)
        }
    }

    impl Drop for Project {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn quoted_headers_search_the_source_folder_before_the_root() {
        let Project(ref root) = Project::new();
        let file = root.join("bridge/under.cpp");
        fs::write(&file, "#include \"packing.hpp\"\n").unwrap();
        fs::write(root.join("unused.hpp"), "").unwrap();
        fs::write(root.join("packing.hpp"), "#include \"bits.hpp\"\n").unwrap();
        fs::write(root.join("bits.hpp"), "#include \"packing.hpp\"\n").unwrap();
        let from_root = inputs(root, &file).unwrap();
        assert_eq!(from_root.len(), 3);
        assert!(from_root.contains_key(&root.join("bits.hpp")));
        let local = root.join("bridge/packing.hpp");
        fs::write(&local, "// local\n").unwrap();
        let nearby = inputs(root, &file).unwrap();
        assert_eq!(nearby.len(), 2);
        assert!(nearby.contains_key(&local));
        assert!(!nearby.contains_key(&root.join("packing.hpp")));
    }

    #[test]
    fn refuse_system_headers_aliases_and_files_outside_the_project() {
        let Project(ref root) = Project::new();
        let file = root.join("bridge/under.cpp");
        fs::write(root.join("original.hpp"), "").unwrap();
        symlink("original.hpp", root.join("link.hpp")).unwrap();
        for header in ["<utility>", "NAME", "\"/elsewhere.hpp\"", "\"../original.hpp\"", "\"link.hpp\""] {
            fs::write(&file, format!("#include {header}\n")).unwrap();
            assert!(inputs(root, &file).is_err(), "{header}");
        }
        assert!(inputs(&root.join("bridge"), &root.join("original.hpp")).is_err());
    }
}
