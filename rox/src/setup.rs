//! Whether the prover works on this machine.

use crate::Unavailable;
use crate::rattle::{Package, build, say, unique};
use std::sync::Arc;

/// Have the prover prove one small function. It asks more of a processor than Docker does, above all where Docker imitates one.
pub fn try_out() -> Result<(), Unavailable> {
    say("Proving a small function");
    // Another text each time, or the container would remember the proof.
    let text = format!("// {}\npub fn small(a: u8) -> u8 {{ a / 2 }}\n", unique());
    let package = Package { root: "lib.rs".to_string(), files: [("lib.rs".to_string(), text)].into(), edition: "2021".to_string(), ..Package::default() };
    let failed = |why: &str| Unavailable(format!("The prover is here, but it doesn't work on this machine. {why}"));
    let made = build(&[("setup".to_string(), Arc::new(package))].into()).map_err(|error| failed(&error.0))?;
    match made.values().next() {
        Some(verdict) if verdict.proved => Ok(()),
        verdict => Err(failed(verdict.and_then(|v| v.failed.as_deref()).unwrap_or("It couldn't prove a small function."))),
    }
}
