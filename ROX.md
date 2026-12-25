# Rox handoff

Updated 2026-12-24. Toward version 0.3.0 (not released; needs the user's yes): `--examples` now also tests an `ensures` that isn't proved, on random calls, and makes a panicking input simpler by shrinking it; a name that is a keyword of Rattle no longer costs a crate's types their `==` (`check.rs`, below). A trial over a real project was written up for its maintainers, and is kept outside this repo until they have seen it (see the trial bullet below). `rox roxify --repo FROM TO` copies a whole Git repository and changes each crate of its workspace where it lies (`roxify_repo` in `roxify.rs`), for projects that publish no crates; it is tested with a stand-in prover, and not yet tried on a real repository. `rox/examples/leaves.rs` now also asks `rustc` whether what is left of a crate means the same (it compares each function with every call resolved), and CI runs the checks that need no prover. Still open for 0.3.0: `--examples` for a crate that uses others (now refused), the end of a 564-crate dependency run, and trying the VSIX in VS Code. The last release is 0.2.1, which fixes a wrong answer about calls through a pointer (`through.rs`, below) and says more plainly what a report covers. Version 0.2.0 was the first release, and The Rox Guide on First Pair now sends readers to the latest release. It has a VSIX for Intel Macs, Linux and, untried, Apple chips. It fixes a fault in earlier source: leaving out an `impl` could quietly make a call mean another function (`needing.rs`). Rox also leaves out much less when it can't read a crate. It works out what a macro's call writes (`expand.rs`, `written.rs`), loses a name only where a `use` or a path leads to it, and checks two versions of one crate side by side. Without `libc`, `tokio` loses 1% of its text, where it lost 67%. `rox/examples/leaves.rs` asks `rustc` whether what is left still builds, for every crate and dependency of a big project: about 1,230 cases, of which some 1,040 build, 27 don't, and Rox stops at most of the rest. A copy that `rox roxify` makes keeps what Rattle can't read, unless that stops the whole check or `--smaller` asks for it to go. A report now also says which features and target it is about, and when a proof counts only for a build with overflow checks, debug assertions and `panic = "abort"`. Next: the macros that still stop it, the `ensures` of a sorted search (`contains` in `tests/files/each.rs`), why calls into `bytes` may panic, and procedural macros, which a copy could hold already expanded.

Since then:

- `grotto-prover`, in querygraph/grotto, now says which prover it is, gets it, checks it and starts it. rat uses the same crate. `rattle.rs` keeps only what Rox asks and how it reads the answer. `rox check` still downloads nothing by itself. The key of a remembered answer has `fingerprint()` in it, so another prover, or other code that starts it, drops the answers. Name a grotto commit from f25b105 on.
- `rox check PROJECT --crate NAME` checks a crate that a project uses, with that project's features and versions. The crate's files aren't touched, and needn't be complete enough for Cargo to test it. In a report, `sources` has the crate's own files and `workspace` has the project's. This came after 0.2.0.
- A macro that only hands on items, such as `cfg_rt! { .. }`, comes off in both copies (`unwrapped`). Inside such a call, Rattle finds no file for a module, takes no contract, and can only name the call when it refuses something in it. So `tokio` never had a marked copy that worked. Files are found through such macros too.
- A module of the crate is no longer taken for a function of the same name that another crate lost (`leads_to_module`). `use<T>` in a type is no import. A name that only macros get is no trait if none of those macros writes one with it.
- The traits of `std::os`, which Rattle mostly lacks, go with exactly their own methods (`OS_TRAITS`).
- `#![cfg(..)]` settles a whole file or module, and `extern crate core as std;` works in the marked copy. `log` then has answers about panics.
- A function with `#[instrument]` keeps its signature, and only its body is set aside.
- `rox check --build-scripts` (also `rox roxify` and `rox-dev copies`) has Cargo run the build scripts for Rattle's target (`scripts.rs`), and checks the code for the `cfg`s that they set and the files that they write. It needs `rustup target add x86_64-unknown-linux-gnu`. A report has them in `cfgs`, apart from Cargo's `features`. Inside Rox they stand together, as `cfg:name`.
- A macro without arguments that declares modules, such as `crate_root!()` of `serde_core`, is replaced by what it writes, on the same line. Before, Rox saw no function of `serde_core`.
- An error about a borrow counts for the body, even if Rattle reports it at the type that the function returns.
- `include!` of a file with code is replaced by that code on the same line, so every line keeps its number.
- **A trial on a real project (2026-12-24).** It was run and written up for the project's maintainers. The write-up and a patch are drafts outside this repo, and stay there until the maintainers have seen them. As evidence about Rox itself, on four dependency-free crates of that project, with the source unchanged, Rox proved between about 40% and 83% of each crate's functions never panic (345 of 469 together), and the keyword fix above was what raised the largest crate from 168 to 208 of 266. The build used is `rox-048fec6`, kept in `/Volumes/Apo/den/bin`. Keep the specifics out of this repo.
- A `use` of a name that Rattle's `std` lacks goes with what needs that name (`lacks`), if it is no trait or one whose methods Rox knows. This was the commonest stop: `mime`, `lazy_static`, `crossbeam-utils`, `allocator-api2` and `simdutf8` had no answer before.
- If Rattle refuses a place in a `macro_rules!` body, all that the calls of that macro write goes. `#![crate_name]` and `#![crate_type]` are dropped.
- What isn't public is lost only in its own crate (`Inside`), since `rustc` passes over it in others. A private `push` in `tokio` took every `vec.push(..)` of the crates that use it.
- If an impl such as `Default for A` goes, `A` also lacks what `impl<T: Default> Via for T` gave it, and `r.k()` could then find another `k`. So the methods of each impl that needs a lost trait go too, in every crate of the project (`needing.rs`). It goes by the words of the header. An impl counts only if its type and what its trait gets can still be there. That is not so if a lost word in them is surely a type of its own (`loses_type`). An alias or a constant can be another name for something that stays: without `libc`, `From<libc::c_int> for X` goes, and `X::from(5)` could take another `From`. So `X::from` goes then too. If a bare number could turn into another type that way, the type or the marker trait goes. This is why Rox stops at `aws-smithy-types` and at `hyper` without `http`: safe, but a place to win something back. Rules that let more impls go by themselves were tried and taken out again: they left 0.2% more, and reviews kept finding ways in which a call could quietly mean something else, 13 in all.
- A method is lost that way only if the type that lacks the trait could find another method of that name (`has_another`), and only in a crate that can have a value of that type (`reach.rs`). A value has to come from something that the crate names: a signature, a public field, a variant, an associated type or a macro. What is unclear counts as within reach. Such methods are in `needed` and aren't passed on, since each crate works out its own.
- A review found eight ways to get hold of a value that `reach.rs` didn't see, such as an associated type of an impl for `str`. A macro here can also be given a value of any type by the crate above, so a method that a macro names always counts. Each has a test in `only_what_is_within_reach`.
- A lost method is kept with the type that lost it. A call such as `Bytes::from(..)` that surely names another type isn't touched (`Given::loses`). An alias, a type parameter, a trait's name, or a name that a macro writes isn't sure. Two older faults went too: an impl that goes under another name of its type (`impl Default for Alias`), and a number that a function takes, whose type turns on an impl that went (`run(a, 5)` with `T: Sel<S>`).
- A field, the end of a range such as `0..len`, and a function such as `other::len` no longer count as a lost method `len`.
- If Rattle refuses what a macro writes, it can't say for which call. Then the check starts again with each call replaced by the items that it writes, on the same line (`laid_out`). Rox then sees the functions in them too. A call stays as it is if brackets or a macro's own names could matter.
- If two files have a macro of one name, a call means the one that stands before it in its own file. If Rox can't be sure, what both write is lost.
- What a macro got as a type or an expression can't be read apart by the macro that it is handed on to, as in `rustc`. Marks such as `<<` count as one.
- A reason names the word that took a function along, also if it stands in the header of its impl.
- A review of these changes found eight ways in which the text could quietly mean something else, such as a `cfg_attr` that chooses a macro's arm or a build script that ran for the wrong machine. Each is fixed and has a test.
- Four later reviews found some twenty more in what stays, mostly about which of several macros with one name a call means, and about what else needs a lost trait. Each is fixed and has a test. `std_methods.txt` lists the traits of `std` with their methods for `needing.rs`; `examples/std_methods.rs` writes it.
- **What makes a crate big for Rattle.** Its `contracts` step writes definitions for every method of every impl, inherited defaults too, and in each for every bound of every type parameter. `serde_core` has some 430 functions and 5,938 contracts: 885 MB, 10 to 26 minutes and 28 GB. No single place costs that. With 48 GB for Colima, two such steps at once were killed. Colima has 60 GB now, and with 64 or more, Linux on this Mac sees only 3 GB.
- **A check that is killed** leaves nothing behind: its job in the container holds an input open, and ends when that closes (`stoppable`).
- One step of one crate may take Rattle five minutes (`STEP` in `rattle.rs`). `--minutes N` allows more, proves one crate at a time then, and the report says so. A dependency that needs more counts as one without a verdict, and the rest is checked without it. Rox remembers that for a day. What a crate's `use`s and macros say is read once (`Heard`), since reading it for each macro call took minutes on a big project. Before, it ended the whole check after 15 minutes.
- **Late because of the others.** A run proves up to eight copies at once, each with 12 threads, so a step can pass its limit only because of the crowd: one of `libm` took over five minutes that way, and 83 seconds alone. Such a copy gets another turn alone, within the limit of the run (`LEVEL` in `rattle.rs`). At the first that is late even so, Rox stops trying. No crate that is really late has shown this turn at work yet: `byteorder` 1.5.0 was late even so, and got its answers with `--minutes 25` (131 of 157 "yes, if").
- **Tests in a macro's call.** If a macro is given nothing but tests, they stay without their bodies, since it may have no rule for nothing (`cfg_digit!` in `num-bigint`).
- **A crate below that is proved twice.** Rox remembers a proof that took longer with `--minutes`, but Rattle has to do it again for a crate that uses it. If that is late, Rox now says so and names the option (`hdrhistogram` with `byteorder`).
- **What stops a crate comes first.** When Rox can't leave out what Rattle refuses, the note now names the first refused place before the reason. For `typenum` it named only a macro, and rewriting that was for nothing: the cause is constants that depend on a type parameter.
- **`uses` in a report** lists the crates that the checked one uses, itself or through others: `name`, `version`, `source` (`crates.io`, `registry`, `git` or `path`), `changed` (its folder has ROXIFIED.md) and the lock file's `checksum`, if there is one. Answers may hold only with a changed copy: `num-integer` goes from 1 of 35 to all 35 with a changed `num-traits`. Procedural macros are listed too. Those of build scripts and tests aren't, and neither is where a folder or registry is.
- A report lists what a build script wrote under `generated`, with a hash of each file. Those aren't in the crate as it is published, so they aren't in `sources`.
- A report has the SHA-256 of the program that made it, as `program`, since two builds can have one version.
- The time limit of a step counts the clock, not the work. Another prover on the same machine can make a crate such as `bytes` run out of time, and Rox then remembers that for a day. Run one at a time when the answer matters.
- `rox setup` and **Check Setup** have the prover prove a small function. The editor can also list a whole file and open an example.
- A run in the prover that takes over 900 seconds ends with all its processes. Before, the rest went on and kept the lock, and the wait for a turn counted too.
- Several rules now cost less. An impl of `AsRef` or `AsMut` loses only its calls, and nothing if its type is lost anyway. A method that Rattle asks to delete, since it overrides a ready-made one, goes by itself; the answer then says that it assumes that both do the same. A macro's `T: $of` counts as a lost trait only if a call can pass one.
- Rox is surer which type a name means (`loses_type`): a file that has the type itself means that one, two types of one name are both lost if each file that has one lost it, and `use Kind::*` only gives variants.
- A bridge such as `impl<A: other::Alloc> Alloc for A` goes without taking `Alloc` along, if nothing here can have a value of a type with the other trait (`bridge.rs`). The conditions are strict: only the bridge names that library, no third crate names it or the trait, and it gives the trait only to its own types, pointers to them, or types that this crate never names.
- With these, functions with an answer went from 53 to 221 of 457 in `bytes`, 22 to 63 of 68 in `slab`, 35 to 80 of 107 in `once_cell`, 0 to 85 of 137 in `either`, and 546 to 554 of 3,083 in `tokio`. `hashbrown` as published has 173 of 691. A copy with its own small `Allocator` trait has 609 of 697, since Rattle has no type without a fixed size, such as `NonNull<[u8]>`.
- An `Index` by a range, such as `impl Index<Range<usize>> for Map`, goes without its type, if the type is the crate's own and has no `Deref`: `map[2..5]` then has no meaning, and can't get another. `K::eq(..)` with a parameter `K` means the trait of its bound, whatever other types lose. On top of the changed `hashbrown`, `indexmap` has 344 of 642 functions with an answer. The rest mostly needs its `Slice`, which has no fixed size.
- `impl<P> Stream for Pin<P> where P: DerefMut, P::Target: Stream` is written out, once for `Pin<&mut T>` and once for `Pin<Box<T>>` (`rox/src/pinned.rs`). Rattle's `Pin<P>` is another name for `<P as Pinnable>::Pinned`, so it has no impl for an open `P`, and the whole trait went with it. Leaving such an impl out alone would be a fault: Rattle then lets `p.poll_next(cx)` go on to the inner value without a word, where `rustc` refuses it. A `dyn` still does that, so each method has to hand on to the inner one and do nothing else. A report counts the functions of both. With it, `futures-io` has an answer for all 20 functions (18 "yes, if", see below), `futures-sink` has 22 of 24 functions with an answer and `futures-core` 16 of 28. Next there: `AssertUnwindSafe` lacks `Future` in Rattle, and takes `FusedFuture` along.
- **A fault in 0.2.0 and earlier, fixed in 0.2.1.** `impl<T: ?Sized + Own> Own for Box<T>` is also for a `Box<str>`. Rattle has no `str`, slice or `dyn` as a parameter, so there `b.own()` goes on to the `own` of `str` without a word, and Rox could say "never panics" of the wrong method. `&T` and `Rc<T>` were alike. Now `through.rs` finds each method that such an impl doesn't just hand on, in the crate and in all that it uses, and a call of that name is set aside. It applies to every check, also if Rattle refuses nothing. An impl for each `T: ?Sized` has `&str` for `T` in Rattle, which matters only for what tells the two apart (`TELLS_APART`, or a constant of theirs). `rox/examples/unlike.rs` lists such methods for a folder. We compared `clone`, `to_owned` and direct calls on `Box`, `Rc`, `Arc` and `Cow` of `str` and slices with `rustc`, and Rattle's own library does the same there.
- An `Index` whose body only indexes what the value derefs to, as in `&(**self)[index]`, goes alone (`is_index_of_target`). So does an impl of an own trait for `Path`, `CStr` or `OsStr`, or a `Box` of the last two, if no other trait could give that type a method of the same name, and `impl Display for dyn Own` that calls `Own::fmt`. `impl<'a, T: ?Sized + ToOwned> Own for Cow<'a, T>` is written with `T: Clone` (`cow.rs`), which is what Rattle's `Cow` needs. Before, it took `Serialize` and `Deserialize` of `serde_core` along.
- What a report didn't say, and now does. Rox writes an impl for each `Pin<P>` or `Cow<T>` for fewer types than the author did, so its functions are "yes, if" at best, and a note names them. The functions that a macro writes aren't listed, so a note names those macros. With `?Sized`, an answer is about types with a size only.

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

The core and COMMON.md live in the grotto repository, and change there by pull request. `editors/core` here is still a full copy; it should become a hashed one, as Vox has. The Vox session owns Vox's adapter. Neither session edits the other's repository, so send changes as text or a patch.

## Where it stands

All five milestones work on the cases below. `rox/` is a Rust crate with two programs: `rox`, and `rox-dev` for those who work on it. `rox-dev copies LIST FOLDER` runs `rox roxify` for many published crates. The source is public at [querygraph/rox](https://github.com/querygraph/rox), under Apache 2.0 as Vox is, and the prover's file is public too. The section on publishing says what isn't.

| Works, seen against real Rattle | Evidence |
|---|---|
| Safe, never panics, may panic, with the line and reason | `rox-dev confirm` compares every file in `tests/files` with `tests/expected.json` |
| Rules on functions, methods, modules, signed numbers and loops | `tests/files/rules.rs` and `tests/files/rules/` |
| What an `unsafe fn` requires, checked at each call, also in another crate. The first safety copy has no rules, and a second has them if there is a `requires` or if safety isn't proved without them. | `tests/files/requires.rs`, `tests/files/uses/app` |
| Rules about all elements or some, proved for filling, searching and finding the largest | `tests/files/each.rs`, `elements_in_rules` in `rox/tests/all/reading.rs` |
| Setting aside a function that Rattle can't read, and checking the rest | `tests/files/aside.rs`, with callers that go wrong only after the call |
| An input that panics, with `--examples`, found by running the code under limits, first on fixed values and then on random ones that are made simpler | `rox/src/examples.rs`, `rox/src/examples/tape.rs`, `rox/tests/all/examples.rs` |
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

## The guide

`site/` is the page at https://querygraph.github.io/rox/, which takes a reader to a first answer. `rox/tests/all/site.rs` holds it to the version in `Cargo.toml`, the prover and the guide. To publish it, copy `site/` over the `gh-pages` branch after the release is out. **Never remove the `rox-rattle-*` files, `licenses/` or `source/` there:** `rox setup` of every released version downloads the prover from that address.

[GUIDE.md](GUIDE.md) is The Rox Guide, and [FIRSTPAIR.md](FIRSTPAIR.md) says how to build and publish it. A test compares its listings with `examples/guide`, and `cargo run --release --example guide` compares what Rox prints with what the guide shows. Run both before a release.

## Do this next

The user asked on 2026-12-22 for a demo on a realistic project, and named Tokio. The choice is [mini-redis](https://github.com/tokio-rs/mini-redis), the Tokio team's teaching project. Rox reads `async` code, but nothing in `tokio` or `bytes` yet. `bytes` is first, since both need it.

The aim is now coverage: all of Rust, or its most common subset. GOAL.md has the numbers. First measure the most downloaded crates in order, then fix what stops the most functions. Procedural macros matter most, since `serde` and its like use them, and Rattle has none. Expanding them before Rattle reads the code is the idea to try.

The user then asked, on 2026-12-22, for the option to rebuild a crate for Rox on demand, if it is open source, in place of giving up on it. `rox roxify NAME` in `rox/src/roxify.rs` does it. Next for it: run a crate's own tests on the copy, rewrite more kinds of unsafe code, and expand macros in the copy. The copy keeps the original's version, because Cargo ignores a patch with another version if the lock file names the original.

The VSIX has a program in it, so there is one for each platform. `node editors/vscode/build.ts darwin-x64 darwin-arm64 linux-x64` makes all three, once `rustup target add` has got `aarch64-apple-darwin` and `x86_64-unknown-linux-musl`. It takes this machine's paths out of the programs. In VS Code, only `darwin-x64` has been tried. The program for Linux runs on a bare Debian. Nobody has tried the one for Apple chips, where Docker has to imitate an x86-64 processor with AVX2.

1. **Keep the core in step with Vox.** Tell its session each commit that changes `editors/core`. Vox still has to read `approved-rules-1` in its command. A row for who relies on a changed rule is next.
2. **Two crates still give nothing.** `either` has impls on `Either` itself that a macro writes. Leaving them out would take the type along, and so the whole crate. `unicode-ident` needs a proof for `get_unchecked`.
3. **Leave out less.** `rox/src/without.rs` mostly compares words. It stops at a macro that writes items in a way that it can't follow, and at `use other::*` if it can't list what that could bring. When Rox works out what a macro's call writes, it doesn't see a comment such as `/// this` as an attribute, though the compiler does. And `needing.rs` doesn't see what this crate gives a macro of another crate that writes both a trait and an impl for every `T: $b`.
   `serde_core` as published has a verdict for only some 36 of its 420 functions. In a changed copy with fewer impls for tuples and arrays, 290 of 461 are "yes, if", and 234 of 354 without `std` and `alloc`. Each took over three and a half hours, with one step at 19 GB. For most of the rest, Rattle can't yet make a proof for generic methods that lead back to themselves. Checked in two parts, the smaller copy with `std` gave each function the same answer as in one piece: one part without the impls of `Deserialize`, 249 functions in 57 minutes, and one without those of `Serialize`, 325 in 79. In one piece it took 212. So the whole crate can be checked in parts, and many crates that are too big for Rattle with it. That is one crate and one cut. Before Rox may do it by itself, it has to show that no call means something else in a part.
   `target_env` is `gnu`, as for Cargo. Rattle takes it to be empty, so Rox settles it in both copies, and what stays in a macro asks for `target_abi` instead (`env_as_abi`). `libc` is then read with its glibc part, and Rox writes `unsafe` before a foreign block, and keeps a `use` that brings in a module as well as a lost function (`sigaction`). That gives `libc` its first answers: 87 of 131 "yes, if". Rox also shortens `#[::core::prelude::v1::derive(..)]`, which Rattle does not know. One lost item of a call such as `f! { .. }` goes by itself if the macro writes each item alone (`lose_parts`). For code in such a call, Rattle gives the place of the call and names the function in its message, so Rox sets that one aside (`named`). What is left is Rattle's own limit: 22 functions need `siginfo_t`, which holds a `union`, and `epoll_event` is `repr(packed)`. Rattle has neither. Only a hand copy with enums, as for `memchr`, could change that. Crates that use `libc` have to hear which of its names are gone: a `pub use x::*` that goes records them (`all_of`), and a module that comes through a `*`, a `use` or several `super` is known as one (`passed`). `socket2` went from 42 to 182 of 337. For `memchr` there is a hand copy with enums for unions: 200 of 251, as fast as the original, its vector code kept on purpose. A hand copy of `log` without `static mut` has 221 of 237. Rattle takes `DebugSet` and `DebugList` for one type, so an impl for each overlaps; `is_never_made` loses only those impls if nothing here can have such a value. Hand copies of `num-traits`, `shlex`, `percent-encoding` and `same-file` have a plain "yes" for every function, after one or two small changes each
4. **More examples.** `--examples` skips generic functions, types with private fields, and any crate with something set aside. An `ensures` that isn't proved is tested on random calls: `rules.rs` also writes it as Rust that says yes, no or nothing, and only a sure no counts (`Prop::run`, `Sure` in `tape.rs`). A `forall` is tried for the first 34 numbers only, so it never counts as held, and an `exists` never as broken. Still to do: `requires`, loops, and breaking a function on purpose to show that a rule isn't too weak. From Vox (its commit 5664ba40): a parameter that is a closure can be tried as constant functions and ones that differ at one value; and where Rattle can't take a closure or an `Fn` bound, a private copy of the callee for each closure, with its body in it and what it captures as parameters, reports an overflow inside the closure at the caller. Four more from Vox (its 0.7.0 handoff, 2026-12-24), not tried: (1) guess a limit for each integer inside a tuple, record or `Option` from sample runs and keep the ones with a proof, which fits a fold with a struct accumulator; (2) when a guessed clause fails, note it, assume it, and carry on, so one round finds most wrong guesses instead of one each round (Vox says this halved its rounds, so it may suit `foresight.rs`); (3) a made-up closure in a counterexample should be able to depend on any one of its arguments, not only the first; (4) for a comparator passed to a sort, prove the laws that hold for any comparator once, and order laws only where the comparator's code is known.
5. **Speed.** The same text is answered from `~/.cache/rox` in under 0.1 seconds. An answer is kept under a hash of the prover and of all that Rox sends it for the crate (`kept` in `memory.rs`), so a change to `rattle.rs` that sends the same keeps every answer. If Rox reads the reply in another way, raise `ANSWERS` there; a test says so when `rattle.rs` changes. Answers from before this count while `rattle.rs` stays as it is, and are kept again under the new name when they are read. New text takes one build of 4 to 6 seconds a round. `foresight.rs` keeps what each round took back, and builds the copies that would follow beside the first, so most edits need one or two builds. On a first check, it reads from the code who calls a function that has just lost its promise. It doesn't guess which functions lose theirs in the first round: a guess has to match that whole set exactly, and that turns on details such as `a / 2` and `a / b`. Functions that a macro writes aren't foreseen, because a check only learns of them on the way, and neither are the rounds of `--ends`.
6. **Setup.** `rox setup` downloads the prover's file, 158 MB, from `querygraph.github.io/rox`, and then has it prove a small function. That works on this Mac. Nobody has tried it on another machine, or on an Apple chip. Other projects download those two files too, so keep them there unchanged; put a new prover beside them.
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
                       needing.rs    find what needs a trait that some type has lost
                       reach.rs      find which types of other crates some code can have values of
                       setup.rs      see whether the prover works on this machine
                       written.rs    find what a macro's call writes, with expand.rs to fill in its rules
                       pinned.rs     write an impl for each `Pin<P>` out for `&mut` and `Box`
                       through.rs    find calls that Rattle takes through a pointer to another method
editors/core           the editor, with nothing about a language
editors/vscode         the Rust adapter, the VSIX and its tests
```

Two crates are built each time. One is the author's files as they are, which decides "safe". The other is a private `.rt` copy with `#[never_panics]` on each function, or the clause that its rule gives.

**The idea that matters most.** Rattle checks a function against its callees' promises. If `midpoint` breaks its promise, its caller still looks fine. So an error list alone overclaims. Rox takes back each broken promise and builds again, and claims only what one passing build proved. Never shortcut this.

### Facts about Rattle that took work to find

- A `.rs` file can't hold a contract or a mark. A `.rt` file with `#![dialect(Rust)]` can, and is otherwise the same language, but it has no `cfg` except `cfg(test)`.
- Mark functions one at a time. The crate-wide `#![never_panics]` also marks closures, whose clauses need the body rewritten, and refuses pattern parameters.
- `#![total(derives)]` covers derived impls, and `#[partial]` opts a type out. But a type with no derive takes no mark, and one that holds itself then needs a size for its drop. So Rox falls back to `#[never_panics]` on each type with a derive. That mark in turn refuses a type with a macro's derive, such as `Debug`. A type marked with both `#[partial]` and `#[never_panics]` is refused in the same way, so a type that holds itself still loses its `==`. A name that is a keyword of Rattle, such as a trait's `ensures`, no longer sets off that fallback: in Sail's `sail-plan-core` it had cost 88 types their `==`, and 208 functions in place of 168 of 266 now never panic.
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

- **Idea from Vox, not tried:** `1 + count(rest)` over a `Box` list can't overflow, since each node takes memory. A function counts if it returns at most the length plus a constant. A count that is carried along is only safe if every outside call starts small, and a selection of functions can hide such a call. Not for `Rc` or `Arc`, which can share parts, nor for a `Vec` of zero-sized elements. Vox does this now for its lists, by trying a fixed series of laws for each count: `go n l = n + go 0 l`, two counts that are equal, `f (a ++ b) = f a + f b`, and `f` of a reversed or mapped list. It uses a law from left to right only, and where its whole left side already occurs. Its bound of 24 bytes for a cell doesn't hold here: elements of a `Vec` can have no size, and an `Rc` shares parts. Vox also has laws for what a loop carries along: a list that only grows (`go acc l = go [] l @ acc`), and a truth value that never changes back (`go found l = found || go false l`). `simp` can't find an argument that a function only passes on, so such a rule has to be given its values. A carried maximum follows `go m l = max m (go start l)` only if `m` isn't below the start.
- **Four more from Vox (2026-12-24, later), not tried here:** (1) merge sort and quicksort end without a step limit if the splitting function gets three guessed rules for each list that it returns: no longer than the argument, shorter if the argument has at least 1 element, and shorter if it has at least 2. Keep those with a proof; lengths are natural numbers, so nothing overflows. (2) For a law about a function that ends by counting steps, make the law the `ensures` of a copy of the function that also passes on the law's other variables, so that the proof can use it for the calls inside. (3) To choose an earlier law in a proof, rank an instance by the calls that it covers minus those that it would add, without calls whose arguments are unknown; on 60 random sorts Vox went from 3 to 29 proved of 40 true laws, and proved no false one. (4) Samples for counterexamples should have every one-element list and a few mixed lists of 4 and 5, since a sort that forgets one half needs 4 elements to go wrong. The fixed values of `--examples` stopped at 3 elements; `lists` in `examples.rs` now adds one list of 4 and one of 5 mixed elements. Every one-element list is not done: only the first two values are tried alone.
- **Two more from Vox (2026-12-24, evening), not tried here:** (1) before saying that a function needs a proof that it ends, run it on likely inputs and keep the arguments of its unfinished calls; if one repeats, show that input as a call that never ends. This is right only for a function with no outside state, on inputs that meet its `requires`, comparing calls of the same function only; and such an example must be marked so that nothing runs it again natively. (2) When making a number smaller, try the constants of the program itself after 0, 1, -1 and 2 and before the limits of the type; Vox then showed 10000 where it had shown the largest integer. The second fits the shrinking in `examples/tape.rs`.
- **One copy of each crate in a build (2026-12-25).** A crate whose marks fail offers its plain copy for marked builds too, and that copy is built on the plain copies of what it uses. Another crate could bring the marked copy of the same crate, and Rattle then refuses the build: "the outputs of the lower steps of the build disagree". Every crate of a large workspace failed this way. `agree.rs` now takes such a crate back to its plain copy. This loses marked knowledge of those crates; trying the plain text on marked copies first would lose less, and is not done.
- **Three more from Vox (its 0.7.0 handoff, 2026-12-24), for functions that take two lists apart together, like `merge` or `zip`:** (1) its AnTT takes lexicographic clauses directly, so `merge (x∷a) (y∷b)` may call `merge a (y∷b)` and `merge (x∷a) b` with the unchanged argument's pattern rewritten, and needs no step counter; if Rox ever wrote two-slice loops as recursion, the same would hold. (2) For the induction, take the cases from the arguments the property really passes, met with constants (`merge a []`), repeated variables, and a second call's cases (`zip a b` against `zip b a`). (3) Matching a property's nested calls against the calls on a path is exponential — Vox's ran minutes on one long law, and a budget of 20,000 steps fixed it while no recorded proof needed 200; worth a budget if Rox grows a similar search (it has none today, since it runs code rather than searching proofs).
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

Later that day the user said "MIT License, publish to the public rox repo", so `main` is there too, with its history. Then they said "then make it Apache 2 as well as Vox", so the licence is Apache 2.0. On 2026-12-23 they said yes to version 0.2.0 as a GitHub release, with a VSIX for three kinds of machine. There is nothing on crates.io or the Marketplace. Those still need the user's yes.

To publish a new file: run `rox-dev pack`, put `_build/prover.json` into grotto's `prover/` by pull request, name that commit in `rox/Cargo.toml`, rebuild Rox, try it with `ROX_SITE=file://FOLDER rox setup`, then add the new parts to that branch and update its page. Keep the old parts, since a Rox that is out there asks for its own. If `BASE` in `rox-dev.rs` changes, the sources there have to change with it. Commit with GitHub's no-reply address.

## Constraints

- The user on containers: "yea reuse rattle and antt from rattle-build anywhere you need", and "we can stay in the Colima that's fine". So don't restart Colima, and don't stop containers that aren't ours: `rattle-build`, `vox-ox9-0nxaq3pg`, `antt-verify` and `antt-talmud`.
- `~/src/rattle` has the user's own uncommitted files. Mount it read-only and don't change it. `rattle/build/rattle` is the compiler, from Rattle 3237c1496, and took hours to build.
- Vox and its container belong to the other session now.
- Never edit the author's Rust file. Marks go in the private copy.
- Say what a proof covers: Rattle's build and not `rustc`'s, no stack or memory limits, and a research preview with known holes.
- Plain words, small modules, one implementation of each idea.
- A release, crates.io or a Marketplace listing needs the user's yes. This repository is public, so put nothing private in it.
- Commits end with a `Co-Authored-By` line for the model that wrote them.
