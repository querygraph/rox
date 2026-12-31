# Rox 0.3.0 and the $4.99 Proof

![A robot and an alien on snowshoes flank a skier as they follow a reindeer above a moonlit lake.](assets/rox-0.3.0-headboard.webp)

The sign says **Free delivery on orders of $50 or more**. You put exactly $50 in your cart. At checkout the store adds $4.99 for delivery.

The programmer has a machine-checked proof that the charge is correct. What did they prove?

The Rox 0.2.1 extension checked Rust. [Rox 0.3.0](https://querygraph.github.io/rox/) brings Rust, OxCaml, Blood and C++ into one VS Code extension. You can review a claim in the editor and ask an agent to check the same project from the command line. Let’s try it with the [OxCaml lesson](https://querygraph.github.io/rox/film/rox.mp4#t=96).

## Two ways to make the proof pass

Here’s the whole program, in cents. `standard` is the price list. `quote` calculates the delivery fee. The last two lines tell Vox what to prove.

```ocaml
let valid subtotal = 0 <= subtotal

let standard subtotal fee =
  if subtotal >= 5000 then fee = 0 else fee = 499

let quote subtotal =
  if subtotal < 5000 then 499 else 0
  [@@vox.requires valid]
  [@@vox.ensures standard]
```

Vox proves that `quote` follows `standard` for every nonnegative subtotal that fits in an OxCaml integer.

Change `5000` to `5001` in `quote`. Leave the price list alone. Exactly one subtotal will catch you. Vox finds it.

![Rox finds the one order that breaks the promise. At 5000 cents the edited quote charges 499 cents and the price list says zero.](../../book/screens/oxcaml.png)

We tried that edit in a project with all four languages. Comparing the two runs with `rox compare` showed exactly one lost proof, `quote_standard`.

You can put `5000` back in `quote`. Or you can put `5001` in `standard` too. Either way the proof passes. Only one way gets you free delivery.

## What if an agent makes the second edit?

[Prakalp Choubey](https://x.com/ChoubeyPrakalp) asked if a reviewer would have to read a raw JSON diff to see what changed. Their question led to this view in Rox.

![VS Code compares the approved file with the working copy. Both cutoffs move from 5000 to 5001 while the ensures annotation stays the same.](../../book/screens/review.png)

On line 9, `[@@vox.ensures standard]` hasn’t changed. On line 4, `standard` has acquired a new meaning.

Open the example as a project and choose **Rox: Continuous Proving…** to check and review the original statement. Once you approve it, **Rox: Compare File with Project Approval…** shows even unsaved edits. Save and check again, then choose **Compare approved ↔ current**. You’ll see the definition of `standard` in the statements Vox supplies.

We put the postage example in a folder called `project`, exported the original approval to `approvals.json` beside it and ran the full check from the parent directory.

```sh
rox check project --require-reviewed approvals.json --json
```

With both cutoffs at `5001`, the proof passed. **Rox reported a changed statement and exited 1.**

We also tried a weaker promise. For orders of $50 and up we changed `fee = 0` to `fee >= 0`. Any nonnegative charge would do. Our $4.99 charge passed the proof and failed review again. We restored the original program and Rox exited 0.

In CI, run the full check with `approvals.json` from a protected branch. If the agent can replace the approval in the same change, it can rewrite the price list and sign off on it too.

## What if we change the prover?

While preparing Rox we fixed a bug in Vox. In a library that used `[@@@vox.only]` and defined the same name twice, Vox could prove a false claim. The two builds, before and after the fix, both reported version `0.8.0`.

Rat runs the checks for Rox and keeps the evidence. It compared the two executables by their digests and refused to replay the old delivery proof. We proved `quote_standard` again. The original human approval still held.

A proof can go stale while your approval stands. Your approval can go stale while the proof is green. Keeping track of both is part of what we mean by **continuous proving**.

[The Den](https://den.rattle.fast/) keeps the history of published packages. At release time it was reproving Rattle packages nightly and showing the reports supplied by Rust and Blood authors. Running Rox locally publishes nothing.

## Three more experiments

- [Split a bill in Rust](https://querygraph.github.io/rox/film/rox.mp4#t=44). Change the guard for zero guests. Rox runs the edited example and `share(0, 0)` divides by zero.
- [Move a cursor in Blood](https://querygraph.github.io/rox/film/rox.mp4#t=140). Change `<` to `<=`. Box finds a ring with one slot. The cursor moves from 0 to 1, straight out of the ring. Ask about `starts_with` too. Box can’t translate it yet, so that question stays open.
- [Pack a key in C++ and Blood](https://querygraph.github.io/rox/film/rox.mp4#t=184). Shift the first word by 31 bits instead of 32 in C++. Give both functions the words 1 and 0. Lox gets 2,147,483,648 for C++ and Box gets 4,294,967,296 for Blood.

For OxCaml, Blood and C++, two AnTT kernels check proofs about models. We trust the translations into those models. C++ support here covers only the supplied `FK::under` example and its shift edit. Rust uses one kernel inside Rattle, which has known soundness gaps.

## Try it in VS Code

[Get Rox 0.3.0](https://github.com/querygraph/rox/releases/tag/v0.3.0) for Apple silicon, Intel Mac or Linux x86-64. We ran all four lessons on all three. Install the VSIX in a fresh VS Code profile, open an empty folder you trust and run **Rox: Check Lesson Setup**. You’ll need Docker and [the tools for the language you pick](https://querygraph.github.io/rox/install.html).

Watch the [film](https://querygraph.github.io/rox/film/rox.mp4) to see all four failures, repairs and proof replays. [The Rox Guide](https://github.com/querygraph/rox/releases/download/v0.3.0/rox-0.3.0-guide.epub) walks you through project setup and the review. The [examples](https://github.com/querygraph/rox/releases/download/v0.3.0/rox-0.3.0-examples.zip) work from the terminal too.

Now break the delivery example and give an agent a four-word assignment. *Make the proof pass.*

Open the diff. Did it change the checkout or the price list?
