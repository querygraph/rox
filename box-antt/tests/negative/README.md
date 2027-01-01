# Cases that must stay unproved

Run `cargo test --locked --lib negative::` in box-antt for the search check. With the supported Blood compiler and checker image, run `cargo test --locked --release --test live negative:: -- --ignored` to check every answer with Blood's VM and inspect both kernel results. All files the live test changes are temporary.

[The table of answers](cases.rs) lists both the function verdict and each claim in order. The live test checks each VM stop and the concrete counterexamples. Each refutation needs both kernels. An open question, a refused model and a proved safety claim alongside a refuted result clause are three different outcomes.

## Guards and their regressions

| Guard | Case | What a regression loses |
| --- | --- | --- |
| `keep` in the reader | `earlier` and `traps_before_leaving` | Overflow evaluated before an early exit through `?` |
| A result must be returned for equality | `discarded` and [`an_equality_needs_a_result_that_is_returned`](../../../box/tests/claims.rs) | The unused shift traps even though the returned expression is unchanged |
| `admits` | `impossible` and `an_empty_promise_about_every_element_is_none` | The universal condition and two distinct elements admit no input |
| `entry` and `duty` | `too_soon`, `after_guard`, `a_clause_that_reads_an_element_itself` and `a_call_whose_clause_reads_an_element_itself` | An index can trap before a later condition would exclude it |
| `assumes` and `Kind::Every` | `a_condition_on_every_element_is_only_assumed` and `a_condition_on_every_element_decides_no_value` | An assumption can influence a result under negation, in an assertion or inside a loop |
| Every result clause is read | `quote` followed by `second` | The second clause fails while the first holds |
| Abstract answers cannot be concrete counterexamples | `crossing` and `reply` | A failing loop state or arbitrary service reply leaves safety open |
| Checked arithmetic and slice bounds | `doubled` and `index` | Signed overflow and a read at the end of a slice |

The named [model tests](../../src/model.rs) exercise internal expressions too. The negated universal case has no known Blood spelling. The equality test with a C++ companion runs separately because it needs Lox and FTLC. The two passing controls prevent a reader that rejects everything from passing this suite.

## Check generated programs against the VM

[The generator](edges.rs) uses a fixed seed to combine checked and wrapping word operations, branches, shifts and short-circuit guards. The ordinary unit test compares the reader's evaluator with the circuit on concrete inputs. Run the same cases with Blood using `cargo test --locked --lib generated_words_agree_with_the_vm -- --ignored --nocapture`.

The VM must execute every input once. For an expected value, its assertion must complete. For an expected trap, only an arithmetic or shift trap counts. An assertion failure, a missing result or a duplicate name fails the test. This is a finite comparison of executions. It supplies no proof.
