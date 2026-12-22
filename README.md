# Rox

Verified Rust, using Rattle and AnTT. Rox is to Rust what [Vox](https://github.com/querygraph/vox) is to OxCaml. [GOAL.md](GOAL.md) says where it is going.

```
$ bin/rox check bank.rs
  ! midpoint   safe, may panic
      line 25: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
```

You don't change the file or write a proof. A check takes 10 to 30 seconds for a small file. `--json` prints a report for other tools. The exit status is 0 if every function is proved safe and never panics, 1 if not, and 2 if the file couldn't be checked.

## What the words mean

| Rox says | Meaning |
|---|---|
| safe | Rattle proved that the function has no undefined behavior, for callers that keep to its types |
| never panics | Rattle also proved that it can't panic, along with everything it calls |
| may panic | Rox couldn't prove that it doesn't. The line may still be fine. |
| not confirmed | No build passed, so Rox claims nothing |

A generic function's "never panics" assumes the same of its type parameters' methods. None of this covers running out of stack or memory, or functions that never return. The proof is about Rattle's build of the code, not `rustc`'s, and Rattle is a research preview with known holes.

## Setup

You need Docker, Python 3 and a built [Rattle](https://github.com/anthropics/rattle) in `../rattle`. Run `tools/lab.sh start` once. The first check also proves Rattle's library, which takes about 5 minutes.

## Limits

A crate can have several files, but no dependencies, so `use serde::..` is refused, and so are procedural macros. Test code is left out.

## How it works

Rattle checks a function against its callees' promises, so a caller of a function that breaks its promise looks fine at first. Rox takes the promise back from each function that breaks it, in a private copy, and checks again until one build passes.

| File | Job |
|---|---|
| `rox/source.py` | Finds functions and loops, and makes the marked copy |
| `rox/rattle.py` | Runs Rattle in the container and reads its errors |
| `rox/crate.py` | Finds a crate's files |
| `rox/rules.py` | Reads the rules in `//@` comments |
| `rox/check.py` | Repeats the check until a build passes |
| `rox/explain.py` | Turns an open goal into a sentence |

`python3 -m unittest discover -s tests` runs the tests that need no container. [RESULTS.md](RESULTS.md) has the first experiment.
