//! Extend the prepared Intel Blood 0.0.25 launcher with Box's inventory
//! and caller queries. Run everything else through the original launcher.
mod guest;

use guest::{Guest, local_socket, output};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::{env, fs, io};

const ORIGINAL: &[u8] = include_bytes!("../../box/dev/linux-blood.sh");
const ROOT: &str = "/tmp/box/project";

fn query(args: &[&str]) -> bool {
    match args {
        ["--db", _, "--json", "map", ".", "--kind=fn", "--names", "--all"] => true,
        ["--db", _, "--json", "show", "--callers", "--kind=all", symbol] => {
            symbol.split('.').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        }
        _ => false,
    }
}

fn inputs(root: &Path) -> io::Result<BTreeMap<PathBuf, Vec<u8>>> {
    fn visit(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                visit(root, &path, files)?;
            } else if path.extension().is_some_and(|ext| ext == "blood") {
                if !kind.is_file() {
                    return Err(io::Error::other("expected a regular Blood source"));
                }
                files.insert(path.strip_prefix(root).unwrap().to_owned(), fs::read(&path)?);
            }
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    visit(root, root, &mut files)?;
    if !files.contains_key(Path::new("package.blood")) {
        return Err(io::Error::other("expected a saved package.blood"));
    }
    Ok(files)
}

fn verify(program: &Path, image: &str) -> io::Result<PathBuf> {
    let home = program.parent().ok_or_else(|| io::Error::other("missing launcher directory"))?;
    let launcher = home.join("box-blood");
    // Box measures the sidecar of BOX_BLOOD. The underlying launcher
    // reads its own. Both must match the digest pinned at build time.
    let mut sidecar = program.as_os_str().to_owned();
    sidecar.push(".image");
    if fs::read(&launcher)? != ORIGINAL || fs::read_to_string(home.join("box-blood.image"))?.trim() != image || fs::read_to_string(sidecar)?.trim() != image {
        return Err(io::Error::other("unexpected Blood launcher or image"));
    }
    Ok(launcher)
}

fn run() -> io::Result<ExitCode> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let words = args.iter().map(String::as_str).collect::<Vec<_>>();
    // Include the chosen image in the executable measured by Rat. A
    // different local installation needs a new build and fresh evidence.
    let image = option_env!("ROX_BLOOD_IMAGE").ok_or_else(|| io::Error::other("build with ROX_BLOOD_IMAGE set to the prepared image digest"))?;
    let launcher = verify(&env::current_exe()?, image)?;
    let socket = local_socket()?;
    if !query(&words) {
        if words.first() == Some(&"prepare") {
            return Err(io::Error::other("prepare Blood separately"));
        }
        let status = Command::new(launcher).env_remove("DOCKER_CONTEXT").env("DOCKER_HOST", socket).args(args).status()?;
        return Ok(ExitCode::from(status.code().unwrap_or(2) as u8));
    }
    let files = inputs(&env::current_dir()?)?;
    let guest = Guest::start(
        socket,
        image,
        &[
            "--memory=3g",
            "--pids-limit=160",
            "--tmpfs",
            "/tmp:rw,exec,size=2600m,nosuid,nodev,mode=1777",
            "-e",
            "HOME=/tmp/box",
            "-e",
            "BLOOD_NO_VERDICT_CACHE=1",
            "-e",
            "BLOOD_CALLS=off",
            "-e",
            "BLOOD_THREADS=1",
            "-e",
            "BLOOD_JOBS=1",
            "-e",
            "PATH=/opt/blood:/usr/local/bin:/usr/bin:/bin",
        ],
    )?;
    output(&mut guest.exec("/", &["mkdir", "-p", ROOT, "/tmp/box/.blood/toolchains", "/tmp/box/.blood/bin", "/tmp/box/store"]))?;
    output(&mut guest.exec("/", &["ln", "-s", "/opt/blood", "/tmp/box/.blood/toolchains/v0.0.25"]))?;
    output(&mut guest.exec("/", &["ln", "-s", "/opt/blood/blood", "/tmp/box/.blood/bin/blood"]))?;
    let folder = Path::new(ROOT).strip_prefix("/").unwrap();
    guest.copy(files.into_iter().map(|(path, bytes)| (folder.join(path), bytes, 0o444)))?;
    // The requested database path belongs to the host. Populate a
    // disposable store from this same copy of the source files.
    let blood = || guest.exec(ROOT, &["/opt/blood/blood", "--db", "/tmp/box/store", "--json"]);
    if !blood().args(["check", "."]).stdout(Stdio::null()).status()?.success() {
        return Err(io::Error::other("Blood could not check this package"));
    }
    Ok(ExitCode::from(blood().args(&words[3..]).status()?.code().unwrap_or(2) as u8))
}

fn main() -> io::Result<ExitCode> {
    run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_launchers_must_name_the_built_image() {
        let dir = env::temp_dir().join(format!("rox-blood-image-{}", rox::rattle::unique()));
        fs::create_dir(&dir).unwrap();
        let program = dir.join("blood-project");
        let image = format!("sha256:{}", "a".repeat(64));
        let script = dir.join("box-blood");
        fs::write(&script, ORIGINAL).unwrap();
        for name in ["box-blood.image", "blood-project.image"] {
            assert!(verify(&program, &image).is_err());
            fs::write(dir.join(name), &image).unwrap();
        }
        assert_eq!(verify(&program, &image).unwrap(), script);
        for name in ["box-blood.image", "blood-project.image"] {
            fs::write(dir.join(name), "changed").unwrap();
            assert!(verify(&program, &image).is_err());
            fs::write(dir.join(name), &image).unwrap();
        }
        fs::write(&script, "changed").unwrap();
        assert!(verify(&program, &image).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn intercept_only_the_two_package_queries() {
        assert!(query(&["--db", "d", "--json", "map", ".", "--kind=fn", "--names", "--all"]));
        assert!(!query(&["--db", "d", "--json", "map", "other", "--kind=fn", "--names", "--all"]));
        let callers = |name: &str| query(&["--db", "d", "--json", "show", "--callers", "--kind=all", name]);
        assert!(callers("tables.Store.first"));
        for bad in ["", "a..b", "-option", "dir/a", ".name"] {
            assert!(!callers(bad));
        }
        assert!(!query(&["--version"]));
        assert!(!query(&["--db", "d", "--json", "show", "words.pair"]));
    }

    #[test]
    fn copy_only_visible_package_sources() {
        let dir = env::temp_dir().join(rox::rattle::unique());
        fs::create_dir(&dir).unwrap();
        fs::create_dir(dir.join("source")).unwrap();
        for path in ["source/a.blood", ".hidden.blood", "output.json"] {
            fs::write(dir.join(path), "file").unwrap();
        }
        assert!(inputs(&dir).is_err());
        fs::write(dir.join("package.blood"), "package").unwrap();
        let files = inputs(&dir).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[Path::new("source/a.blood")], b"file");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("output.json", dir.join("link.blood")).unwrap();
            assert!(inputs(&dir).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
