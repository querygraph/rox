# What a proved equality tells a caller

28 December 2026 · Engineering review 2 · [Reviewed snapshot da836e5](https://github.com/querygraph/rox/tree/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3) · [Previous review](ASTRA-REVIEW1.md)

**Hold the claim that a function returns the same answer on every admitted input until Box can show that it returns.** Box returned exit 0 for the equality of two functions. On one admitted input, both kernels established a safety failure and the Blood VM trapped. The kernels checked precisely the equations they received. The gap opens when Box translates those equations into a sentence for a developer.

The [mixed project](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/examples/rox.toml) is worth keeping as the release test. It separates four questions that have different answers after a one-character edit.

| Experiment | Blood sites | Safety | Postcondition | Equality | Exit |
| --- | --- | --- | --- | --- | --- |
| Original packing functions | Proved, 2 of 2 | Proved | Proved | Proved | 0 |
| Replay in a second project directory | Proved | Proved | Proved | Proved | 0 |
| Change only C++ to shift by 31 and replay the original evidence | | | | Stale evidence | 2 |
| Check the changed project afresh | Proved | Proved | Proved | Refuted at `(1, 0)` | 1 |
| Add a trapping Blood operation and request only equality | Unrequested | Unrequested | Unrequested | Proved | 0 |

For the relocated replay all 28 output files matched byte for byte. The C++ edit left the Blood site and standalone AnTT evidence unchanged. The new witness gave 4,294,967,296 and 2,147,483,648. Both kernels checked the difference. That is the behavior an agent needs when deciding what to repair.

## 1. High priority · A value equation can outlive the function that computes it

In a copy of [`words.pair`](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/examples/words/words.blood#L4-L8), keep the contract, C++ and bridge unchanged. Insert one line at the start of the body.

```blood
    let extra = 1u32 << a;
    (a.to_u64() << 32) | b.to_u64()
```

Send [the request](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L632-L644) with just the equality, the local target and a project-relative Lox model. Run `box claims request.json --out fresh`. In the same package, run `test "Trap probe" { assert pair(32, 0) == 137438953472u64 }` with Blood's VM.

| Reader | Observed answer |
| --- | --- |
| `result.json` | `proved`, no reasons, “returns the result of Spec.pair … for every admitted input” |
| Native `report.json` | Function refuted. Safety and postcondition refuted at `a = 32, b = 0`. Equality proved. |
| `kernels.log` | Both kernels passed `checked_counter_safe_pair`, `checked_counter_post_pair` and `checked_exact_pair` |
| Blood VM | One test ran and failed with `shift_out_of_bounds` |

[Lowering](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/src/model.rs#L295-L319) includes safety in the postcondition. [The equality goal](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/src/spec.rs#L54-L68) compares `Code.value_pair` with `Spec.pair` under the precondition. [The named answer](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L426-L461) projects just that goal, then [describes a return](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L495-L503).

**Acceptance test.** Keep the independent value equation visible. Label it explicitly as equality of modeled values. If the user asks whether both implementations return the same word, require evidence of defined execution on the stated domain. Requesting equality alone must preserve that requirement. Insert the shift, observe the failed guarantee and its input, then remove it and replay.

## 2. High priority · The witness can attribute the specification's value to C++

Restore the original example. On the [last line of the specification](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/examples/bridge/Spec.antt#L52), exchange the arguments of `Cpp.under`. Change no implementation.

```text
pair row sub = back64 (Cpp.under (to32 sub) (to32 row))
```

The counterexample at `a = 1, b = 0` correctly refuted agreement with this specification. [The native report](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/src/report.rs#L100-L115) gave `blood = 4294967296` and `specification = 1`. [Box renamed the second result](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L440-L447) to `under = 1`. I compiled the unchanged C++ and called it directly. `FK::under(1, 0)` returned 4,294,967,296. Only `FK::under(0, 1)` returned 1.

The [counterexample theorem](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/src/spec.rs#L73-L84) establishes the wrapper's result. Preserve `specification` in the witness. To present a call to a foreign function, record its actual arguments and check the connection between that call and the wrapper's result. Test a permutation and a result conversion alongside the identity bridge.

## 3. High priority · A site check can acquire a stronger label in two readers

I changed only `verdicts.functions[0].asked[0].text` in the real `box-check-1` report for `words.pair` to `the result satisfies the postcondition`. `rox work` placed that sentence in `preserve` with verdict `proved`. The Box editor adapter displayed the same sentence with the pass icon and detail `Proved`. This was a compatibility probe on an altered report. The actual producer emitted the [correct site question](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/verdicts.rs#L18-L21).

[The Rust reader](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/rox/src/companion.rs#L16-L30) and [the editor](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/editors/box/adapter.ts#L102-L125) check the counts and verdicts. Both need to check what the answer is about. Share a fixture containing the genuine row, the altered label, missing counts and zero sites. Require both readers to reject the stronger label and preserve the original scope.

## 4. Medium priority · A claim changes identity between views

- **Comparison.** In the C++ shift experiment the named equality retained its statement. `rox compare` on the two native reports showed the old question as missing and a new refuted question as added. It counted two losses, the function and the old question. [The native question](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box-antt/src/spec.rs#L49-L52) embeds the implementation digest, and [Rox uses the entire question as its key](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/rox/src/compare.rs#L49-L67). Compare a stable claim name, statement and assumptions when available. Keep the implementation digest in the evidence. An edit to C++ should produce one equality transition from proved to refuted. An edit to the specification should prompt review of the promise.
- **Evidence paths.** Requesting safety and postcondition together put both artifact lists under `pair_safety/`. Requesting the same postcondition alone put byte-identical files under `pair_postcondition/`. [The first requested claim supplies the directory](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L413-L424). Use a stable shared location per unit or stable paths per claim. Compare a selected claim's evidence when replaying a subset, while retaining the [complete inventory check](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L544-L568) for full replays.
- **Explanations.** Relaxing `words.one_hot` to `n <= 8` refuted safety and the postcondition at 8. Each answer contained both explanations because [Box copies the function's reasons](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L431-L439). Attach a reason to its goal before projection. Show a shared cause once, with the affected claims.

## 5. Medium priority · Separate expected tools from measured tools

A checks-only run with Docker absent from the command search path proved both sites. The claim correctly named only Blood in `checkers`. The top-level `tools` also listed `antt` and `antt-core` as `measured_by: box`. [Publication](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L597-L606) copies the pinned digests unconditionally. Record measured tools only when the run obtained their identities. Keep expected versions separately.

Also check the [target selection](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/src/claims.rs#L505-L525) against [the Linux Blood launcher](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/box/dev/linux-blood.sh#L73). Box derives the target from its own executable. The launcher runs Blood on Linux amd64 even on a Mac. This is a source-level concern. Exercise the launcher on a different host and require an explicit compiler target or a refusal.

## What changed since review 1

The Rust editor now handles unfamiliar rule and termination answers conservatively. Rox distinguishes a timeout from the last conclusive failure, rejects incomplete Rust checks and offers [complete approval coverage](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/rox/src/approvals.rs#L33-L52). The Box readers reject a whole-function site proof. The remaining reader issue above concerns individual questions. The separate Rat, Den and Grotto repositories need their own checks before closing the cross-project findings from review 1.

## Test record and next release check

I surveyed the 525 tracked entries, including the examples, historical results, Bazel projects, documentation, site, packaging and CI. The executable review concentrated on the proof producers, replay, comparison and editor readers on Apple silicon with Blood 0.0.25, Lox 0.1.0, FTLC 0.4.24 and the pinned AnTT image.

- Formatting, locked offline tests and Clippy with warnings denied passed for all three Rust crates. The default runs passed 379 tests. Six of eight opt-in tests also ran and passed, covering all nine Blood sample packages and the five live AnTT tests.
- TypeScript checking and all 53 editor tests passed. [The live proof workflow](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/editors/box/test/proofs.ts) detected the Blood and C++ edits, replayed repairs and reopened the shift at 8. The `pages.count` workflow kept the whole function partial throughout.
- I repeated the [site example](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/site/index.html#L146-L161) with fresh Rattle checks. Division by zero lost `half` and its panic guarantee. Repair restored both while `next` remained open. The saved site reports gave the same comparisons.

**Integration limit.** Direct `lox model` output used absolute paths. Box rejected it with exit 2. For the named requests I made project-relative copies of the report paths and kept the emitted AnTT files and digests unchanged. This tests Box's side of the handoff. The next release check should use Rat's actual supplied model, change a header alone, replay from a second directory and compare the CLI and installed editor. I did not rerun the BLean–PluPlu bridge, the locked Rats generator, the full Rattle corpus, installed VSIX or other platforms.

**After the tested snapshot.** [`ef299a4`](https://github.com/querygraph/rox/blob/ef299a4f5eb0347ad87f35593fefee5f8977e8e3/box/tests/claims.rs) added an opt-in live regression covering the original, relocation, stale evidence, refutation, replay and repair. It also adapts Lox paths. I inspected subsequent source changes through `62cbb88`. They expand Blood coverage and carry more contract context into `given`. The equality goal and named projection still have the behavior described above in source. The run counts refer to `da836e5`. Add the trapping shift, argument permutation and changed question to that regression suite, and run the [companion crate's own tests in CI](https://github.com/querygraph/rox/blob/da836e53029b864174b4c77d4b5e3f4d9d7f8fa3/.github/workflows/ci.yml#L14-L34) alongside Box and Rox.
