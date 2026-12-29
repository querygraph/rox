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
