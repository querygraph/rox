# What Rox and Vox share

Rox checks Rust and Vox checks OxCaml. A person who knows one should be able to use the other. This page names the ideas that both have, says where they differ and why, and gives the rule for keeping them aligned.

It was written on 2026-12-22 from Rox's code and from Vox 0.7.2. Vox's owner hasn't reviewed it yet, so the last column of the table below is a proposal.

## The promise to the user

1. You keep your language, compiler and files. The checker never edits them.
2. Ask about one function. The checker follows what it calls.
3. You learn something before you write a rule.
4. A claim names what was proved, by what, about which exact bytes.
5. "Not proved" is never shown as "wrong". Only a concrete input shows that code is wrong.
6. What is outside the proof is listed, not left for the reader to notice.
7. When a rule changes, a person reads it again, even if the new proof passes.

## Ideas

| Idea | Vox today | Rox today | Shared form |
|---|---|---|---|
| **Function** | Top-level binding, by the compiler's parser | Any `fn` with a body, by Rox's own scan | A name, a byte range, a name range and the source's SHA-256 |
| **Snapshot** | The visible text of the module and its companions | The visible text of the crate's files | Each file's exact bytes. A result is dropped if any of them changes. |
| **Safety** | No out-of-bounds read, no wrapped number | No undefined behavior. Panics are a separate question. | Always say which of the two is meant |
| **Requires** | `[@@vox.requires valid]` | `//@ panics only when high < low` | A condition on the caller. See the difference below. |
| **Ensures** | `[@@vox.ensures correct]` | `//@ ensures result <= 100` | True of each result that is returned |
| **Invariant** | `[@@vox.invariant counted]` | `//@ invariant low <= high` | True each time the loop's condition is tested |
| **Ending** | AnTT checks that the generated definitions end. Callbacks and tasks are assumed to. | Only on request, with `--ends` | Say so whenever a claim leaves it out |
| **Approval** | A SHA-256 of the typed rule and every definition it uses | A SHA-256 of the signature, the rules and the fields of each struct that they lead to | A digest of all that a person must read. It is kept outside the project. |
| **Outside** | Listed per module | `not confirmed`, with the reason | Listed, with a reason |
| **Reuse** | Same inputs, same evidence | Same files and same Rattle, same answer | A key over everything that could change the answer |

## Verdicts

Both editors show one of these five, with these icons.

| Verdict | Means | Vox | Rox |
|---|---|---|---|
| `proved` | The function meets its rule, or is safe and never panics if it has none | Verified | safe, never panics, or only when its rule says |
| `partial` | Something was proved, but not all that a reader may expect | No direct claim | safe, may panic, or safe if the functions set aside are |
| `refuted` | A concrete input breaks it | V110 | None yet. Rox has no counterexamples. |
| `open` | Rox or Vox couldn't prove it. The code may still be right. | V302 | not proved safe, or a rule isn't proved |
| `unknown` | There is no verdict, because the code is unsupported or a tool failed | V201, V401, V501 | not confirmed |

An approved rule that has changed (V306 in Vox) is not a sixth verdict. The proof passes and the reader has something to do, so it is shown beside the verdict.

## Differences that should stay

- **Rules are written differently.** Vox names a predicate that is ordinary OxCaml, so it can also be run and tested. Rox writes an expression in a comment, because Rust has no place for a clause that `rustc` accepts without a macro crate. Both read as code and neither needs AnTT.
- **A failed condition means something else.** Breaking Vox's `requires` leaves the function unspecified. Breaking Rox's `panics only when` makes it panic, which is defined. So Rox doesn't call it `requires`.
- **The unit of work differs.** Vox proves the selection. Rox checks the crate and shows each function.
- **The evidence differs.** Vox replays its proof with two AnTT kernels and shows the generated AnTT. Rox relies on Rattle's build, and has no proof file to open yet. The editor names the evidence and doesn't suggest that they are equal.

## One editor, two adapters

`editors/core` has everything about VS Code that isn't about a language: the links above functions, the results view, snapshots, stale results, cancelling, approvals and comparing rules. It must never mention a language or a tool, and a test checks that. `core/manifest.js` makes most of `package.json`. Each extension is a short `manifest.json` and an adapter with these parts:

| Part | Job |
|---|---|
| `id`, `name`, `extension` | Prefix commands and settings, and choose files |
| `outline({file, text, options, signal})` | Find the functions. It starts no proof. |
| `capture({file, outline})` | Say which files make up the snapshot |
| `check({snapshot, id, options, signal, progress})` | Run the tool, with progress and a way to cancel |
| `read(report, snapshot, id)` | Check the report, then give each function a verdict, a sentence and rows for the view |
| `rule(result, id)` | Give what has to be read, and its digest, or nothing |
| `commands({register, options, log, window, current})` | Add the tool's own commands, such as opening a proof. It can be left out. |

Vox's checks of its own report, such as both kernels and no axioms, stay in Vox's adapter. The core shows only what an adapter's `read` accepted.

## Keeping them aligned

- A new idea goes into this page before it goes into either tool. If only one tool can have it, the page says why.
- A change to the core is tested with both adapters.
- The words in the verdict table are the words in both editors.
- The core has one home. Another repository takes a copy together with its hash, and a test there fails if the copy was edited.

## What each could take from the other

- **Rox from Vox:** counterexamples, `--only`, a worker that stays up between checks, and an offline image in the VSIX.
- **Vox from Rox:** what a function does without any rule, the verdict on every function at once, and a cache that also keeps failures, so that asking again about code that fails is quick.
