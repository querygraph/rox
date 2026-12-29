# Rat client tests

The records and example manifest here are Rat’s hand-written `tests/claims`
at `f1b0b82`, with the [stale reply](stale/run.json) from `929d1dc`.
They contain no actual proofs. The live reader refuses records marked
as examples.

`cargo test --test unirox` runs the real CLI with the test executable as
its Rat process. The test double uses disposable copies of these answers
with a test marker and exercises the three exits. It never starts a
prover. The source files come from
[`box-antt/examples`](../../../box-antt/examples).

The [postage case](vox/rox.toml) follows the Vox `claims.t` example.
Changing the threshold from 5000 to 5001 makes the fee wrong at 5000.
The test simulates an evaluation in the Vox model. It rejects a record
that also says the two AnTT kernels checked this counterexample.
The [Rust client case](rust/rox.toml) rejects a record that omits the
panic question or claims success while that question remains open.

With Node 24 installed, run `ROX_TEST_EDITOR=1 cargo test --test unirox`
from `rox/` to check the same records through the VS Code adapter. The
test binary stays outside the extension. The adapter sends unsaved text
through a temporary overlay and compares the result with the CLI.

With a local combined build and VS Code available, set `ROX_TEST_VSIX` to
the absolute path of a VSIX built from the same client revision. The test installs
it in fresh temporary profiles and runs two editor sessions per project.
It supplies the same simulated Rat from outside the VSIX, approves the
equality, exports that decision and compares CLI replay on the original and
edited snapshots. The second session replays the repair and forgets the
approval. The Rust and OxCaml projects also exercise the unsaved edit,
CLI replay, repair and reopening. This is a client test even when the
VSIX contains live provers.

For a live engine test see [Box’s integration test](../../../box/tests/claims.rs).

## Rust engine

From `rox/` with Docker and the Rattle prover installed, run
`cargo test --locked --test engine -- --include-ignored --test-threads=1`.
The test calls the [same Rust request](rust.json) that Rat can issue from
the [sample project](rust/). The engine writes `result.json` and a native
`report.json` with a relative folder. The only absolute paths in a request
belong to the caller. The results can be compared after the project moves.

The claim asks whether the function is safe and never panics for Rattle's
x86-64 Linux target. The two answers stay visible under `asked`. Changing
`n / 2` to `n / n` leaves the safety question proved but opens the panic
question at zero. Replay reruns the check and compares the full output
directory with `saved`. Missing, extra or different files give exit 2.
This first case excludes dependencies, build scripts, generic functions,
external modules and caller-supplied rules.

## Live joint test

Use a clean checkout and a Rat with `claims check`, `claims prove` and
`claims replay`. Set `RAT_ENGINES` to a local configuration file or use
`~/.config/rat/engines.toml`. The following excerpt uses the Intel Mac
setup. Supply the absolute paths on your machine.

```toml
[rox]
program = "/path/to/rox"

[box]
program = "/path/to/box"
[box.env]
BOX_BLOOD = "/path/to/box-blood"

[lox]
program = "/path/to/lox"
target = "x86_64-linux"
[lox.env]
FTLC = "/path/to/ftlc-project"

[vox]
program = "/path/to/vox"
```

At Rat `929d1dc` the engines inherit `PATH`, `HOME`, `TMPDIR`, `USER` and
`LANG`. Put other variables such as the Vox checker paths under
`[vox.env]`. Use the same configuration for the editor and CLI.
The `target` of a unit in `rox.toml` takes precedence over Rat's setting.
From `rox/` choose the absolute path of Rat and its expected digest.

```sh
ROX_RAT=/path/to/rat ROX_RAT_SHA256=EXPECTED_DIGEST ROX_PROGRAM=/path/to/release/rox \
  cargo test --locked --test joint -- --ignored --test-threads=1 --nocapture
```

Set `ROX_PROGRAM` and `ROX_PROGRAM_SHA256` to use a specific Rox executable.
By default Cargo supplies Rox. Both digests are printed and any supplied
pin must match. On Intel macOS with the Linux FTLC runner also set
`LOX_TARGET=x86_64-linux`. This changes only the C++ unit in the temporary
manifest. Run just one case by adding its name after `--nocapture`.

Each project uses an isolated Rat cache. The engine replacement case
uses `ROX_PROGRAM` as the first Rust engine and Cargo's test build as
the second. Set `ROX_OTHER_PROGRAM` to use a different second build.
They must have different digests. Only this case writes a temporary
engine configuration. It leaves the user's configuration intact.

### Native Linux x86-64

Build the four programs from separate clean checkouts. The mixed cases
use Rat `929d1dc`, Rox `53ce526`, Box `47a0d58` and Lox `9555ea1`.
Use Lox without the Intel Mac patch. Rat and Box can depend on different
Grotto commits, so keep their locked dependency trees separate.

Use the configuration above with the native Linux FTLC 0.4.24 binary
at `FTLC`. Leave `LOX_TARGET` unset. If Clang is outside the standard
search path, set `CLANGXX` and `LIBCLANG_PATH` under `[lox.env]`. Use a
matching Clang driver, resource headers and shared library. Set
`LD_LIBRARY_PATH` there too if the shared library needs it. Keep the
prepared Blood 0.0.25 launcher and its image digest together.

Run the test binary on the Linux host with the project fixtures at the
paths used during compilation. The host needs the local Docker images
and access to its own Docker daemon. For a mixed-project run, add
`--exact mixed_project` after `--nocapture`. Then repeat with `header_only`
and `nearer_header`. These cases use the real tools. The Linux client
test with simulated Rat records is independent.

### OxCaml on Linux x86-64

For the [postage test](vox/postage/rate.ml) use Rox `53ce526`, Rat
`929d1dc` and [Vox `31b8f1a`](https://github.com/querygraph/vox/commit/31b8f1a550fbd24b13712b1f8274599735cb19b5).
In the Vox checkout, use OxCaml `5.4.0+ox` and run
`dune build --root . --profile release -j 1 vox/command/vox.exe`.
The development profile treats two unused parameters as errors.

The joint run used native kernels in a Debian 13 container without
network access. Match `antt`, `antt-core` and the library to
[Vox's checksums](https://github.com/querygraph/vox/blob/31b8f1a550fbd24b13712b1f8274599735cb19b5/vox/kernels/portable.json).
Vox reads the library with `git archive`, so `RATTLE` must name a Git
repository containing `3237c1496`. Set `RAT_ENGINES` to a file like this
one and adapt the paths to the installation.

```toml
[vox]
program = "/work/vox/_build/default/vox/command/vox.exe"
[vox.env]
PATH = "/home/vox/.opam/5.4.0+ox/bin:/usr/local/bin:/usr/bin:/bin"
RATTLE = "/work/rattle"
ANTT_BIN = "/antt/bin"
```

With the live test variables above, add `--exact ox_caml` after
`--nocapture`. Check that the call targets `x86_64-linux`. The unsaved
edit charges 499 on an order of 5000. The test requires stale replay,
then a counterexample attributed only to Vox. The repaired source must
prove and replay with exit 0.

### Headers on Intel macOS

The preview.5 launcher handles a single translation unit. For a project
with headers, Lox also asks FTLC to search the root of the snapshot
with `-I`. Build the [Rust launcher](../../examples/ftlc-project.rs) with
`cargo build --locked --example ftlc-project` from `rox/`. Copy
`target/debug/examples/ftlc-project` beside the unmodified Intel
`ftlc` and `ftlc-x64-linux` from an extracted combined build. Set
`FTLC` under `[lox.env]` to the absolute path of `ftlc-project`.
Keep the checker archive in its original position relative to those
files. Run `ftlc-project --version` to check the installation.

The launcher delegates ordinary calls to the preview runner. For
`-I` it copies the pinned Linux compiler, translation unit and quoted
project headers to a disposable local container. The including folder
comes first, followed by the project root. FTLC gets the original
paths, including the search directory. No project directory is mounted.
Use native FTLC on Apple silicon and Linux.

### Cases

Use a Rat with the replay behavior in `929d1dc` or later. When a named
file has changed, Rat returns `stale` for the affected claims and
`not_run` for the others before launching an engine. Rox names the
problem and publishes no current verdicts. A new check can still reuse
the unchanged claims.

| Case | What it checks |
| --- | --- |
| `mixed_project` | Direct Rat check and replay, CLI replay, unchanged reuse, selection, stale Blood, specification, companion and C++ edits, the two-kernel witness, work, comparison, repair and a withheld artifact |
| `translation::packing_models` | Read both emitted packing expressions. Try all 64 one-bit inputs and inject the same bad shift into both models in memory. This tests the named operations under their intended meanings. It cannot certify a translator. |
| `header_only` | A change to a quoted local header invalidates replay even with identical C++ source |
| `nearer_header` | A new header shadows a project include even when the two files contain the same bytes |
| `rust` | The safety and panic answers, the open division at zero and repair |
| `unsupported_rust` | One proved function and one unknown generic function together, including replay and exit 2 |
| `requests::superseded` | A newer check on the same project cancels the outstanding proof and retains the current evidence |
| `requests::replaced_engine` | A change to the executable invalidates replay and forces a fresh check even when all sources are unchanged |
| `requests::proposed_repair` | A proof over a suggested edit to the Rust body can succeed while the original failure remains replayable |
| `ox_caml` | The failing fee at 5000, checked by the Vox model, and repair |

The [live suite](../joint.rs) makes disposable copies and reports the time
and exit of each command, including a failure. It rejects example and
simulated evidence. The normal test suite compiles these cases and skips
their execution. Record their real outcomes separately from client tests.
See also the [installed editor check](../../../editors/continuous/README.md#unirox-project-commands).

## Conditional Blood claims

The [conditional suite](../conditional.rs) uses a second configuration.
Keep the first joint tools for the preceding tests. Use Rat `46e67c4`,
Box [`9be2792`](https://github.com/querygraph/rox/commit/9be279297d711836a3627c464e037343a2402611)
and Blood 0.0.25 with both AnTT kernels. Choose the candidate Box under
`[box]` and its Blood executable under `[box.env]`. Use a Rox CLI with
the same reader as these tests. From `rox/` run

```sh
RAT_ENGINES=/path/to/conditional.toml ROX_RAT=/path/to/rat \
  cargo test --locked --test conditional -- --ignored --test-threads=1 --nocapture
```

The [example](conditional/rox.toml) asks only about calls that return.
`weaker_proved_clause_still_fails_review` approves `r > n`, then proposes
`r >= n` in an overlay. Both statements are provable. The test requires
a failed review and exit 1 even though Rat returns 0 on the proposal.
The original review and evidence are kept outside the proposed project.

`returned_value` edits the postcondition without saving, checks and
replays the counterexample, compares the two reports, then repairs and
replays. `traps_loops_and_recursion` also asks for a stronger promise,
a loop and a recursive call. An unanswered stronger claim must remain
visible beside a proved conditional one. The trusted rules for loops
and recursive calls must appear in the reviewed assumptions.

### Blood queries on Intel macOS

The original [Linux Blood launcher](../../../box/README.md#using-linux-blood-from-an-intel-mac)
does not support the new inventory and caller queries. After preparing
it, copy the two launcher files into a separate directory. From `rox/`
build the [Rust launcher](../../examples/blood-project.rs) for that image.

```sh
dir="$HOME/.local/box/conditional"
mkdir -p "$dir"
cp "$HOME/.local/box/0.0.25/box-blood" "$HOME/.local/box/0.0.25/box-blood.image" "$dir/"
ROX_BLOOD_IMAGE="$(cat "$dir/box-blood.image")" cargo build --locked --example blood-project
cp target/debug/examples/blood-project "$dir/"
cp "$dir/box-blood.image" "$dir/blood-project.image"
"$dir/blood-project" --version
```

Set `BOX_BLOOD` in the second configuration to the absolute path of
`blood-project`. Box reads the image digest beside that program. The
program checks both copies of the digest and the original launcher
against the build. For the two new queries it copies visible
Blood sources into a temporary local container and populates its own
store. It delegates existing operations to the prepared launcher.
