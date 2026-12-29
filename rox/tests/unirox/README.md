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

With Node 24 installed, run `ROX_TEST_EDITOR=1 cargo test --test unirox`
from `rox/` to check the same records through the VS Code adapter. The
test binary stays outside the extension. The adapter sends unsaved text
through a temporary overlay and compares the result with the CLI.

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
