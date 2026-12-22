# What Rattle proves about twenty plain Rust functions

Measured on 2026-12-22 with Rattle 3237c1496 in Docker on an Intel iMac Pro, limited to 12 CPUs. `functions.rs` passes its tests under rustc 1.97.1 and was not edited for Rattle.

| Question | Proved | Predicted | Left open |
|---|---|---|---|
| Safe | 20 of 20 | 19 | None. Without the default tactic, `first_byte` stays open. |
| Never panics | 15 of 20 | 13 | `average`, `midpoint`, `find_sorted`, `word_counts`, `deposit` |
| Also finishes | 13 of 20 | not predicted | Those five, `reverse` and `gcd` |

Nobody wrote a contract or a proof. The generated part is a root file that sets the crate's mark and a four-line file that turns on the default tactic.

**The five open functions.** `midpoint` and `deposit` really can panic. Each is proved in `rules/` once a one-line `panics_only_if` says when, but that needs a `.rt` file. `find_sorted` needs a loop invariant. `average` and `word_counts` would overflow only on enormous inputs. `word_counts` also has a goal from the library's hash map, which states no panic condition we could use here.

**Checks on the result.** The 15 and the 13 were built again without the open functions, and passed. Four planted bugs were each caught in the right function: a missing guard before `unsafe`, two indices off by one, and a wrong balance check.

**Time**, for the 15 functions after an edit, median of three:

| Check | Seconds |
|---|---|
| Recheck, without a final verdict | 4.0 |
| Recheck of one function | 3.7 |
| Full build with a verdict | 8.7 |
| Rattle's library, once | 295 |

**Limits.** The functions are small, self-contained and written for this test. Nothing here uses Cargo dependencies, traits with generics, threads or async. The proof covers Rattle's build of the code and not rustc's.

To repeat: `tools/lab.sh start`, then `tools/lab.sh run python3 tools/experiment.py confirm` and `time`.
