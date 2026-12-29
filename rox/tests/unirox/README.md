# Rat client tests

The records and example manifest here are Rat’s hand-written `tests/claims`
at `942a638`. They contain no actual proofs. The live reader refuses
records marked as examples.

`cargo test --test unirox` runs the real CLI with the test executable as
its Rat process. The test double uses disposable copies of these answers,
adds Box’s later return theorem and specification label, and exercises
the three exits. It never starts a prover. The source files come from
[`box-antt/examples`](../../../box-antt/examples).

For a live engine test see [Box’s integration test](../../../box/tests/claims.rs).
