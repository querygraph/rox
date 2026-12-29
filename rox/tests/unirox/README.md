# Rat client tests

The records and example manifest here are Rat’s hand-written `tests/claims`
at `f1b0b82`. They contain no actual proofs. The live reader refuses
records marked as examples.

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
the absolute path of the VSIX for the same Cargo command. The test installs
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
`claims replay`. Configure Rat's engines and checker dependencies first.
Running the tests requires local access to those programs. From `rox/`
choose the absolute path of that Rat and the expected executable digest.

```sh
ROX_RAT=/path/to/rat ROX_RAT_SHA256=EXPECTED_DIGEST \
  cargo test --locked --test joint -- --ignored --test-threads=1 --nocapture
```

Set `ROX_PROGRAM` and `ROX_PROGRAM_SHA256` to use a specific Rox executable.
By default Cargo supplies Rox. Both digests are printed and any supplied
pin must match. On Intel macOS with the Linux FTLC runner also set
`LOX_TARGET=x86_64-linux`. This changes only the C++ unit in the temporary
manifest. Run just one case by adding its name after `--nocapture`.

| Case | What it checks |
| --- | --- |
| `mixed_project` | Rat's original record, CLI replay, unchanged reuse, selection, stale Blood, specification, companion and C++ edits, the two-kernel witness, work, comparison, repair and a withheld artifact |
| `header_only` | A change to a quoted local header invalidates replay even with identical C++ source |
| `rust` | The safety and panic answers, the open division at zero and repair |
| `ox_caml` | The failing fee at 5000, checked by the Vox model, and repair |

The [live suite](../joint.rs) makes disposable copies and reports the time
and exit of each command, including a failure. It rejects example and
simulated evidence. The normal test suite compiles these cases and skips
their execution. Record their real outcomes separately from client tests.
See also the [installed editor check](../../../editors/continuous/README.md#unirox-project-commands).
