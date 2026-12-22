# Rox handoff

Written 2026-12-22 for a new session that starts in `~/src/rox`. The session that wrote it has gone back to Vox.

## The goal, in the user's words

> Goal set: build Rox as a practical version of Rust with proofs from Rattle

It grew out of this question:

> Can we envision a VSIX extension for Rattle and Rust that generates proofs as we do for Vox, but since Rattle is already enables .rs mode generates more proofs and rules for Rust our of the box?

The user then said to run the experiment in `~/src/rox`, chose the name ("Rox it is", over Rax and Rux), and said yes to building `rox check`. They also set the goal as a Stop hook in the old session, which meant: keep working through the milestones without pausing to ask what to do next.

## Where it stands

Milestone 1 works. Milestone 2 works on the cases tried so far. The start of milestone 4 works on one tiny package. There is no VS Code extension yet. Everything is local: **no remote, nothing pushed or published**, and nobody has asked for that yet.

| Works, seen against real Rattle | Evidence |
|---|---|
| Safe, never panics, may panic, with the line and reason | `tests/files/panics.rs`, 16 functions |
| Callers of a function that may panic are flagged too | `caller` in the same file |
| `//@ panics only when`, `//@ ensures`, `//@ invariant` | `tests/files/rules.rs`, 4 of 5 rules proved; the fifth is false on purpose and is rejected |
| Two files with `mod` and `crate::`, through a Cargo.toml | `tests/files/package` |
| 17 unit tests, no container needed | `python3 -m unittest discover -s tests` |

**Not checked since the rewrite.** The whole-crate and rules code replaced the first version just before this handoff. These ran only on the first version:

- the 20 functions of `safe/src/functions.rs`, which gave 20 safe and 15 never panic
- `tests/files/refused.rs` and `tests/files/unsound.rs`
- the 27 sample programs. `results/programs.txt` is the first version's output: 150 functions, all safe, 59 never panic, 80 may, 11 not confirmed

## Do this next

1. **Rerun those three.** `tools/trial.py FOLDER` runs the 27 programs, writes JSON to `results/programs/`, takes about 9 minutes and has to run in the background. It was written for the first version's report, so check that it still reads the fields. The 11 not confirmed came from closures and pattern parameters. The new design should settle them, since it marks functions one at a time and never touches a closure.
2. **Finish rules.** Try them on methods, in a module, on signed numbers, with two loops in one function (we don't know if a record may leave a loop out), and on a rule that AnTT refuses to type. Document the syntax in README.md. It isn't there yet.
3. **Real crates.** `~/.cargo/registry/src` has small ones with few dependencies: `fnv`, `strsim`, `hex`-like code, `itoa`, `semver`, `heck`, `percent-encoding`, `equivalent`, `either`. Count what Rattle accepts and what stops the rest. Expect `cfg`: a marked `.rt` file can have only `cfg(test)`, so Rox falls back to the plain file and reports "not confirmed". Resolving each `cfg` in the private copy would fix that.
4. **Speed.** A check takes 10 to 30 seconds, because each round is a build of 5 to 9 seconds. An idea: remember which functions lost their promise last time, and build that copy beside the fresh one. If the fresh one's failures lead to the same set, one round is enough. Cache reports by content.
5. **VS Code extension.** Vox's is in `~/src/vox/editors/vscode`. Its view, snapshots and rule approvals can be shared, but its `protocol.js` expects Vox's reports. Build on `rox check --json`. Show Verify above each function, the reason at its line, and Review the rule when a `//@` line changes. Vox's host tests show how to test in a real VS Code.
6. **More to prove.** `reverse` and `gcd` need a measure to be proved to finish. Reports don't cover termination yet.

## How it works

```
bin/rox → rox/cli.py → crate.py   find the crate's files
                       check.py   mark a copy, build, take back broken promises, repeat
                       rules.py   translate //@ comments into AnTT, by type
                       source.py  find functions, loops, attributes; map positions back
                       rattle.py  run Bazel in the container, read its errors
                       explain.py turn a goal into a sentence
```

Two crates are built each time. One is the author's files as they are, which decides "safe". The other is a private `.rt` copy with `#[never_panics]` on each function, or the clause that its rule gives.

**The idea that matters most.** Rattle checks a function against its callees' promises. If `midpoint` breaks its promise, its caller still looks fine. So an error list alone overclaims. Rox takes back each broken promise and builds again, and claims only what one passing build proved. Never shortcut this.

### Facts about Rattle that took work to find

- A `.rs` file can't hold a contract or a mark. A `.rt` file with `#![dialect(Rust)]` can, and is otherwise the same language, but it has no `cfg` except `cfg(test)`.
- Mark functions one at a time. The crate-wide `#![never_panics]` also marks closures, whose clauses need the body rewritten, and refuses pattern parameters.
- `#![total(derives)]` covers derived impls. There is no `never_panics(derives)`. `#[partial]` on a type opts it out.
- `main` takes `#[never_panics]`, but no clause about panics. A trait's impl takes no clauses at all.
- `println!` may panic, because writing the output may fail. Rox says so in one line.
- The default tactic needs `proofs/Lib.antt`. Invariants go in `proofs/Invariants.antt`, and a loop is named after its label, its `for` variable or the first variable of its condition.
- `#![targets("x86_64-linux")]` makes `usize` 64 bits. Without it, each goal must also hold for 32.
- With `--keep_going`, Bazel names the targets that passed only with `--show_result`. Rox trusts that line and never a quiet log.
- In AnTT, unsigned subtraction stops at 0, so `rules.py` refuses it.

### Known gaps

- `source.py` isn't a Rust parser. It decides what to list and where to mark. A mistake there should make Rattle refuse the copy, but a function made by a macro isn't listed at all.
- "Safe" comes from the untouched files, and "never panics" from the marked copy. An older edition's drop order could differ between the two.
- Two functions of one name in one place, `#[path]` modules and workspaces are untested.

## The container

`rox-lab` runs the proofs. It is stopped, and `rox check` starts it. Its library proofs are in the Docker volume `rox-lab-cache`, so don't delete that: they take 5 minutes to rebuild. `tools/lab.sh start` makes a new container, and `tools/lab.sh run CMD` copies this folder in and runs something there. `tools/experiment.py` is the first experiment with its planted bugs, and `RESULTS.md` has what it found.

Colima shares only some folders of this Mac, and `~/src/rox` isn't one, so files are copied in. Changing that needs a Colima restart, which would interrupt other work.

## Constraints

- The user on containers: "yea reuse rattle and antt from rattle-build anywhere you need", and "we can stay in the Colima that's fine". So don't restart Colima, and don't stop containers that aren't ours: `rattle-build`, `vox-ox9-0nxaq3pg`, `antt-verify` and `antt-talmud`.
- `~/src/rattle` has the user's own uncommitted files. Mount it read-only and don't change it. `rattle/build/rattle` is the compiler, from Rattle 3237c1496, and took hours to build.
- Vox and its container belong to the other session now.
- Never edit the author's Rust file. Marks go in the private copy.
- Say what a proof covers: Rattle's build and not `rustc`'s, no stack or memory limits, and a research preview with known holes.
- Plain words, small modules, one implementation of each idea.
- Pushing, a public repository, a release or a Marketplace listing need the user's yes.
- Commits end with a `Co-Authored-By` line for the model that wrote them.
