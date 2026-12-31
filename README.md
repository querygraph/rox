![A rat with a yellow stone rides a rattlesnake across the moon over Berkeley, while a robot, a man and an alien watch from a balcony](cover/rox-headboard.png)

# Rox

Rox checks claims about programs as you edit them. Try a [lesson in VS Code](editors/continuous/EXTENSION.md). Prove a claim, change one line, inspect the counterexample and replay the proof after the repair. A person can review a statement in the editor. An agent can check the same project from the command line.

**[Install one language](INSTALL.md)** · [Four example projects](examples/lessons/) · [The Rox Guide](GUIDE.md) · [Rox and Rat](UNIROX.md) · [Roadmap](ROADMAP.md#unirox-roadmap)

| Lesson | What you check | What you rely on |
| --- | --- | --- |
| Rust | Can splitting a bill divide by zero? | Rattle’s build of the code and AnTT. Rattle has known soundness gaps. |
| OxCaml | Does a $50 order ship free? | [Vox](https://github.com/querygraph/vox) translates OxCaml’s typed output to a model. |
| Blood | Does a ring index stay in range? | Box reads part of Blood and proves a contract about its model. |
| C++ | Do two functions pack words into the same key? | Lox and Box translate the functions. Only the supplied [`FK::under` example](examples/lessons/cpp/bridge/under.cpp) and its shift edit are in scope. |

The four lessons use the 0.3.0 extension. The 0.2.1 extension checks Rust. Use the [release list](https://github.com/querygraph/rox/releases) to see what is available for your computer.

Rox uses Rat to run the [project commands](UNIROX.md#project-commands-on-the-integration-branch) and keep the evidence. For example, `rox list-claims examples/lessons/cpp --json` lists the claims that Blood and C++ share. [COMMON.md](COMMON.md) explains the shared ideas and [GOAL.md](GOAL.md) describes the longer-term work.

**Can an agent weaken a contract and still pass?** A prover can accept a weaker statement. Export human approvals, protect them from the proposed edit and run `rox check . --require-reviewed approvals.json` on the whole project in CI. The [Blood test](rox/tests/conditional.rs) proves both `r > n` and `r >= n`. Only the approved one passes that job. [A change of compiler](UNIROX.md#what-happens-when-a-compiler-changes) can also make the old proof inapplicable.

[Prakalp Choubey](https://x.com/ChoubeyPrakalp) asked whether reviewers can see the old and new `ensures` clauses side by side. The [VS Code review guide](UNIROX.md#review-a-statement) shows how to compare statements against a local approval or a trusted export. You can also compare an unsaved `requires` clause or an unfinished proof with the file at your last local approval.

## Check a Rust file

```
$ rox check bank.rs
  ! midpoint   safe, may panic
      line 25: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
```

You don't change the file or write a proof. The first check of a small file takes 10 to 30 seconds, and asking again about the same text takes a tenth of a second. `--fresh` proves everything again. `--json` prints a report for other tools. The exit status is 0 if every function is proved safe and never panics, 1 if not, and 2 if the file couldn't be checked.

## What the Rust verdicts mean

| Rox says | Meaning |
|---|---|
| safe | Rattle proved that the function has no undefined behavior, for callers that keep to its types |
| never panics | Rattle also proved that it can't panic, along with everything it calls |
| may panic | Rox couldn't prove that it doesn't. The line may still be fine. |
| not confirmed | No build passed, so Rox claims nothing |
| safe if those set aside are | Rattle couldn't read or prove some other function. Rox took it to be safe and checked the rest. |

A generic function's "never panics" assumes the same of its type parameters' methods. None of this covers running out of stack or memory. Functions that never return are covered only by `--ends`. The proof is about Rattle's build of the code, not `rustc`'s, and Rattle is a research preview with known holes.

The proof is about a build where an overflow panics, `debug_assert!` runs and a panic ends the program. **Cargo's `dev` and `release` profiles aren't such builds.** `release` lets overflows wrap and leaves out `debug_assert!`, and both unwind after a panic. Safe Rust has no undefined behavior in any build. But unsafe code that counts on one of the three can be proved safe and still go wrong in yours, and so can an `ensures` when an overflow wraps. The report says when that matters. To run what was proved, put this in the `Cargo.toml` of your program:

```toml
[profile.release]
overflow-checks = true
debug-assertions = true
panic = "abort"
```

## Rules

Write a rule in a comment right above a function or a loop. `rustc` ignores it.

```rust
//@ panics only when account.balance + amount > u64::MAX
//@ ensures new(account).balance == old(account).balance + amount
pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}
```

| Rule | Goes above | Says |
|---|---|---|
| `//@ panics only when C` | a function | If `C` is false, it doesn't panic. Rox then checks each caller against `C`. |
| `//@ requires C` | an `unsafe fn` | Its callers have to see to `C`. Rox proves the function safe if `C` holds, and checks each call. |
| `//@ ensures C` | a function | `C` holds whenever it returns |
| `//@ invariant C` | a loop | `C` holds each time the loop's condition is tested |
| `//@ decreases N` | a loop | `N` falls on each turn, so the loop ends. Only `--ends` reads it. |

A condition looks like Rust, but its numbers are exact, so `a + b` never overflows.

- It can use `&&`, `||`, `!`, `==>`, comparisons, `+`, `-`, `*`, `u8::MAX` and its like, fields and `.len()`. An unsigned number can be divided by one that you write out.
- `forall|i| C` says `C` for all whole numbers `i` from 0, and `exists|i| C` for at least one, as in `forall|i| i < v.len() ==> v[i] <= result`. `C` goes on as far as it can, so put brackets around the whole to end it sooner.
- `v[i]` is an element of a slice, an array or a `Vec`, if that is a number or a `bool`. Nothing is proved by reading past the end: there, a comparison counts as whichever makes the rule harder to prove.
- `result` is what the function returns. For a `&mut` parameter, say `old(x)` or `new(x)` in `ensures`.
- `requires` is only for an `unsafe fn`. Safe code may call any other function with any value, so say when that one panics. What `ensures` and `invariant` say can help to prove that a call is safe. Code that Rox doesn't check has to meet `C` too, and nobody tells it.
- An unsigned subtraction isn't allowed, because it could go below zero. Write `a + b == c` in place of `a == c - b`.
- If the invariants of a function don't hold together, Rox tries them one by one. It keeps those that hold, and says which don't.
- In an invariant, Rox takes a variable for `usize` unless its `let` gives a type, as in `let mut n: i32 = 0`.
- With `--examples`, Rox also looks for an input that makes a function panic, such as `midpoint(1, 0)`. It builds a private copy with your `rustc`, with overflow checks on as in a debug build, and runs the functions that may panic on small and extreme values, and then on random ones. It makes a random input that panics as simple as it can, such as `below(-1001)`. It also tests an `ensures` that isn't proved, and shows a call that breaks it, or says "tested, not proved". **This runs the code**, so Rox does it only if you ask, only if the whole crate is proved safe, and never if the crate names files, the network, processes or foreign code. On a Mac, the run can't write files or connect. Finding nothing proves nothing.
- With `--ends`, Rox also says which functions always end. It asks that only of a function that never panics, so one that panics only when its rule says gets "ends not confirmed". It guesses what falls on each turn from a `while`'s condition, so many loops need no rule. In `decreases`, an unsigned subtraction stops at zero.
- Several rules of one kind above a function: each `ensures` must hold, and a panic has to meet one of the `panics only when`.
- A method in `impl Trait for T` can't have a rule, because Rattle takes none there.

## VS Code

Follow [Install Rox in VS Code](INSTALL.md#install-rox-in-vs-code) and run **Rox: Check Lesson Setup**. Pick one language to open the walkthrough or read the setup steps for a missing tool.

To check a separate Rust example, use these commands.

1. **Rox: Check Setup** downloads the prover, has Docker unpack it, and sees whether it can prove a small function on your machine.
2. **Rox: Open an Example** gives you a file to try things on.
3. Click **Verify** above a function, or choose **Rox: Verify Every Function in This File**.

You can approve a rule once you have read it, and Rox tells you if it changes.

The settings `rox.ends`, `rox.examples` and `rox.buildScripts` do what `--ends`, `--examples` and `--build-scripts` do.

**Export Approved Rules…** writes your approvals to a file that you can commit. `rox check src/lib.rs --approved rox-approvals.json` then fails on any machine if a rule isn't the one that was approved. The editor never takes an approval from that file.

To make the VSIX yourself, run `npm ci` in `editors` and then `node editors/vscode/build.ts`. It ends up in `_build/`.

## For other programs

`rox check PATH --json` prints all that Rox found. `rox verdicts PATH` prints less of it, in a form that Vox writes too: one of five verdicts for each function, what was asked of it, and what stands in the way if it isn't proved. It takes the options of `rox check`.

| Verdict | For Rox |
|---|---|
| `proved` | safe, and it never panics, or only when its rule says. With `--ends`, it also ends. |
| `partial` | safe, but it may panic or may not end, or it is safe only if those set aside are |
| `refuted` | a call that Rox ran breaks an `ensures`. Rox runs code only with `--examples`. |
| `open` | not proved safe, or a rule isn't proved |
| `unknown` | not confirmed |

A file is named from the folder of its package, as in `src/lib.rs`. A function that waits for another crate names it under `waitsFor`. [COMMON.md in grotto](https://github.com/querygraph/grotto/blob/main/COMMON.md) describes the form, which is called `verdicts-1`.

Both commands end with status 0 only if every function is proved, with 2 if there is no answer, and with 1 otherwise.

## Continuous proving from source

**Try a proof that crosses two languages.** In the combined extension, run **Box → Try the Blood and C++ Proof**. In the terminal, follow [the same example with Box and Lox](box/README.md#prove-a-function-and-check-it-again). Change the shift from 32 to 31 in Blood. Both compiler bounds checks still pass, but `pair(1, 0)` breaks the result guarantee. Make the same edit only in C++ and Box keeps the independent Blood questions proved while the agreement with C++ reopens.

`rox work FILE` and `rox compare BASE NOW` accept native `rox-check-1`, `box-check-1`, `box-antt-1` and `lox-assessment-1` reports as well as portable `verdicts-1`. Match the tool, format and selection for comparisons. Native reports let Rox check additional details against the portable answers. These commands read existing evidence. Replay with the originating tool before relying on it. If Rox refuses an input, inspect `refused` and `verdicts_error` in `rox check --json`. Such a run cannot produce a complete portable answer.

**Archived C++ contracts.** Older Lox builds could give a name such as
`u32` a different meaning in an inline rule and in the program. Rox shows
**Lox version unknown** when an assessment omits its producer version.
For an old or unidentified Lox, `rox work` marks an inline proof and its
questions `unknown` with the reason **to be repeated**. It preserves
counterexamples and assumptions. `rox compare` returns exit 2 with
`passed: false` and a reason in `withheld[].message` for each affected
side. It excludes that function from the gain and loss counts. A bare
Lox `verdicts-1` export also lacks the producer version.

For an inline proof, keep the full assessment with `lox.version` 0.1.1
or newer and `lox.commit` identifying the build. A null commit displays
**commit unknown** and permits local review only. The Den and a new joint
pin require an identified commit. A separate `Spec` equality uses a
different rule reader. Even with no open work, a C++ proof can rely
on assumptions. See `scope.proved_under` in `rox work` or **proved
under conditions** in the editor for the function and its premises.

A conditional theorem can hold even if no input meets its precondition.
When Box cannot establish whether any input qualifies, `rox work` keeps
the answer **unknown** with Box’s reason, even if both kernels checked
the term. Some older Box reports list the same uncertainty under
`given` and label the term proved. Rox marks those proofs **to be
repeated**. Comparing against one returns exit 2 and lists the affected
side under `withheld`. See the [two reports for the same Blood
source](rox/tests/unirox/README.md#box-and-the-existence-of-an-input).

Use the 0.3.0 command or build it from this checkout. The [editor commands](editors/vscode/README.md#review-and-replay-in-a-source-build) use the same readers.

Keep a separately reviewed baseline outside the candidate checkout. A check with open questions can still provide a report. Preserve its exit code for your proof policy.

```sh
result=0
rox check . --fresh --json > candidate.json || result=$?
case "$result" in
  0|1) rox work candidate.json > jobs.json || exit 2 ;;
  *) exit "$result" ;;
esac
rox compare "$BASELINE" candidate.json
```

- **Select work.** `rox work` reads one saved report or `-` for standard input. Each `rox-work-1` item carries the questions to preserve, open questions, assumptions, waits and reasons. The digest identifies the exact input bytes. Local checks also provide source hashes, promises and verification settings. Keep these private for local projects. The list can be empty even if a tool saw no functions.
- **Review a change.** Paired `rox-check-1` reports include the selected functions as `verdicts-1` when their paths are portable. Rox regenerates those verdicts before using them. It checks the recorded tool, target, features, dependencies, generated files, workspace and options for agreement. Source edits are expected. The `review` array lists changed, added and removed explicit promises. Exit 1 means lost proof or review needed, 2 means unusable comparison. Exit 0 allows pre-existing open work. Run `rox check . --fresh --require-reviewed rox-approvals.json --json` separately for full proof and approval coverage.
- **Review a dependency.** Save `rat info rox:percent-encoding@2.3.2 --functions --json` and pass the result to `rox work`. Two portable reports from one tool can also be compared. This compares exact names and questions only. The caller must establish build comparability and approval separately. Box site checks cannot establish a whole Blood function.

For a Rattle library, use a Rat build that supports replay receipts and recheck input hashes. Supply a trusted shelf, package, version and minimum observation time in Unix seconds.

```sh
rat den replay "$SHELF" "$NAME" "$VERSION" --json > replay.json || exit $?
rat info "$NAME" --json > history.json || exit $?
rox status replay.json history.json --since "$MIN_TIME"
```

`rox-status-1` separates admission, the latest attempt, the last conclusive answer and the last success matching the replay. Exit 0 requires an unwithdrawn release, a fresh uncached library replay and matching latest success. The optional cutoff applies to replay start and latest observation. An unfinished attempt leaves the previous failure visible. A missing observation, unrecorded inputs, extra axioms, unproved modules or a different revision cannot pass. Exit 1 means the evidence does not meet that policy. Exit 2 signals unusable input.

These offline readers trust their input files. They cannot authenticate a shelf, detect a rolled-back history, reconstruct missing Cargo configuration, establish equivalence of rewritten rules or certify a consumer, its tests or its executable.

To exercise the local history reader with real proofs, run `node rox/tests/replay.ts ROX RAT DEN` with paths to both binaries and a Den checkout containing `orleans_nat` 0.1.0. This opt-in test needs Docker and Rat’s Rattle library. It copies the index and archive into a temporary shelf, rechecks with normal and one-second timeouts, and withdraws only the temporary release. It expects a one-second proof to time out.

## Setup

The command-line Rust path needs [Docker](INSTALL.md#set-up-docker) and a [Rust toolchain](INSTALL.md#rust-and-rattle). From this checkout, install the locked version of Rox and run setup once.

```
cargo install --locked --path rox --bin rox
rox --version
rox setup
```

It downloads one file of 158 MB from [querygraph.github.io/rox](https://querygraph.github.io/rox/), checks it, and has Docker unpack it, which takes 1.4 GB. The file has [Rattle](https://github.com/anthropics/rattle), its proved library and its logic. After that, a check needs no network, and the prover has none. To use a copy that you have, put it in `~/.cache/rox`, or set `ROX_RATTLE` to its path. `ROX_SITE` names another place to download from.

To make the file yourself, build Rattle in `../rattle`, which takes hours, run `tools/lab.sh start`, and then `cargo run --release --bin rox-dev pack` in `rox/`, which also needs `zstd`. The Rust prover runs on x86-64 Linux. On Apple silicon, Docker needs emulation. **Rox: Check Setup** or `rox setup` tests the prover on your machine.

## Limits

A crate can have several files, and it can use other crates. Rox asks Cargo for the exact versions and features in the lock file, checks each of those crates first, and then yours against what was proved about them. It writes nothing in your project and downloads nothing, so run `cargo fetch` first. The first check of a new dependency can take minutes, and after that it is remembered.

- Rattle can't read many published crates, such as `serde`, `serde_json` and `anyhow`, and it has no procedural macros. Rox leaves out what needs such a crate, and checks the rest. A function that only uses one in its body is set aside. A type or a function that has one in its header is left out, with all that needs it in turn.
- An item of your own crate that Rattle can't read, outside a function's body, is left out in the same way, with all that needs it.
- Rox leaves out too much rather than too little, so that the rest can't quietly mean something else. Where it can't tell, as with a macro that writes items in a way it can't follow, it stops and says so.
- Two versions of one crate are checked side by side, and a crate that you rename goes by your name for it.
- Build scripts aren't run, and Rox says so when there is one. Then a `cfg` that one sets counts as off, so Rox can look at other code than what you build. `rox check --build-scripts` has Cargo run them first, for x86-64 Linux, and checks the code that they choose. That runs code of every crate your project uses, as `cargo build` does.
- Features are those of `cargo metadata`, which can include ones that only your tests turn on. The report from `--json` lists them, the target that it is about, and under `uses` the crates that the answers rest on, with their checksums.
- `--examples` doesn't run a crate that uses others yet, and `--ends` counts a call to another crate as one that may not end.
- Version 0.2.0 can say "safe" or "never panics" about the wrong method. If a crate has `impl<T: ?Sized + Own> Own for Box<T>`, or one for `&T` or `Rc<T>`, that does more than call the inner value, Rattle takes a call on a `Box<str>`, a slice or a `dyn` to the inner method, where `rustc` takes the outer one. 0.2.1 sets such calls aside, so check again what an earlier version called safe.

Test code is left out.

## Crates that Rattle can't read

When a crate that you use stops Rox, make a copy of it that Rattle can check:

```
rox roxify slab
```

The copy is of the exact version that your project uses, in `roxified/slab`. Rox then shows the lines for your `Cargo.toml`, which make Cargo use the copy. So `rustc` builds the same code that was proved. Rox doesn't edit your `Cargo.toml` itself, and you can leave the lines out again at any time.

- An unchecked operation, such as `get_unchecked`, becomes a checked one. Where the original has undefined behavior, the copy panics.
- Whatever else Rattle can't read stays, if Rox can set it aside and check the rest.
- If it can't, Rox removes the method, function, `impl` or macro's call that stops it. A method goes first if its trait has a default for it, as with `clone_from`. With `--smaller`, Rox also removes what it could set aside. It does either only if more functions get an answer than are lost. Code that needs what was removed doesn't build, or could in rare cases find another method, so run your tests. An `impl Drop` or `!Send` never goes, and nor does a macro call that may write anything but an `impl`.
- `rustc` has to be able to build the copy. Checking that runs the build scripts of the crate and of what it uses.
- `ROXIFIED.md` in the copy lists each change. `roxified.json` has the same for programs. Rox only copies a crate with a licence that it knows to allow changes, and the licence files stay.

The copy is yours, so you can go on changing it by hand and run `rox check roxified/slab`. Rox never writes over it. A procedural macro can't be copied to any use, since it runs in the compiler.

### A whole repository

Some projects publish no crates, and live only in a Git repository. Copy such a repository whole:

```
rox roxify --repo ../sail ../sail-roxified
```

- The new folder gets every file that Git follows, so nothing that was built and nothing that Git ignores.
- Each crate of the workspace changes there, where it lies, by the same rules as a single copy. A crate comes after those that it uses, so it is checked against their copies.
- A crate that gains nothing stays exactly as its authors wrote it.
- The crates name each other by their folders, so the copy builds as it is. Run its tests there.
- `ROXIFIED.md` at the top names the address and the commit that it is a copy of, and says what came of each crate. `roxified.json` has the same for programs. A changed crate has both files of its own too.

To use a crate of the copy elsewhere, name its folder with `path`, or push the copy and name it with `git`. A procedural macro, a crate without a library and one with a licence that Rox doesn't know stay as they were.

## How it works

Rattle checks a function against its callees' promises, so a caller of a function that breaks its promise looks fine at first. Rox takes the promise back from each function that breaks it, in a private copy, and checks again until one build passes.

| File | Job |
|---|---|
| `rox/src/source.rs` | Finds functions and loops, and makes the marked copy |
| `rox/src/rattle.rs` | Runs Rattle's proof steps in Docker and reads its errors |
| `rox/src/krate.rs` | Finds a crate's files |
| `rox/src/rules.rs` | Reads the rules in `//@` comments |
| `rox/src/conditions.rs` | Settles each `cfg` for the marked copy |
| `rox/src/check.rs` | Repeats the check until a build passes |
| `rox/src/memory.rs` | Remembers answers by content |
| `rox/src/foresight.rs` | Guesses the next rounds from the last check, or from who calls what, so that one build can answer several |
| `rox/src/rounds.rs` | Runs many checks in shared builds |
| `rox/src/roxify.rs` | Makes a copy of a crate that Rattle can check more of |
| `rox/src/without.rs` | Works out what to leave out along with something that Rattle can't read |
| `rox/src/written.rs`, `rox/src/expand.rs` | Work out what a macro's call writes |
| `rox/src/pinned.rs` | Writes an impl for every pinned pointer out for `&mut` and `Box` |
| `rox/src/through.rs` | Finds calls that Rattle takes through a pointer to another method than `rustc` does |
| `rox/src/cow.rs` | Writes an impl for every `Cow<T>` with `T: Clone`, as Rattle needs it |
| `editors/core` | The editor, without anything about Rust |
| `editors/vscode` | The Rust adapter and the VSIX |
| `rox/src/explain.rs` | Turns an open goal into a sentence |

`cargo test` in `rox/` runs the tests that need no container, `rox-dev confirm` compares `tests/files` with saved verdicts from real Rattle, and `editors/vscode/test/try.ts` tries the VSIX in VS Code. [RESULTS.md](RESULTS.md) has the first experiment.

## Licence

Rox has the [Apache 2.0 licence](LICENSE), as Vox does. The prover's file is a separate work: it has Rattle and AnTT under Apache 2.0, BusyBox under GPL 2 and musl under MIT. Their licences are in it, and on [its page](https://querygraph.github.io/rox/) with the sources of the last two.
