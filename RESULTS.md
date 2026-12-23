# What Rattle proves about twenty plain Rust functions

Measured on 2026-12-22 with Rattle 3237c1496 in Docker on an Intel iMac Pro, limited to 12 CPUs. `functions.rs` passes its tests under rustc 1.97.1 and was not edited for Rattle.

| Question | Proved | Predicted | Left open |
|---|---|---|---|
| Safe | 20 of 20 | 19 | None. Without the default tactic, `first_byte` stays open. |
| Never panics | 15 of 20 | 13 | `average`, `midpoint`, `find_sorted`, `word_counts`, `deposit` |
| Also finishes | 13 of 20 | not predicted | Those five, `reverse` and `gcd` |

Nobody wrote a contract or a proof. The generated part is a root file that sets the crate's mark and a four-line file that turns on the default tactic.

**The five open functions.** `midpoint` and `deposit` really can panic. Each is proved in `rules/` once a one-line `panics_only_if` says when, but that needs a `.rt` file. `find_sorted` needs a loop invariant. `average` and `word_counts` would overflow only on enormous inputs. `word_counts` also has a goal that the library's hash map doesn't panic, which we haven't looked into.

**Checks on the result.** The 15 and the 13 were built again without the open functions, and passed. Four planted bugs were each caught in the right function: a missing guard before `unsafe`, two indices off by one, and a wrong balance check.

**Time**, for the 15 functions after an edit, median of three:

| Check | Seconds |
|---|---|
| Recheck, without a final verdict | 4.0 |
| Recheck of one function | 3.7 |
| Full build with a verdict | 8.7 |
| Rattle's library, once | 295 |

**Limits.** The functions are small, self-contained and written for this test. Nothing here uses Cargo dependencies, traits with generics, threads or async. The proof covers Rattle's build of the code and not rustc's.

The script for this first experiment, `tools/experiment.py`, is in the history up to commit 159fb71.

## Real crates

Measured on 2026-12-22 with `rox-dev trial`, on copies from crates.io with their default features. The functions are the ones that Rox lists, so one that a macro writes is counted only if it is set aside. The first run of all eleven took 146 seconds.

| Crate | Functions | Safe | Safe if those set aside are | Never panic | May panic | What stops the rest |
|---|---|---|---|---|---|---|
| equivalent 1.0.3 | 2 | 2 | 0 | 2 | 0 | |
| strsim 0.11.1 | 29 | 29 | 0 | 7 | 22 | |
| shlex 2.0.1 | 34 | 0 | 30 | 16 | 14 | Rattle has no `join` for a `Vec<Cow<[u8]>>`. Three functions are set aside by name, four in all. |
| unicode-ident 1.0.27 | 2 | 0 | 0 | 0 | 0 | Both functions use `get_unchecked`, which needs a proof |
| itoa 1.0.19 | 13 | 0 | 6 | 1 | 0 | Seven functions are set aside, three of them written by macros. A `cfg` that a macro is given can't be settled, so Rattle says little about panics. |
| semver 1.0.28 | 92 | 0 | 77 | 25 | 52 | Two constants turn a number into a pointer, and Rattle can't prove anything about that yet. Eleven functions aren't proved safe. |
| percent-encoding 2.3.2 | 26 | 0 | 22 | 11 | 11 | Four functions are set aside, one of them written by a macro |
| scopeguard 1.2.0 | 12 | 0 | 10 | 10 | 0 | Two functions are set aside, and so is its `unsafe impl Sync` |
| heck 0.5.0 | 23 | 0 | 18 | 2 | 16 | Rattle can't read `Self::Owned` in an `impl` for `str`. Four of the crate's traits are left out for it. |
| glob 0.3.4 | 34 | 0 | 23 | 15 | 8 | A `Deref` whose `Target` is `Path`. All that names its type is left out, and `Pattern` is checked. |
| either 1.19.0 | 141 | 0 | 0 | 0 | 0 | Impls for `str`, `Path` and the like, which a macro writes, so Rox can't leave them out |

So Rattle takes 2 of 11 whole, and Rox gets answers from seven more by setting parts aside or leaving them out: 31 functions are safe, and 186 are safe if the parts set aside are. Two crates give nothing. In `unicode-ident`, nothing is left once both functions are set aside.

Until later on 2026-12-22, Rox stopped at an item outside a function's body that Rattle can't read. Five crates gave nothing then, and 68 functions were safe if the parts set aside are. The rules for leaving out an item are those for a missing crate, in `rox/src/without.rs`.

For `semver`, Rattle's message is that a constant takes more steps than its limit. Small copies of that constant show the cause: with the cast alone, Rattle says that "no proof can be generated yet for a cast from a number to a pointer". So a higher limit isn't expected to help.

## 22 more crates, most of which use others

Measured on 2026-12-22, the same way. The first run led to five fixes in Rox, and the second has them.

| | Functions | Safe | Safe if those set aside are | Never panic | May panic | No answer about panics |
|---|---|---|---|---|---|---|
| Before | 702 | 122 | 256 | 191 | 147 | 364 |
| After | 702 | 122 | 292 | 240 | 155 | 307 |

The fixes: `cfg_if!` is settled, and so is a `cfg` on a statement. An attribute before `#[cfg(test)]` goes with the test. Rattle's numbered goals, such as `drop-a-allowed-2`, are understood. A type with no derive, but with a field whose drop may panic, no longer stops the check. They changed `anstyle-parse`, `crc32fast`, `pem`, `rustc_version`, `rustc-hash` and `want`, and none of the other crates here or above.

Four are safe whole: `crc32fast`, `pem`, `rustc-hash` and `oorandom`. All of `want` is safe if two functions of `try-lock` are. Three give nothing: `castaway` needs a procedural macro, `matchers` needs `regex-automata`, and `thread_local` has a constant that depends on a generic parameter. `bit-set`, `block-buffer`, `crypto-common` and `num-iter` give little, because of what they use. The second run took 481 seconds, and the first 351. It made 72 builds, and the first 66. Nobody has looked into the rest of the difference.

## Copies that Rattle can check

`rox roxify` on 2026-12-22, for five crates. `rustc` builds each copy.

| Crate | Functions | With an answer about safety | What changed |
|---|---|---|---|
| either 1.19.0 | 141, now 104 | 0, now 94 | 4 `impl`s that a macro writes, 4 methods and 2 private functions are gone, and many overrides |
| slab 0.4.12 | 72, now 71 | 22, now 67 | 1 override is gone |
| unicode-ident 1.0.27 | 2 | 0, now 2 | 2 unchecked reads are checked |
| itoa 1.0.19 | 13, now 10 | 6, now 8 | 38 lines with unchecked operations are checked |
| heck 0.5.0 | 23 | 18 | Nothing. Leaving out its `impl`s for `str` would win 1 function and lose 4. |

In `either`, `slab` and `itoa`, those answers are "safe if the parts set aside are". The copy of `unicode-ident` gives the same answers as the original for all 1,112,064 characters. A project that uses four of the copies builds and passes its tests, and a function that uses `either` went from "not confirmed" to "never panics". The crates' own tests weren't run, because they need crates that weren't on this machine. How much slower the copies are hasn't been measured.

## A crate that uses others

A project of four functions that uses `strsim`, `percent-encoding` and `scopeguard` took 158 seconds the first time, and 106 once crates that don't use each other shared builds. All four functions are safe if the parts set aside in those crates are. A smaller one is in `tests/files/uses`.

Rattle can't read `serde`, `serde_json` or `anyhow`. A project of eight functions that uses all three, and `strsim`, took 34 seconds in a second run, which remembered some of the answers. Six functions are safe if the other two are, and three of the six never panic. The two are `load`, which parses JSON, and `main`.

## Without Bazel

Since 2026-12-22, Rox asks Rattle for the proof steps itself. The answers were the same for all of these.

| From scratch | With Bazel | Without |
|---|---|---|
| The 19 saved verdicts | 108 seconds | 64 to 77 |
| 26 of Rattle's sample programs, 150 functions | 278 | 138 |
| The 11 crates above | 146, before some of them got further | 93 |
| The project that uses three crates | 106 | 74 |

## From Python to Rust

On 2026-12-22, Rox moved from Python to Rust. The two versions gave the same reports, byte for byte, before the Python went:

- The places and names of all functions in 2,336 real files, a third of them damaged at random. Rust took 4.5 seconds in one process, and Python 48 in 14.
- 1,898 reports against a stand-in for Docker, whose made-up proofs and errors depend only on the exact text that it is sent. Some took 9 rounds. Of 11 mistakes planted in the Rust version, it noticed 10, some only once the cases were made harsher. The last, in how a rule says a negative number, is one that a unit test covers.
- With real Rattle: the 19 saved verdicts, the 11 crates, the 26 sample programs, two projects that use other crates, and the examples.

The time of a check is Rattle's, so that stayed the same.

## Guessing the next rounds

After an edit, Rox builds the copies that the last check's rounds lead to, together with the one that it needs. Measured on 2026-12-22 with real Rattle, once with that and once without. The reports were the same each time.

| Edit to a file that was checked before | Without | With |
|---|---|---|
| A comment at the end of `tests/files/panics.rs` | 14.9 s, 3 builds | 6.6 s, 1 build |
| A new function there that may overflow | 14.6 s, 3 | 12.0 s, 2 |
| A comment in `percent-encoding` | 28.2 s, 7 | 15.3 s, 2 |
| A new function in `tests/files/rules.rs` that may overflow | 8.7 s, 2 | 9.1 s, 2 |

When the guess is wrong, a check can take up to about 1.5 seconds longer. Eight copies at once take about twice as long as one, and the number of threads that each step may use makes no difference.

A first check has no last check to go by, so it goes by who calls what. Of 5 test files and 8 crates, that made 4 faster, and none slower by more than a second. The reports were the same each time.

| First check | Without | With |
|---|---|---|
| `strsim` | 52.1 s, 4 builds | 34.4 s, 2 builds |
| `shlex` | 29.5 s, 6 | 25.3 s, 5 |
| `percent-encoding` | 28.6 s, 7 | 25.5 s, 6 |
| `tests/files/panics.rs` | 14.9 s, 3 | 11.5 s, 2 |

## Twenty more crates

On 2026-12-22, Rox checked 20 small crates that nobody had fitted it to, those with no dependencies in this machine's Cargo cache. The first try stopped on all of them, because one failure ended the shared build. After four fixes in Rox, which these crates led to, 61 of 444 functions are safe, and 194 are safe if the parts set aside are. 158 never panic, and 97 may.

| Crate | Functions | Safe | Safe if | Never panic | May panic |
|---|---|---|---|---|---|
| option-ext 0.2.0 | 3 | 0 | 0 | 0 | 0 |
| colorchoice 1.0.6 | 8 | 8 | 0 | 6 | 2 |
| unindent 0.2.4 | 11 | 0 | 7 | 2 | 5 |
| utf8parse 0.2.2 | 4 | 0 | 3 | 2 | 1 |
| outref 0.5.2 | 17 | 0 | 0 | 0 | 0 |
| num-conv 0.2.2 | 5 | 5 | 0 | 5 | 0 |
| urlencoding 2.1.3 | 17 | 0 | 15 | 7 | 8 |
| untrusted 0.9.0 | 26 | 26 | 0 | 22 | 4 |
| time-core 0.1.9 | 12 | 0 | 0 | 0 | 0 |
| httpdate 1.0.4 | 19 | 19 | 0 | 3 | 16 |
| utf8_iter 1.0.4 | 22 | 0 | 16 | 10 | 6 |
| unarray 0.1.4 | 10 | 0 | 5 | 2 | 3 |
| cast 0.3.0 | 3 | 3 | 0 | 3 | 0 |
| clap_lex 1.1.2 | 43 | 0 | 8 | 6 | 2 |
| autocfg 1.5.2 | 50 | 0 | 0 | 0 | 0 |
| subtle 2.6.1 | 39 | 0 | 37 | 12 | 25 |
| constant_time_eq 0.6.2 | 42 | 0 | 41 | 32 | 9 |
| pkg-config 0.3.34 | 45 | 0 | 28 | 17 | 11 |
| base64ct 1.8.3 | 64 | 0 | 34 | 29 | 5 |
| borrow-or-share 0.2.4 | 4 | 0 | 0 | 0 | 0 |

Five give nothing. `autocfg` has a macro named `try`, `option-ext` uses the paths of the 2015 edition, `time-core` has constants of its own types as parameters, and `borrow-or-share` writes impls for `str` with a macro. In `outref`, all that is left needs a type that Rattle can't read.
