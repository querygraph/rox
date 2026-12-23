# Rox handoff

Updated 2026-12-23. Last done: Rox leaves out much less when it can't read a crate. It works out what a macro's call writes (`expand.rs`, `written.rs`), loses a name only where a `use` or a path leads to it, and checks two versions of one crate side by side. Without `libc`, `tokio` loses 1% of its text, where it lost 67%. `rox/examples/leaves.rs` asks `rustc` whether what is left still builds, for every crate and dependency of a big project: about 1,190 cases, of which some 930 build, 42 don't, and Rox stops at the rest. A copy that `rox roxify` makes keeps what Rattle can't read, unless that stops the whole check or `--smaller` asks for it to go. A report now also says which features and target it is about, and when a proof counts only for a build with overflow checks, debug assertions and `panic = "abort"`. Next: the macros that still stop it, the `ensures` of a sorted search (`contains` in `tests/files/each.rs`), why calls into `bytes` may panic, and procedural macros, which a copy could hold already expanded.

Before that: when the invariants of a function fail together, `trial.rs` finds which hold, and `num-traits` as published has 107 of 108 functions "safe if".

Before that: `rox roxify` makes a copy of a crate that Rattle can check. Rox also follows `#[path]`, skips files for other targets, and leaves out what needs `core::arch`. The editors are in TypeScript. Next: the commonest stops among the 100 most downloaded crates (`rox-dev copies`), which are macros that write items with a missing crate, and procedural macros. The source is public, under Apache 2.0.

## The goal, in the user's words

> Goal set: build Rox as a practical version of Rust with proofs from Rattle

It grew out of this question:

> Can we envision a VSIX extension for Rattle and Rust that generates proofs as we do for Vox, but since Rattle is already enables .rs mode generates more proofs and rules for Rust our of the box?

The user then said to run the experiment in `~/src/rox`, chose the name ("Rox it is", over Rax and Rux), and said yes to building `rox check`. They also set the goal as a Stop hook in the old session, which meant: keep working through the milestones without pausing to ask what to do next.

The user added two requests on 2026-12-22:

> I'd like the VSIX extensions for Rox and Vox be DRY and share common architecture as much as possible

> also for Rox and Vox -- can we conceptualize common approaches and keep them aligned?

[COMMON.md](COMMON.md) answers the second, and `editors/core` the first. They also said that approvals "can be exported of course, must be portable".

The same day the user chose to port Rox from Python to Rust, one part at a time with identical answers, and then said:

> no more python please except where necessary in the codebase

The port is done, and there is no Python left here. Write tools in Rust, editor code in TypeScript, and the rest in shell. The user has since said "TypeScript everywhere, no JavaScript". VS Code loads what `tsc` makes of it, and nobody commits that.

The core and COMMON.md live here. The Vox session owns Vox's adapter and a hashed copy of the core, on its branch `shared-editor`. Neither session edits the other's repository, so send changes as text or a patch.

## Where it stands

All five milestones work on the cases below. `rox/` is a Rust crate with two programs: `rox`, and `rox-dev` for those who work on it. `rox-dev copies LIST FOLDER` runs `rox roxify` for many published crates. The source is public at [querygraph/rox](https://github.com/querygraph/rox), under Apache 2.0 as Vox is, and the prover's file is public too. The section on publishing says what isn't.

| Works, seen against real Rattle | Evidence |
|---|---|
| Safe, never panics, may panic, with the line and reason | `rox-dev confirm` compares every file in `tests/files` with `tests/expected.json` |
| Rules on functions, methods, modules, signed numbers and loops | `tests/files/rules.rs` and `tests/files/rules/` |
| What an `unsafe fn` requires, checked at each call, also in another crate. The first safety copy has no rules, and a second has them if there is a `requires` or if safety isn't proved without them. | `tests/files/requires.rs`, `tests/files/uses/app` |
| Rules about all elements or some, proved for filling, searching and finding the largest | `tests/files/each.rs`, `elements_in_rules` in `rox/tests/all/reading.rs` |
| Setting aside a function that Rattle can't read, and checking the rest | `tests/files/aside.rs`, with callers that go wrong only after the call |
| An input that panics, with `--examples`, found by running the code under limits | `rox/src/examples.rs`, `rox/tests/all/examples.rs` |
| Functions that a macro writes, and an `unsafe impl` of `Send` or `Sync`, are set aside by name | `tests/files/made.rs`, `percent-encoding`, `scopeguard` |
| Crates that use other crates, with Cargo's versions and features | `rox/src/cargo.rs`, `tests/files/uses`, `rox/tests/all/cargo.rs` |
| A verdict goes stale when `Cargo.toml`, `Cargo.lock` or a crate in a nearby folder changes | `editors/vscode/test/host.ts` |
| What needs a crate that Rattle can't read, such as `serde`, is left out, and the rest is checked | `rox/src/without.rs`, `rox/tests/all/without.rs`, `tests/files/uses/part` |
| An item that Rattle can't read, such as an `impl` for `str`, is left out with all that could then mean something else | `rox/src/without.rs`, `tests/files/left_out.rs`, and `glob`, `heck` and `semver` |
| A check without Bazel or a network, from one 158 MB file | `rox-dev pack`, `rox/src/rattle.rs` |
| Which functions always end, with `--ends` | `tests/files/ends.rs` |
| Rattle's 27 sample programs | `results/programs/`: 150 functions, all safe, 70 never panic, 80 may, 0 not confirmed |
| Real crates | `rox-dev trial`. RESULTS.md has the table. |
| The packaged extension, and the core with a toy language, in a real VS Code | `editors/vscode/test/try.ts`, about 20 seconds once the proofs are remembered |
| A verdict stays when a file is written again with the same text, and goes when it changes, even if VS Code's watcher misses that | `editors/core/test/toy/host.ts` |
| Approvals that a build can check | `rox check --approved`, `rox/tests/all/answers.rs` |

`cargo test` in `rox/` and `node editors/vscode/build.ts` run the tests that need no container. The second needs `npm ci` in `editors` once.

## Do this next

The user asked on 2026-12-22 for a demo on a realistic project, and named Tokio. The choice is [mini-redis](https://github.com/tokio-rs/mini-redis), the Tokio team's teaching project. Rox reads `async` code, but nothing in `tokio` or `bytes` yet. `bytes` is first, since both need it. Then come rules for mini-redis's `frame.rs` and `parse.rs`, which read what a client sends.

The aim is now coverage: all of Rust, or its most common subset. GOAL.md has the numbers. First measure the most downloaded crates in order, then fix what stops the most functions. Procedural macros matter most, since `serde` and its like use them, and Rattle has none. Expanding them before Rattle reads the code is the idea to try.

The user then asked, on 2026-12-22, for the option to rebuild a crate for Rox on demand, if it is open source, in place of giving up on it. `rox roxify NAME` in `rox/src/roxify.rs` does it. Next for it: run a crate's own tests on the copy, rewrite more kinds of unsafe code, and expand macros in the copy. The copy keeps the original's version, because Cargo ignores a patch with another version if the lock file names the original.

The VSIX has a program in it now, so it is for one platform. Only `darwin-x64` has been built and tried.

1. **Keep the core in step with Vox.** Tell its session each commit that changes `editors/core`. Vox still has to read `approved-rules-1` in its command. A row for who relies on a changed rule is next.
2. **Two crates still give nothing.** `either` has impls on `Either` itself that a macro writes. Leaving them out would take the type along, and so the whole crate. `unicode-ident` needs a proof for `get_unchecked`.
3. **Leave out less.** `rox/src/without.rs` mostly compares words. It stops at a macro that writes items in a way that it can't follow, and at `use other::*` if it can't list what that could bring.
4. **More examples.** `--examples` skips generic functions, types with private fields, and any crate with something set aside. It doesn't yet try to break a rule.
5. **Speed.** The same text is answered from `~/.cache/rox` in under 0.1 seconds. A change to `rattle.rs` drops those answers. New text takes one build of 4 to 6 seconds a round. `foresight.rs` keeps what each round took back, and builds the copies that would follow beside the first, so most edits need one or two builds. On a first check, it reads from the code who calls a function that has just lost its promise. It doesn't guess which functions lose theirs in the first round: a guess has to match that whole set exactly, and that turns on details such as `a / 2` and `a / b`. Functions that a macro writes aren't foreseen, because a check only learns of them on the way, and neither are the rounds of `--ends`.
6. **Setup.** `rox setup` downloads the prover's file, 158 MB, from `querygraph.github.io/rox`. That works on this Mac. Nobody has tried it on another machine, or on an Apple chip. Other projects download those two files too, so keep them there unchanged; put a new prover beside them.
7. **Sizes for recursion.** `--ends` can't take a measure for a function that calls itself.
8. **What stops the other crates**, in RESULTS.md. Most of it is Rattle's to fix. Trying crates that nobody has fitted Rox to finds the most: 20 of them led to four fixes, and 22 more to five.

## How it works

```
rox/src/  cli.rs → krate.rs    find the crate's files
                       check.rs      mark a copy, build, take back broken promises, repeat
                       rules.rs      translate //@ comments into AnTT, by type
                       source.rs     find functions, loops, attributes; map positions back
                       rattle.rs     run Rattle's proof steps in Docker, read its errors
                       explain.rs    turn a goal into a sentence
                       conditions.rs settle each cfg for the marked copy
                       memory.rs     remember answers by content
                       foresight.rs  guess the next rounds from the last check or the callers, to build them at once
                       rounds.rs     run many crates in shared builds
                       roxify.rs     make a copy of a crate that Rattle can check more of
                       without.rs    work out what to leave out along with something that Rattle can't read
                       written.rs    find what a macro's call writes, with expand.rs to fill in its rules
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
- A crate is proved when `theorem` and `typing` pass, which is what Rattle's `bazel/proofs.bzl` asks of a library. Rox runs `interface`, `contracts`, `theorem` and `typing`, with the words that `rox-dev pack` read from Bazel, and none of the steps that make machine code. All saved verdicts, 11 crates and 26 sample programs gave the same answers both ways.
- In the container, a crate's folder is named after a hash of all that goes into it. One run holds the lock at a time. Only what other crates read is kept, for the last 100.
- A function whose body is `loop {}` promises its callers nothing, and Rattle still checks what they do after the call.
- `main` takes `#[never_panics]`, but no clause about panics. A trait's impl takes no clauses at all.
- `println!` may panic, because writing the output may fail. Rox says so in one line.
- The default tactic needs `proofs/Lib.antt`. Invariants go in `proofs/Invariants.antt`, and a loop is named after its label, its `for` variable or the first variable of its condition.
- `#![targets("x86_64-linux")]` makes `usize` 64 bits. Without it, each goal must also hold for 32.
- In AnTT, unsigned subtraction stops at 0, so `rules.rs` refuses it.

### About this machine

- `rox-dev confirm --accept` saves every verdict that changed, and not only the one that you came for. Read all that it prints before you commit.
- The shell here is zsh, and `set -e` didn't stop a script there. Chain a commit to its checks with `&&`.

### Known gaps

- An impl is never left out alone. Its type goes too, or, for a built-in type, the crate's own trait with its name and its methods. Otherwise a call that stays could find another method. If a `use` could give that trait's name to another one, Rox stops.
- `source.rs` isn't a Rust parser. It decides what to list and where to mark. A mistake there should make Rattle refuse the copy, but a function made by a macro isn't listed at all.
- `conditions.rs` copies Rattle's table of `cfg` values. If a newer Rattle changes it, the marked copy could differ from the plain one.
- "Safe" comes from the untouched files, and "never panics" from the marked copy. An older edition's drop order could differ between the two.
- Two functions of one name in one place, `#[path]` modules and workspaces are untested.

## The containers

`rox-rattle-ID` runs the proofs, and Rox makes it from the packed file. It holds nothing that can't be made again. `rox-lab` is only for `rox-dev pack` and the first experiments. It has Bazel and a built Rattle, and its volume `rox-lab-cache` holds Rattle's library proofs, so don't delete that. The Docker disk is almost full, with about 6 GB left on 2026-12-22, so look at `docker exec rox-lab df -h /` before adding to it.

Colima shares only some folders of this Mac, and `~/src/rox` isn't one, so files are copied in. Changing that needs a Colima restart, which would interrupt other work.

## Publishing

On 2026-12-22 the user was asked whether and where to publish the prover's file, and answered "querygraph.github.io/rox" and "to publish files". So the public repository `querygraph/rox` has a branch `gh-pages`, with the file in two parts, a page, the licences, and the sources of BusyBox and musl.

Later that day the user said "MIT License, publish to the public rox repo", so `main` is there too, with its history. Then they said "then make it Apache 2 as well as Vox", so the licence is Apache 2.0. There is no release, no built program or VSIX, and nothing on crates.io or the Marketplace. Those still need the user's yes.

To publish a new file: run `rox-dev pack`, rebuild Rox, try it with `ROX_SITE=file://FOLDER rox setup`, then add the new parts to that branch and update its page. Keep the old parts, since a Rox that is out there asks for its own. If `BASE` in `rox-dev.rs` changes, the sources there have to change with it. Commit with GitHub's no-reply address.

## Constraints

- The user on containers: "yea reuse rattle and antt from rattle-build anywhere you need", and "we can stay in the Colima that's fine". So don't restart Colima, and don't stop containers that aren't ours: `rattle-build`, `vox-ox9-0nxaq3pg`, `antt-verify` and `antt-talmud`.
- `~/src/rattle` has the user's own uncommitted files. Mount it read-only and don't change it. `rattle/build/rattle` is the compiler, from Rattle 3237c1496, and took hours to build.
- Vox and its container belong to the other session now.
- Never edit the author's Rust file. Marks go in the private copy.
- Say what a proof covers: Rattle's build and not `rustc`'s, no stack or memory limits, and a research preview with known holes.
- Plain words, small modules, one implementation of each idea.
- A release, crates.io or a Marketplace listing needs the user's yes. This repository is public, so put nothing private in it.
- Commits end with a `Co-Authored-By` line for the model that wrote them.
