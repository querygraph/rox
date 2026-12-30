# Four local projects for the private Rox preview

Choose **Rox → Open Lessons…** in the combined Intel Mac extension. The six steps use the same files as these projects. Each button works on an isolated draft. One step earns its tick by finding a failure. The final step replays the proof of the original source.

| Project | Claim | One edit | What to inspect |
| --- | --- | --- | --- |
| [Split a bill](rust/src/lib.rs) | `share_safe` | Guard one guest instead of zero | An open panic proof, then a real call with zero guests under `rustc` |
| [Price a delivery](oxcaml/postage/rate.ml) | `quote_standard` | Raise the implementation's threshold to 5001 | The price list stays fixed. Vox finds a fee of 499 at 5000. |
| [Wrap a ring index](blood/ring/ring.blood) | `next_in_bounds` | Accept equality in the test | In a one-slot ring, index 0 advances to 1. |
| [Pack the same key](cpp/bridge/under.cpp) | `pair_is_under` | Shift left 31 places in C++ | With inputs 1 and 0 the two models disagree by 2³¹. |

## Try it from a terminal

Use the development Rox and a Rat with `claims` (the preview uses `c800fa4`). Point `ROX_RAT` at Rat and `RAT_ENGINES` at the local [engine configuration](../../rox/tests/unirox/README.md). Keep evidence outside the project. This example starts in this directory.

```sh
work=$(mktemp -d)
cp -R oxcaml "$work/project"
cd "$work"
rox list-claims project
rox prove project --out original --json > before.json
rox replay project --out original
```

Change only the comparison in `project/postage/rate.ml`. Repeat the replay. It should refuse the changed input with exit 2. A new check can now answer the changed question.

```sh
rox check project --out edited --json > after.json
rox work after.json
rox compare before.json after.json
```

The new check should return 1 and identify the failing order. Restore the expression in the copy. Replay with `rox replay project --out original`.

## Boundaries

- Rust uses a dependency-free library. The claim covers safety and absence of panic in Rattle's build. Only the exact edited Rust example can be executed by the lesson's separate example command.
- OxCaml assumes nonnegative subtotals. Vox reports the counterexample in its model. A successful proof uses both AnTT kernels.
- Blood assumes `i < size`. The claim says the function returns a position in bounds. Try `reserved` after replay to see an unsupported translation. The ring example and the Blood grammar are from Box at `48e33f2` under Apache-2.0.
- The C++ question is limited to the reviewed packing pair on x86-64 Linux. The companion compares the translations of [words.pair](cpp/words/words.blood) and `FK::under`. The kernels check the proofs against those translations. We trust the translations themselves.
- Lessons never create, edit or export a review decision. Read [Review a statement](../../UNIROX.md#review-a-statement) before using an approval file in CI.
