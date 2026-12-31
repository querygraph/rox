//! Cargo workspace wrapper for the packaged Lox binary. Preserve the
//! environment of Cargo's rustc process, including its dynamic library path.
use std::{env, os::unix::process::CommandExt, process::Command};

fn main() {
    let mut args = env::args_os().skip(1);
    let mut command = Command::new(args.next().expect("rustc"));
    if env::var("CARGO_BIN_NAME").as_deref() == Ok("lox")
        && env::var("CARGO_CRATE_NAME").as_deref() == Ok("lox")
    {
        eprintln!("Lox compiler search starts at .");
        command.env("CARGO_MANIFEST_DIR", ".");
    }
    let err = command.args(args).exec();
    panic!("could not start rustc: {err}");
}
