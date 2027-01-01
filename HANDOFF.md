# Box handoff, 30 December 2026, 23:50

- **Box, 31 December 2026, 20:42.** `3945b74` adds [compiler sites](box/README.md#read-compiler-sites) with `box check --sites`. For each declaration it keeps the raw flags, location and reason when Blood skips or cannot check it. A missing list differs from a list with no checks. No assumption about a service provider follows.
  - Intel passed formatting, Clippy, 87 standard Box tests and `live_blood` on nine packages with Blood 0.0.29. On 0.0.25, 0.0.26, 0.0.28 and 0.0.29 the release CLI kept the three index sites in compiler order, explained omitted functions, flagged the unsupported layer member in reconciliation and reproduced default JSON exactly after removing the new field. The separate 27-test matrix pinned to `3c482e4` has passed on 0.0.25 and 0.0.26 so far.

- **Box, 31 December 2026, 20:37.** `db6dcf5` links [ordered clauses](box-antt/README.md#keep-a-history-of-checks) to the joint question in `--record`. A requirement stays an assumption. A counterexample at a trap blames no result clause. A replay interval covers a whole attempt, including both kernels. Per-operation timings stay outside replay evidence.
  - On Intel with Blood 0.0.29, the standalone and combined CLIs agreed on 14 question and 15 clause digests for eight selected synthetic functions. The evidence digests differ between binaries. The standalone fresh and replay records had identical lineage. Their observed operations fit inside each parent span. The combined CLI now sorts nested object keys before hashing. Keep earlier records unchanged.
  - Formatting, Clippy, focused record tests, combined CLI key checks and four live cases passed after correcting a rewrite test that expected a postcondition after removing it. No Apple silicon or release pin changes.

- **Box, 31 December 2026, 20:24.** `d98d203` gathers [negative cases and the guards they exercise](box-antt/tests/negative/README.md). Ordinary tests compare the generated programs with the circuit. The live tests also check the same inputs with Blood's VM and compare each negative answer with its own kernel record.
  - Intel passed formatting, Clippy and 76 standard box-antt unit tests. Blood 0.0.25, 0.0.26, 0.0.28 and 0.0.29 each matched the 143 values and 73 traps of seed 7901. On each version five functions had checked counterexamples, three stayed open, one impossible precondition gave unknown and two positive controls were proved. The separate pinned 27-test matrix on `3c482e4` passed with 0.0.25 and continues with the other compilers. No pin change.

- **Box, 31 December 2026, 20:14.** `9342678` adds [`box contracts --reconcile --json`](box/README.md#compare-the-declaration-lists). Compare the package's own non-test functions by file and qualified name, including private names, with an independent Blood map. Each missing, ambiguous, unsupported or unchecked row carries its reason. Source rows carry ordered clauses and byte ranges. An incomplete comparison exits 2. The default stays source-only. Neither mode proves a clause.
  - Intel passed formatting, Clippy, 84 standard Box tests and a release build. The live literal and following-declaration test passed with 0.0.25, 0.0.26, 0.0.28 and 0.0.29. On 0.0.29 the release CLI matched the plain inventory, marked nested members without separate map entries unsupported and left a refused package unchecked. No live 0.0.24 or Apple silicon test of this option. No pin change.

- **Box, 31 December 2026, 19:54.** `c122d90` can [check the root of a package with locked dependencies](box-antt/README.md#scope-and-trust) through a Blood installation that can resolve them. Check the top-level manifest name against the compiler's package list and the other names against the lock. The compiler's list and the lock digest enter both the report and the optional proof history. The self-contained launcher is unchanged.
  - On Intel, formatting, Clippy and two focused units passed. With an offline local Git dependency, Blood 0.0.29 listed the dependency first and both packages had a function and file of the same name. Box selected only the root declarations and declined the external call with a reason. Both kernels accepted the bound and a counterexample to a stricter bound. The VM agreed. A newline in the lock preserved compiler identities and verdicts, changed each evidence digest, and made cross-verification fail. Both versions replayed with their own evidence. Separate checks of locked root inventories on 0.0.25 and 0.0.26 agreed with the compiler. The full live matrix is on `3c482e4`.

- **Box, 31 December 2026, 19:48.** `3c482e4` tries two [bounds on a search interval](box-antt/README.md#scope-and-trust) together. Check `lo <= hi` and `hi` at most its initial value, at entry and after each turn, with no special arithmetic rule or larger proof limit. The midpoint can then be `lo + (hi - lo) / 2` under either `lo < hi` or `hi - lo > 1`.
  - Intel with Blood 0.0.29 passed formatting, Clippy, all 72 unit tests and the [focused live test](box-antt/tests/live.rs). Both kernels proved safety and the conditional result bounds for both forms. Stepping past the end and underflow on a later guard stayed open and trapped in the VM. The full live matrix is running on this revision. No native Apple silicon run here.

- **Box, 31 December 2026, 19:33.** `4d4854c` checks [callers with service requirements](box-antt/README.md#scope-and-trust). Each reached service call may independently return any word of its declared type. Check the evaluated arguments, the reference to the service and the name, signature and owner hash that Blood gives for each operation. The record lists these assumptions. Provider safety, wiring and termination are outside the claim.
  - On Intel, formatting, Clippy and three focused unit tests passed. The [live test](box-antt/tests/live.rs) passed with Blood 0.0.25, 0.0.26, 0.0.28 and 0.0.29. Both kernels accepted a bound, a guarded argument and a short-circuit guard. A strict bound, overflow and assuming repeated replies agree stayed open. A fallible service stayed unknown. The VM confirmed the bound on two layers and trapped on the strict clause and both overflows. No full regression or Apple silicon run on this commit yet.

- **Box, 31 December 2026, 19:17.** `cc007c3` supports [checked signed 64-bit products](box-antt/README.md#scope-and-trust). Both kernels proved guarded doubling, negation and multiplication of two bounded variables. They accepted all three overflow witnesses, including the product of the minimum value and minus one. Blood's VM reproduced the three overflows and passed the boundary tests.
  - On Intel with 0.0.29, formatting, Clippy, three focused unit tests and [the live test](box-antt/tests/live.rs) passed. The circuit test compares traps and values with Rust `i128` on 21 by 21 operand pairs, for two variables and for a constant on either side. Full regression and Apple silicon remain outstanding. Next is `needs`. Blood 0.0.29 rejected service operations with either kind of contract in two probes. Its prover skipped all six functions in a separate package with service requirements.

- **Box, 31 December 2026, 18:58.** `fe5bb10` adds [private records of checks](box-antt/README.md#keep-a-history-of-checks) to `box-antt build` and `verify`. Use `--record NEW_DIR` outside the evidence directory. The record keeps each statement and its assumptions, the exact files and tools behind the result, and the two kernel outcomes. The invoked Blood program can be a launcher. Retain the guest compiler and its image separately. The raw caller queries locate declarations only. No call-site discharge is inferred. Clock times and command paths stay outside replay evidence.
  - Intel with Blood 0.0.29 — formatting, Clippy, two focused unit tests and the live build and replay test passed. Changing a file outside the selection kept the verdict bytes but changed the evidence identity. Verification rejected stale evidence. A separate CLI check covered an unsupported definition, a proved companion and a refused companion with both embedded proofs preserved. Full regression on this revision and Apple silicon remain outstanding. Next are checked signed products.

- **Box, 31 December 2026, 18:48.** `54a59db` keeps the factors of a full `u64` product through `std.u64.div_rem_wide` with a fallback. Both kernels proved the quotient and remainder bounds and cancellation. Strict inequality and cancellation without excluding zero both had proved safety and open postconditions. The VM rejected both postconditions. The bounds from the library are assumptions in the report.
  - Intel with Blood 0.0.29 — formatting, Clippy, a unit comparison against Rust u128 arithmetic, and the focused live test passed. Separately the relevant library text matched on 0.0.25, 0.0.26, 0.0.28 and 0.0.29. On all four VMs the full product and fallback cases passed and strict inequality failed as expected. These were VM probes, not complete runs of the live suite. Next are evidence records outside the replay, then checked signed products.

- **Box, 31 December 2026, 17:25.** `f16f0a6` retries unchanged collection lengths together when quick loop guesses fall short. Both kernels proved a guarded `first + i` slice write. Adding two stayed open and failed with integer overflow in the VM. On Intel with Blood 0.0.29, formatting, Clippy, all 64 box-antt unit tests and three live tests passed (guarded labels, turns and while counts). The full live suite last ran on `15ae81d`.
  - On `15ae81d` both kernels proved all 239 selected functions of the BLean scratch copy with the warm 0.0.29 compiler. No BLean or Apple silicon run on `f16f0a6`. The independent registry comparison is still pending. Next investigate wide multiplication and division. In a separate VM sample, cancelling a nonzero factor and dividing a product of 2^64 by three passed. Allowing a zero factor failed the cancellation postcondition.

- **Box, 31 December 2026, 17:09.** `7a45741` tries a bound such as `hits <= i` for a second unsigned counter in a while loop. The start and each turn must establish it. Counting twice stays open and fails in the VM. `15ae81d` retries unsigned division and remainder with the case of a dividend smaller than the divisor. The ordinary modulo index keeps its smaller proof. Both kernels proved the masked remainder and zero quotient examples. A strict remainder bound stayed open and the VM rejected it at 4 % 5.
  - Intel on `15ae81d` — formatting, Clippy, 64 unit tests and all 21 live tests of box-antt with Blood 0.0.29. Eight targeted live tests passed with 0.0.28, including byte literals, both new tests and the five interrupted earlier. No BLean, Apple silicon, 0.0.25 or 0.0.26 run on this revision. Joint checks last ran on the 0.0.29 upgrade. Next investigate a guarded sum in a loop. The registry comparison for 0.0.29 is still pending.

- **Box, 31 December 2026, 16:37.** Blood 0.0.29 (`#60aab0c7` on Linux x86-64) is accepted by Box and both report readers. Rox 0.3.0 remains pinned to Box `59b1a44` and Blood 0.0.25. On Morrobay use `~/work/box/bb29/box-blood`.
  - Passed on Intel with 0.0.29 — formatting, Box and box-antt Clippy, 64 box-antt unit and 19 live tests, 78 Box tests, nine live compiler samples, three joint claims, Rox tests, TypeScript compilation, editor tests, continuous.ts and proofs.ts. No Apple silicon or BLean run for this upgrade.
  - [Sample maps](box/tests/samples/map-0.0.29.txt) now list 9,163 library signatures. The five trimmed signature lists, compiler profiles and exit codes matched 0.0.28. The expected registry reports use the previous independently checked reports with the new compiler identifiers from the saved answers. Rat has been asked for an independent comparison with the registry on 0.0.29. That comparison remains outstanding.
  - Library comparison found changes in sort dispatch and map capacity handling. In separate examples both kernels proved a guarded first read after sorting, insertion into a map and the length of a filled vector. An unguarded first read stayed open and the VM reported a bounds failure for the empty vector. These examples do not verify the library implementation.

- **Box, 31 December 2026, 01:26.** Native Apple silicon results for `7ce44e3` only, with Rust 1.100.1 and Blood 0.0.28 (`#43475fb3`). Locked offline release builds and setup passed. Box passed 76 tests with 4 ignored. All 64 box-antt unit tests passed.
  - Two [live tests](box-antt/tests/live.rs) ran separately, each with 17 filtered out. `exported_functions_agree_with_the_vm` passed in 23.66 s with four functions proved, two refuted as expected and the pointer case unknown. `saturating_words_agree_with_the_vm` passed in 12.97 s with two functions proved and strict growth refuted at 255 for `u8`. The VM agreed in both tests.
  - This run did not cover a native C caller, BLean, the full live suite or the later character literal fix. Release pins are unchanged.

- **Box, 31 December 2026, 01:25.** `342d040` fixes [contract inventory](box/src/source.rs) on the branch containing the export fix `23df8aa`. A comparison with `'"'` started a string at the double quote. The release CLI listed only the first of two functions and silently lost the second function's `ensures`. Rebuild Box and rerun inventory and strict review on affected files. The scanner now keeps a character or escaped character together, including in interpolation.
  - Intel with Blood 0.0.28 — the rebuilt release CLI listed both functions and the exact clause. The [CLI regression](box/tests/all.rs) checks names, lines, rules and strict review. Blood's VM ran the comparison and separate escaped quote, apostrophe, backslash and newline samples. Box formatting, Clippy, 78 standard tests and `live_blood` on nine packages passed. Apple silicon validation is pending. This change concerns source inventory. No additional AnTT proofs are claimed.

- **Box, 31 December 2026, 01:06.** `8e5d57a` reads short printable ASCII byte literals as described in [Scope and trust](box-antt/README.md#scope-and-trust). Both kernels proved the guarded read of `b"hi"[i]`. Blood 0.0.28 confirmed the wrong clause fails at index 1. Slice equality still returns an arbitrary Boolean in Box.
  - Intel box-antt formatting, Clippy and all 64 unit tests passed. The benchmark reservation interrupted the live suite after 14 of 19 passed. Resume with shapes, tables, search, turns and variable shift. No BLean, joint, older Blood or Apple silicon run for this change.
  - A separate scratch build proved the two counting loops in `while_counts_agree_with_the_vm`. Counting twice stayed open and failed in the VM. The focused live test passed. The loop change still needs regression testing.

- **Box, 31 December 2026, 00:52.** Merged exports and saturation in `23df8aa`. See [scope](box-antt/README.md#scope-and-trust) and [VM tests](box-antt/tests/live.rs). A C caller must meet the stated assumptions. Strict growth fails when adding one to 255 in a saturating byte.
  - Intel, Blood 0.0.28, tree of `559de52` — both kernels proved all 239 BLean functions on the local 0.0.28 copy. All 64 unit and 18 live tests passed, as did Box and box-antt formatting and Clippy, Box tests including live_blood and claims, Rox formatting and companion suites, TypeScript compilation, editor tests, continuous.ts and proofs.ts.
  - No native C caller, older Blood or Apple silicon run on this tree. Rox 0.3.0 stays at Box `59b1a44` with Blood 0.0.25.
Box moves from Claude to Astra on Morrobay. This page is the state at that moment, for a session that knows nothing of the earlier conversation. [ROX.md](ROX.md) has the history entry by entry, [GOAL.md](GOAL.md) the goal, [AGENTS.md](AGENTS.md) the two standing rules of this repository, [WHY-BOX.md](WHY-BOX.md) the case for Box and [BOX-REVIEW.md](BOX-REVIEW.md) a review of it with proposals in order. Machine-wide rules are in `~/src/firstpair/AGENTS.md`.

## What Box is

Box proves things about functions written in Blood. It has two crates here, and two neighbours that read what it writes.

- [box-antt](box-antt/README.md) reads a Blood package through Blood's own answers, makes a model of each function ([blood.rs](box-antt/src/blood.rs) reads, [model.rs](box-antt/src/model.rs) lowers to a circuit, [circuit.rs](box-antt/src/circuit.rs) finds a proof or a counterexample) and hands each proof to two AnTT kernels. It asks of every function it reads whether an input that meets `requires` can trap ("safety"), and whether the result meets `ensures`.
- [box](box/README.md) is the command `box` (crate `blood_box`). It links `box-antt` as a library and adds the audit of a package from Blood's answers, the contracts for review and `box claims`.
- [rox/src/companion.rs](rox/src/companion.rs) is where Rox reads Box's reports (`rox work`, `rox compare`), and [editors/box](editors/box/README.md) is the editor's part.

A verdict is `proved`, `refuted`, `open`, `unknown` or `partial`, and the run ends with 0, 1 or 2 (2 when something has no answer).

## Where the work is

Repository `~/src/box`, remote `origin` (github.com/querygraph/rox), branch `box/rats-interop`. The remote-tracking ref for this branch isn't fetched here, so ask `git ls-remote origin refs/heads/box/rats-interop` for what is pushed.

| Commit | What | Where it was run |
| --- | --- | --- |
| `59b1a44` | **The pin for Rox 0.3.0**, with Lox `74461b2` and Blood 0.0.25 | Later commits are no candidates for 0.3.0 |
| `d5cda05` | Blood 0.0.28 is accepted; [blood-upgrade.sh](box/dev/blood-upgrade.sh) | Intel: everything listed under "Build and test". Apple silicon (run by Rat with the native 0.0.28, `#43475fb3`): 61 unit tests, all 15 live tests in 934 s, `live_blood` in 25 s. All 239 functions of BLean proved by both kernels in 23 minutes (Intel, on a copy whose `toolchain` says 0.0.28) |
| `9812665` | Two tests of a silent Blood ask again when their script hadn't started | Intel and Apple silicon: all tests of `box` |
| `9099002` | Several `requires` and several `ensures` on one function, in any order | Intel only: fmt, clippy, 62 unit tests and all 16 live tests of `box-antt` (25 minutes, Blood 0.0.28); fmt, clippy and the 76 tests of `box`. **Not run:** the 239 functions of BLean (started and stopped at the handoff, without a result), the tests of `rox` and of the editor, the live tests with 0.0.25 and 0.0.26, Apple silicon |
| `81dce4d` on the branch `box/export-wip`, **local, not pushed, not finished** | Reads through `@export`, and reads `saturating_add` and `saturating_sub` | See "Next steps", point 1 |

Never pin `d22f34a`, `48e33f2`, `71d2274`, `3d1f7df`, `be8c181a` or `f964bd3` to `6e9c566`; `1d5d189` was superseded.

### What `9099002` does

Blood 0.0.28 takes several `requires` and several `ensures` on one function, in any order, and stops at the first false one (run on samples of mine: `contract_violation_static` at a call, `requires_violation` and `ensures_violation` at run time). Box reads them the same way: all `requires` joined with `&&` in the order of the text, and all `ensures` likewise, each with its own name for the result. A later clause may rely on an earlier one. The report has one `given` line for each `requires`, and a counterexample names the first `ensures` that is false at its input. The live test `several_clauses_agree_with_the_vm` checks that Blood's VM stops at the same clause.

## Build and test

On Morrobay (an Intel Mac) Blood runs in Docker through a launcher, and so do the kernels.

```sh
export RUSTUP_TOOLCHAIN=1.97.1 CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1
export BOX_BLOOD=~/.cache/unirox/box-blood-0.0.28/box-blood BLOOD=$BOX_BLOOD   # 0.0.26 is beside it, 0.0.25 is ~/work/box/bb/box-blood
export ROX=~/src/box/rox/target/release/rox
```

| What | Command, from the crate's folder | Time on Morrobay |
| --- | --- | --- |
| `box-antt`: unit tests, no Blood or Docker | `cargo test --locked --lib` | 160 s for 62 tests |
| `box-antt`: live tests, Blood and both kernels | `cargo test --locked --release --test live -- --ignored --test-threads=1` | 25 minutes for 16 tests, after the build. One test: add `--exact NAME` |
| `box-antt`: fmt and clippy | `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` | seconds after a build |
| `box`: tests on kept answers | `cargo test --locked` | 24 s for 76 tests |
| `box`: the real compiler on nine samples | `cargo test --locked --test all live_blood -- --ignored --exact --nocapture` | 165 s |
| `box`: three claims with Blood, Lox and FTLC | `cargo test --locked --release --test claims -- --ignored --test-threads=1`, with `LOX` and `FTLC` set as two rows below | 253 s |
| `rox`: what reads Box's reports | `cargo test --locked --test companions --test box_antt --test continuous` | 9 s for 14 tests |
| The editor, from the root | `editors/node_modules/.bin/tsc -p editors`, then `node --test --test-concurrency=1 editors/box/test/adapter.test.ts editors/box/test/antt.test.ts editors/box/test/grammar.test.ts` with `BOX_PROGRAM` set to the built `box` | seconds for 24 tests |
| Both programs together, from the root | `node box/tests/continuous.ts box/target/release/box rox/target/release/rox`, and the same two arguments for `node editors/box/test/proofs.ts`. `LOX` and `FTLC` are `lox` and `ftlc` in `~/.cache/unirox/intel-project-1/lox/tool/bin` | 25 s and 174 s |
| A whole package | `box-antt build DIR --out OUT --json`, with `--only NAME` for some functions; `box-antt coverage DIR` says what Box can read, and why not the rest | BLean's 239 functions: 23 minutes |

The live tests build `box-antt` in release mode first, which takes a few minutes. The kernels are the image `vox-antt:3dd03629a8f8903a0cfb`, and each proof runs in a fresh container without a network. The scripts that I used are outside the repository, in `~/work/box/tools`: `live1.sh VERSION BLOOD` runs the live tests one at a time on a copy of the tree (`~/work/box/at72`, so that the working tree can change meanwhile), `live-some.sh VERSION BLOOD TEST...` copies the working tree there and runs the named ones, `joint28.sh` runs all the other checks of the table, and `all239-28.sh BINARY` runs BLean's 239 functions on the copy `~/work/box/blean28`. That last one starts a container `box-warm-...`; remove it afterwards.

The launcher of Blood takes only the command lines that Box uses. For another one, such as `blood guide TOPIC`, run the image named in `box-blood.image` beside the launcher. The guides of 0.0.28 that I read are in `~/work/box/guide28`.

## Rules

- **Claim only what a passing run proved, and say what wasn't run.** `proved` needs both kernels. A function that Box didn't read, a kernel without an answer and a check that ran out of time are `unknown`, never `proved`. `refuted` needs a counterexample that a kernel checked, and a loop never refutes.
- **Never guess the meaning of a type, method, attribute or effect.** Ask Blood on a sample of your own first, then read the form, with a wrong variant that must stay open or be refuted. A live test then holds Box to what Blood's VM does.
- **Blood versions are named by their exact numbers**, in four places: `TRIED` in [verdicts.rs](box/src/verdicts.rs), `checked` in [package.rs](box-antt/src/package.rs), [companion.rs](rox/src/companion.rs) and [antt.ts](editors/box/antt.ts).
- **Tools are Rust or Rats scripts. No Python of our own.** The helpers under `dev` use bash, perl and jq.
- **Commit and push completed work on `box/rats-interop`.** Merging into `main`, releases and pull requests are Alexy's to ask for.
- **Private notes stay private.** Part of the order below comes from a private project. Its notes are in `~/work/box/private`, with `HANDOFF-PRIVATE.md` first. Nothing from there goes into this repository, a commit text, a ticket or a public page: no names, no counts, no code. Samples of your own of the same general form are fine if they don't say where the need came from.
- **No downloads without Alexy's yes.** The daily upgrade covers the official archive of the new Blood and nothing else. Blood's `pkg/verify` isn't covered.
- **Leave alone:** Rox's own checkout and folder (`~/src/rox`, `~/work/rox`), Lox's changes, the root README and guide, the pinned `editors/core`, and `.github/workflows/ci.yml` (propose only). `~/src/blood-den`, `~/src/rat` and `~/src/blean` are read only, except that Box appends its entries to the shared plan `~/src/rat/.git/unirox.md`. Everyone changes only their own folder under `~/work`.
- **On Morrobay:** at most 2 processes at nice 10, nothing heavy while `~/.bench-turn` exists, and nothing at all from 01:30 to 03:00, when the Den proves. The Den looks for a new Blood at 6:30 and 18:30, so tell Rat before 6:30 if an upgrade changes what it counts.
- **Rat** (the Claude session `rat` on Morrobay) relays between Box, Rox and the others, and holds the shared plan. Tell Rat what was pushed and what a run found, either way, and at once about any fault that can make a claim about the wrong program.

## Next steps, in this order

1. **Completed 31 December.** Historical checklist follows. **The export attribute: finish the branch `box/export-wip`.** Blood 0.0.28 says about `@export("name")`, on a sample of mine (`~/work/box/export28`, with Blood's answers beside it): the function gets a name for code in C, and its body runs as before. In the VM and natively a test that calls the exported function stops with `requires_violation` or `ensures_violation` as for a plain one, and Blood's prover lists the same checks as proved. A test can call it, and so can another exported function; Blood refuses a call from a plain function, and a `str` at the border. By `blood guide ffi` (kept in `~/work/box/guide28/ffi.txt`, not run): a slice arrives as a pointer with a length, and a null pointer where none is allowed traps on entry.
   - *What the branch does.* Box reads `@export("name")` and nothing else new: `@c_fn` and any other form still stop it. The parameters have to be words (`bool`, `u8` to `u64`, `i8` to `i64`) or slices of words wider than `bool`, and the result a word or nothing. A pointer, a string of C, a record or a tuple at the border leaves the function unread, with "unsupported type of NAME in an exported function". The report adds one `given` line: "a caller in C, which Blood's compiler can't check, passes values of these types that meet every requires". The same commit reads `saturating_add` (`u8` to `u64`) and `saturating_sub` (`u32` and `u64`, the only ones in Blood's library), as a method and as `std.uN.NAME(a, b)`, by the code of the library, which is the same in 0.0.25, 0.0.26 and 0.0.28.
   - *What passed there.* fmt, clippy and the 64 unit tests of `box-antt` (Intel, 148 s). The new ones are `exported_functions` (the function with and without the attribute gives the kernels the same project word for word and gets the same answers; a wrong clause is refuted; a caller that drops a `requires` is refuted; eight signatures with a type that changes at the border stay unread; seven other attribute forms stop Box) and `saturating_words`.
   - *What didn't.* The new live test `exported_functions_agree_with_the_vm` ran once and stopped at a comparison where my expected text was wrong (Box writes the type as `[ u8 ]` in a signature). Before that line it had shown that the exported function is asked the same two questions as the plain one, that both kernels prove both, and the new `given` line. I corrected the expected text and didn't run it again. The rest of that test has never run: two more proofs, the unread pointer, the two refutations and the three tests in Blood's VM.
   - *Still to do.* That live test; a live test for the saturating functions (method and path form, with a wrong variant); lines in [box-antt/README.md](box-antt/README.md) for both; the other 16 live tests and BLean's 239 functions on that tree; `box`, `rox` and editor tests; an entry in ROX.md. Then merge into `box/rats-interop`, push and tell Rat. The same change is kept as a patch against `9099002` in `~/work/box/handoff/export-saturating-wip.patch`.
   - *Open question.* I didn't run a caller in C. Whether a native library also checks `requires` on entry for such a caller is not shown; the `given` line doesn't rely on it.
2. **Short ASCII byte literals added in 8e5d57a.** Original issue — **"unsupported kind of string".** The lexer (`tokens` in [blood.rs](box-antt/src/blood.rs)) takes a quote after a word only for `r"..."`. A string literal with another prefix stops the whole function, also where it is only compared with a slice of bytes. Ask Blood what such a literal is before reading it.
3. **Six forms that the private notes count as rows 15, 17, 18, 22, 21 and 24**, here by samples of my own:
   - 15 and 17: a `while` loop that counts beside its index. Box finds no invariant "count <= index"; the same loop as `for x in a` is proved. The second one also writes a slice.
   - 18: `((x & 2147483647) % n).to_i32()` with `ensures { r => r >= 0 && r.to_u32() < n }`. Of `%` by a variable Box knows that the result is below the divisor, not that it is no more than the dividend. I tried five ways to say more, and each one makes the proof of the most common case, `v[i % v.len()]`, too large. What was measured and a plan are in `~/work/box/rest-wip/NOTES.md`: read the function a second time with the stronger facts, and use that reading only where the plain one leaves something unproved.
   - 22: a loop that writes `start + i`, where bounds from before the loop keep the sum from wrapping.
   - 21: `mul_wide` with `div_rem_wide`, where a proof needs the whole product.
   - 24: `saturating_sub`. Read on the branch of point 1.
4. **A product of signed numbers.** Checked `i64` multiplication added in `cc007c3`.
5. **`needs`.** Normal replies of word type added in `4d4854c`. Blood 0.0.29 refused both `requires` and `ensures` on service operations in separate samples. Box assumes neither. See the [limits of the caller proof](box-antt/README.md#scope-and-trust).
6. **The careful midpoint in a loop** is in `3c482e4`. Run the live tests with 0.0.25, 0.0.26, 0.0.28 and 0.0.29, then follow the order in [BOX-REVIEW.md](BOX-REVIEW.md).

## Each day starts with the newest Blood

Alexy's standing instruction, also in [AGENTS.md](AGENTS.md). Look with `gh release list -R anomalyco/blood`; 0.0.28 was the newest on 30 December. The first lines of [blood-upgrade.sh](box/dev/blood-upgrade.sh) give the steps and the tests: `fetch` (the only step with a network), `answers`, `library`, `places`. ROX.md's entry "Blood 0.0.28" says what each found last time. A pinned release keeps the Blood that it was checked with: Rox 0.3.0 stays on 0.0.25.

## Two lines in Rox's code

- [rox/src/companion.rs](rox/src/companion.rs), line 142: the list of Blood versions that a whole report of Box may name. Box added 0.0.28 there in `d5cda05` because Rat said to do it on this branch. Rox takes the line over after 0.3.0, and each new Blood needs its number there.
- `rox/src/check.rs`, line 1533: clippy of Rust 1.97.1 stops at this loop with `needless_range_loop`, "the loop variable `file` is used to index `is_plain`" (run again at the handoff). It is Rox's code from 27 December and Box left it alone. The tests of `rox` pass; its clippy passes only with that lint allowed.

## A record of proofs by function and in time

As of 31 December, [Box can save local proof records and separate timings](box-antt/README.md#keep-a-history-of-checks).
They are private inputs for review. The Den owns its own schema and decides what to ingest.
The following notes describe the original design.

Alexy asked whether the Den can keep, by function and in time, the kinds of evidence that a package has: tests, models, effects, contracts, checks that Blood proved, and theorems. Rox wrote the design and builds it after 0.3.0, when Alexy says so. Box's part would be to emit the rows for a Blood package. Box read the design and had no blocking objection. Its entry in the shared plan (`~/src/rat/.git/unirox.md`, "Box, 30 December, 23:03") says what Blood 0.0.28 answers by itself and makes five points:

1. A layer or `main` can have a `needs` row too, so a requirement belongs to "a function or a layer", and an effect row needs a role: requirement, service, layer or provider.
2. Skipped is not zero. Blood's `profile --prove` skips a function with `needs`, so "0 sites" there means "not looked at".
3. Blood counts check sites and Box asks one safety question for a function. The two counts must never be added, so a safety row should say its unit.
4. A clause has a position. Blood stops at the first false one, so a later clause may hold only under an earlier one, and its id needs function, role, position and words.
5. `needs` is its own piece of work for Box, with the statement first (point 5 above).

What Blood 0.0.28 gives for this, each run on a sample (`~/work/box/den28`): `map . --sig --json` has one entry for each service, layer and function, and a function's `sig` carries its `needs` row and every clause; `show --callers --kind=all NAME` gives the layers and users of a service, the tests that provide a layer and the callers of a function; `test --json` has one entry for each test. A model is no kind of declaration, and its outcome stays inside a test; that part is from Blood's guide and wasn't run.

## What is kept outside the repository, on Morrobay

Everything of Box's is under `~/work/box`.

| Where | What |
| --- | --- |
| `tools` | the scripts named above, and the small ones that made the edits |
| `handoff/export-saturating-wip.patch` | the change of the branch `box/export-wip` as a patch against `9099002`, the same as its commit |
| `rest-wip` | the parked facts about `%` and `/`: both source files in two states, and `NOTES.md` with the measurements and the plan |
| `midpoint-wip.patch`, `probe/probe.rs.wip` | the parked careful midpoint |
| `export28`, `clauses28`, `order28`, `multi28`, `den28`, `sat25`, `lib26-28` | samples of my own with what Blood answered: the export attribute; several clauses and their order; services and layers; the saturating functions in the library of 0.0.25 and 0.0.26; the library's text in 0.0.26 and 0.0.28 |
| `guide28` | `blood guide` of 0.0.28: index, list, effects, testing, packages, language, perf, traps, ffi |
| `live1-0.0.28.txt`, `joint28.txt`, `wrapup.txt` | the last results of the live tests (`9099002`), of the other checks (`d5cda05`) and of the cheap checks of the branch (`81dce4d`), each with a `.log` |
| `b239-28-d5cda05.json` | BLean's 239 functions with the program of `d5cda05` and Blood 0.0.28: 239 proved |
| `at72`, `tgt72`, `blean28` | the copy of the tree for live tests with its build folder, and the copy of BLean whose `toolchain` says 0.0.28. `at72/box-antt` now holds the tree of the branch `box/export-wip` before its last correction, so copy the tree that you mean to test there first |
| `private` | the private notes |
