//! A disposable, network-free guest on the local Docker daemon. Only
//! explicitly selected files cross the boundary. No host mounts.
use std::env;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub(super) fn output(cmd: &mut Command) -> io::Result<Vec<u8>> {
    let done = cmd.stderr(Stdio::inherit()).output()?;
    if !done.status.success() {
        return Err(io::Error::other(format!("{cmd:?} ended with {}", done.status)));
    }
    Ok(done.stdout)
}

pub(super) fn docker(socket: &str) -> Command {
    let mut cmd = Command::new("docker");
    cmd.env_remove("DOCKER_CONTEXT").args(["--host", socket]);
    cmd
}

pub(super) fn local_socket() -> io::Result<String> {
    let socket = match env::var("DOCKER_HOST") {
        Ok(s) => s,
        Err(_) => {
            String::from_utf8_lossy(&output(Command::new("docker").args(["context", "inspect", "--format", "{{.Endpoints.docker.Host}}"]))?).trim().to_owned()
        }
    };
    if !socket.starts_with("unix:///") {
        return Err(io::Error::other("select a local Docker socket"));
    }
    Ok(socket)
}

pub(super) struct Guest {
    socket: String,
    id: String,
}

impl Drop for Guest {
    fn drop(&mut self) {
        let _ = docker(&self.socket).args(["rm", "-f", &self.id]).output();
    }
}

impl Guest {
    pub(super) fn start(socket: String, image: &str, options: &[&str]) -> io::Result<Self> {
        let Some(digest) = image.strip_prefix("sha256:") else { return Err(io::Error::other("expected an image digest")) };
        if digest.len() != 64 || !digest.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::other("expected a full image digest"));
        }
        // The time limit also disposes of the guest if the request is canceled.
        let id = output(
            docker(&socket)
                .args([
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
                ])
                .args(options)
                .args(["--workdir", "/", "--entrypoint", "/bin/sleep", image, "120"]),
        )?;
        let id = String::from_utf8_lossy(&id).trim().to_owned();
        if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(io::Error::other("no container id"));
        }
        Ok(Self { socket, id })
    }

    pub(super) fn exec(&self, dir: &str, args: &[&str]) -> Command {
        let mut cmd = docker(&self.socket);
        cmd.args(["exec", "-i", "-w", dir, &self.id]).args(args).stdin(Stdio::null());
        cmd
    }

    pub(super) fn copy(&self, files: impl IntoIterator<Item = (PathBuf, Vec<u8>, u32)>) -> io::Result<()> {
        let mut child = self.exec("/", &["tar", "xf", "-"]).stdin(Stdio::piped()).spawn()?;
        let sent = (|| {
            let mut tar = tar::Builder::new(child.stdin.take().unwrap());
            for (path, bytes, mode) in files {
                let mut h = tar::Header::new_gnu();
                h.set_size(bytes.len() as u64);
                h.set_mode(mode);
                tar.append_data(&mut h, path, &bytes[..])?;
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
