# Rox handoff

Updated 2026-12-22, by the session that took over Rox from the one that works on Vox.

## The goal, in the user's words

> Goal set: build Rox as a practical version of Rust with proofs from Rattle

It grew out of this question:

> Can we envision a VSIX extension for Rattle and Rust that generates proofs as we do for Vox, but since Rattle is already enables .rs mode generates more proofs and rules for Rust our of the box?

The user then said to run the experiment in `~/src/rox`, chose the name ("Rox it is", over Rax and Rux), and said yes to building `rox check`. They also set the goal as a Stop hook in the old session, which meant: keep working through the milestones without pausing to ask what to do next.

The user added two requests on 2026-12-22:

> I'd like the VSIX extensions for Rox and Vox be DRY and share common architecture as much as possible

> also for Rox and Vox -- can we conceptualize common approaches and keep them aligned?

[COMMON.md](COMMON.md) answers the second, and `editors/core` the first. They also said that approvals "can be exported of course, must be portable".

The core and COMMON.md live here. The Vox session owns Vox's adapter and a hashed copy of the core, on its branch `shared-editor`. Neither session edits the other's repository, so send changes as text or a patch.

## Where it stands

All five milestones work on the cases below. Everything is local: **no remote, nothing pushed or published**, and nobody has asked for that yet.

| Works, seen against real Rattle | Evidence |
|---|---|
| Safe, never panics, may panic, with the line and reason | `tools/confirm.py` compares every file in `tests/files` with `tests/expected.json` |
| Rules on functions, methods, modules, signed numbers and loops | `tests/files/rules.rs` and `tests/files/rules/` |
| Setting aside a function that Rattle can't read, and checking the rest | `tests/files/aside.rs`, with callers that go wrong only after the call |
| An input that panics, with `--examples`, found by running the code under limits | `rox/examples.py`, `tests/test_examples.py` |
| Functions that a macro writes, and an `unsafe impl` of `Send` or `Sync`, are set aside by name | `tests/files/made.rs`, `percent-encoding`, `scopeguard` |
| Crates that use other crates, with Cargo's versions and features | `rox/cargo.py`, `tests/files/uses`, `tests/test_cargo.py` |
| A verdict goes stale when `Cargo.toml`, `Cargo.lock` or a crate in a nearby folder changes | `editors/vscode/test/host.js` |
| What needs a crate that Rattle can't read, such as `serde`, is left out, and the rest is checked | `rox/without.py`, `tests/test_without.py`, `tests/files/uses/part` |
| A check without Bazel or a network, from one 153 MB file | `tools/pack.py`, `rox/rattle.py` |
| Which functions always end, with `--ends` | `tests/files/ends.rs` |
| Rattle's 27 sample programs | `results/programs/`: 150 functions, all safe, 70 never panic, 80 may, 0 not confirmed |
| Real crates | `tools/trial.py --crates`. RESULTS.md has the table. |
| The packaged extension, and the core with a toy language, in a real VS Code | `editors/vscode/test_host.py`, about 15 seconds |
| A verdict stays when a file is written again with the same text, and goes when it changes | `editors/core/test/toy/host.js` |
| Approvals that a build can check | `rox check --approved`, `tests/test_approvals.py` |

`python3 -m unittest discover -s tests` and `python3 editors/vscode/build.py` run the tests that need no container.

## Do this next

1. **Keep the core in step with Vox.** Tell its session each commit that changes `editors/core`. Vox still has to read `approved-rules-1` in its command. A row for who relies on a changed rule is next.
2. **Five crates still give nothing.** RESULTS.md says why. Don't leave out other impls to get past them: a method call could then mean another method. For `heck`, writing `String` for `Self::Owned` in an `impl` for `str` works in a small file. `semver` needs Rattle to prove a cast from a number to a pointer.
3. **Leave out less.** `rox/without.py` compares words, so a common name that is lost takes others with it. It stops at `use other::*`, and at a macro that writes items with a missing crate. The same rules could get past a refused item in the crate itself, as in `glob` and `either`.
4. **More examples.** `--examples` skips generic functions, types with private fields, and any crate with something set aside. It doesn't yet try to break a rule.
5. **Speed.** The same text is answered from `~/.cache/rox` in about a second. New text still takes one build of 5 to 15 seconds a round. Predict the functions that lose their promise from the last check, and build that copy beside the fresh one.
6. **Setup.** `tools/pack.py` makes one 153 MB file with all of Rattle that a check needs. It isn't published, which needs the user's yes. Nobody has tried it on another machine, or on an Apple chip. Rox doesn't fetch it by itself.
7. **Sizes for recursion.** `--ends` can't take a measure for a function that calls itself.
8. **What stops the other crates**, in RESULTS.md. Most of it is Rattle's to fix.

## How it works

```
bin/rox → rox/cli.py → crate.py   find the crate's files
                       check.py   mark a copy, build, take back broken promises, repeat
                       rules.py   translate //@ comments into AnTT, by type
                       source.py  find functions, loops, attributes; map positions back
                       rattle.py  run Rattle's proof steps in Docker, read its errors
                       explain.py turn a goal into a sentence
                       conditions.py settle each cfg for the marked copy
                       memory.py  remember answers by content
                       together.py  check many crates in shared builds
editors/core           the editor, with nothing about a language
editors/vscode         the Rust adapter, the VSIX and its tests
```

Two crates are built each time. One is the author's files as they are, which decides "safe". The other is a private `.rt` copy with `#[never_panics]` on each function, or the clause that its rule gives.

**The idea that matters most.** Rattle checks a function against its callees' promises. If `midpoint` breaks its promise, its caller still looks fine. So an error list alone overclaims. Rox takes back each broken promise and builds again, and claims only what one passing build proved. Never shortcut this.

### Facts about Rattle that took work to find

- A `.rs` file can't hold a contract or a mark. A `.rt` file with `#![dialect(Rust)]` can, and is otherwise the same language, but it has no `cfg` except `cfg(test)`.
- Mark functions one at a time. The crate-wide `#![never_panics]` also marks closures, whose clauses need the body rewritten, and refuses pattern parameters.
- `#![total(derives)]` covers derived impls, and `#[partial]` opts a type out. But a type with no derive takes no mark, and one that holds itself then needs a size for its drop. So Rox falls back to `#[never_panics]` on each type with a derive. That mark in turn refuses a type with a macro's derive, such as `Debug`.
- A record of invariants must name each loop. A loop without one gets `λ now. ⊤`.
- A measure sees through references, so it has no `.now` after a variable.
- Constants that call another crate's `const fn` need `const_eval = True` in the build file.
- A `.rt` file has no `core::`, no `alloc::` and no `#![no_std]`. Rox writes `std ::` in the marked copy.
- A crate is proved when `theorem` and `typing` pass, which is what Rattle's `bazel/proofs.bzl` asks of a library. Rox runs `interface`, `contracts`, `theorem` and `typing`, with the words that `tools/pack.py` read from Bazel, and none of the steps that make machine code. All saved verdicts, 11 crates and 26 sample programs gave the same answers both ways.
- In the container, a crate's folder is named after a hash of all that goes into it. One run holds the lock at a time. Only what other crates read is kept, for the last 100.
- A function whose body is `loop {}` promises its callers nothing, and Rattle still checks what they do after the call.
- `main` takes `#[never_panics]`, but no clause about panics. A trait's impl takes no clauses at all.
- `println!` may panic, because writing the output may fail. Rox says so in one line.
- The default tactic needs `proofs/Lib.antt`. Invariants go in `proofs/Invariants.antt`, and a loop is named after its label, its `for` variable or the first variable of its condition.
- `#![targets("x86_64-linux")]` makes `usize` 64 bits. Without it, each goal must also hold for 32.
- In AnTT, unsigned subtraction stops at 0, so `rules.py` refuses it.

### Known gaps

- `source.py` isn't a Rust parser. It decides what to list and where to mark. A mistake there should make Rattle refuse the copy, but a function made by a macro isn't listed at all.
- `conditions.py` copies Rattle's table of `cfg` values. If a newer Rattle changes it, the marked copy could differ from the plain one.
- "Safe" comes from the untouched files, and "never panics" from the marked copy. An older edition's drop order could differ between the two.
- Two functions of one name in one place, `#[path]` modules and workspaces are untested.

## The containers

`rox-rattle-ID` runs the proofs, and Rox makes it from the packed file. It holds nothing that can't be made again. `rox-lab` is only for `tools/pack.py` and the first experiments. It has Bazel and a built Rattle, and its volume `rox-lab-cache` holds Rattle's library proofs, so don't delete that. The Docker disk is almost full, with about 6 GB left on 2026-12-22, so look at `docker exec rox-lab df -h /` before adding to it.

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
