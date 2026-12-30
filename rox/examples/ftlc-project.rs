//! Run Lox's project requests on Intel macOS with the Linux FTLC from
//! the combined extension. Keep the ordinary runner and compiler beside
//! this executable. Lox owns the dependency record and checks the unit.
mod guest;
use guest::{Guest, docker, local_socket, output};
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

fn ftlc_guest() -> io::Result<Guest> {
    let socket = local_socket()?;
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
    Guest::start(
        socket,
        image,
        &[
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
        ],
    )
}

fn run() -> io::Result<ExitCode> {
    let home = env::current_exe()?.parent().unwrap().to_owned();
    let args = env::args().skip(1).collect::<Vec<_>>();
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    if let Some(probe) = probe(&words) {
        // Lox asks for the macros visible to an inline contract and for
        // FTLC's choice of overload. Its reader needs the original stderr.
        let files = match probe {
            Probe::Macros(source) => inputs(source.parent().ok_or_else(|| io::Error::other("expected a source path"))?, source)?,
            Probe::Overloads => BTreeMap::new(),
        };
        let guest = prepared(&home, files)?;
        let mut cmd = guest.exec("/", &["/tmp/ftlc"]);
        if matches!(probe, Probe::Overloads) {
            cmd.stdin(Stdio::inherit());
        }
        return Ok(ExitCode::from(cmd.args(&words).status()?.code().unwrap_or(2) as u8));
    }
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
    let guest = prepared(&home, files)?;
    let mut cmd = guest.exec("/", &["/tmp/ftlc"]);
    cmd.args(&words[..6]);
    if let Some(dest) = out {
        output(cmd.args(["-o", "/tmp/unit.o"]))?;
        let object = output(&mut guest.exec("/", &["cat", "/tmp/unit.o"]))?;
        if object.is_empty() {
            return Err(io::Error::other("FTLC produced an empty unit"));
        }
        OpenOptions::new().create_new(true).write(true).open(dest)?.write_all(&object)?;
    } else {
        io::stdout().write_all(&output(&mut cmd)?)?;
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Probe<'a> {
    Macros(&'a Path),
    Overloads,
}

fn probe<'a>(words: &[&'a str]) -> Option<Probe<'a>> {
    match words {
        ["-std=c++23", "-O3", "-dM", "-E", source] | ["-std=c++23", "-O3", "-dM", "-E", "-x", "c++", source] if Path::new(source).is_absolute() => {
            Some(Probe::Macros(Path::new(*source)))
        }
        ["-std=c++23", "-O3", "--all-warnings", "-Wdeprecated-declarations", "-fsyntax-only", "-x", "c++", "-"] => Some(Probe::Overloads),
        _ => None,
    }
}

fn prepared(home: &Path, files: BTreeMap<PathBuf, Vec<u8>>) -> io::Result<Guest> {
    let compiler = pinned(&home.join("ftlc-x64-linux"), COMPILER)?;
    let guest = ftlc_guest()?;
    let tool = (PathBuf::from("tmp/ftlc"), compiler, 0o755);
    let sources = files.into_iter().map(|(path, bytes)| (path.strip_prefix("/").unwrap().to_owned(), bytes, 0o444));
    guest.copy(std::iter::once(tool).chain(sources))?;
    Ok(guest)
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

    #[test]
    fn only_the_two_lox_contract_queries_are_forwarded() {
        let file = "/tmp/project/contract.cpp";
        let macros = ["-std=c++23", "-O3", "-dM", "-E", file];
        let warnings = ["-std=c++23", "-O3", "--all-warnings", "-Wdeprecated-declarations", "-fsyntax-only", "-x", "c++", "-"];
        assert_eq!(probe(&macros), Some(Probe::Macros(Path::new(file))));
        assert_eq!(probe(&["-std=c++23", "-O3", "-dM", "-E", "-x", "c++", file]), probe(&macros));
        assert_eq!(probe(&warnings), Some(Probe::Overloads));
        assert_eq!(probe(&["-std=c++23", "-O3", "-dM", "-E", "relative.cpp"]), None);
        for args in [macros.as_slice(), warnings.as_slice()] {
            let mut more = args.to_vec();
            more.extend(["-o", "/tmp/other"]);
            assert_eq!(probe(&more), None);
        }
    }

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
