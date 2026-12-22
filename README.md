# Rox

Verified Rust, using Rattle and AnTT. Rox is to Rust what [Vox](https://github.com/querygraph/vox) is to OxCaml.

Rox is at the experiment stage. The question is what Rattle can prove about ordinary Rust functions that nobody has annotated, and how long a check takes.

| Folder | What it asks about the same `functions.rs` |
|---|---|
| `safe/` | Is there no undefined behavior? |
| `nopanic/` | Does it also never panic? |
| `total/` | Does it also always finish? |
| `rules/` | Can a one-line rule settle two functions that really can panic? |

`RESULTS.md` has the answers. `PREDICTIONS.md` was written before the first check. `tools/lab.sh` starts the container that runs the proofs. It expects Rattle, already built, in `../rattle`.
