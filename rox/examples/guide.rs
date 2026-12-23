//! For work on Rox: whether it still prints what the guide shows. It needs the prover.
//!
//!     cargo run --example guide
use std::path::Path;
use std::process::{Command, Stdio};

/// The text without how long it took.
fn untimed(text: &str) -> String {
    let line = |line: &str| match line.rsplit_once(". ") {
        Some((before, time)) if time.ends_with(" seconds.") => format!("{before}."),
        _ => line.to_string(),
    };
    text.trim().lines().map(line).collect::<Vec<_>>().join("\n")
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let mut wrong = 0;
    for block in guide.split("```text\n$ rox ").skip(1) {
        let (command, shown) = block.split("\n```").next().unwrap().split_once('\n').unwrap();
        let folder = root.join("examples/guide").join(if command.ends_with(" .") { "shop" } else { "" });
        let program = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/release/rox");
        let program = std::env::var_os("ROX").map_or(program, Into::into);
        let out = Command::new(program).args(command.split(' ')).current_dir(folder).stdin(Stdio::null()).output().unwrap();
        let printed = String::from_utf8_lossy(&out.stdout).into_owned();
        let is_same = untimed(&printed) == untimed(shown);
        println!("{} rox {command}", if is_same { "same" } else { "DIFFERS" });
        if !is_same {
            println!("{printed}");
            wrong += 1;
        }
    }
    std::process::exit(i32::from(wrong > 0));
}
