# Rox and continuous proving for people and agents

27 December 2026 · Engineering review 1 · [Build order and acceptance tests](ROADMAP.md)

**Rox should let a person and an agent work on the same promise, from the first unsaved edit through the next broken dependency.** Both can use Rat to inspect a package and run a check. Both can consult the Den to see what others have checked. VS Code is where a person can read the promise, edit it, examine an automatically derived proof, ask for a new verification and put their name to what they accept.

The strongest part already works. We can ask a precise question of a real dependency and get an answer more useful than a package badge. The weakest part is carrying that answer back to the exact program a person is about to ship. Today several paths can turn missing information into an apparent success. **Fix the meaning of the checkmark before distributing one extension.**

## A dependency worth opening in the editor

I asked Rat about a release in the Den using the local integration build at `ff19df5`.

```sh
rat info rox:percent-encoding --json
rat info rox:percent-encoding@2.3.2 --functions --json
```

The first answer contains two revisions of 2.3.2. The second describes the changed copy at revision 2. For `alloc`, `default` and `std` on x86-64 Linux, the report lists 25 functions. Twelve are proved and thirteen are partial. Open `src/lib.rs` at line 73.

| What the developer needs to know about `percent_encode_byte` | What Rat returned |
| --- | --- |
| Can it cause undefined behavior under the proved conditions? | Safety proved |
| Can it panic? | Freedom from panic is open |
| Where would I start? | An `unwrap` at line 96 may encounter `Err` |
| Do these answers cover the crate in my application? | The function report alone cannot settle that |

This is a good first demonstration because **the same function is a success and a useful piece of unfinished work**. Give an agent the open obligation together with the revision and the approved baseline. Ask it to discharge the obligation without weakening another one. Give the person the argument, changed lines, assumptions and smallest contrary example if one exists. A successful check of the edited copy belongs to that copy. The public release keeps its history.

The user should be able to make this trip from a dependency row in VS Code. Today it takes separate commands and human judgment. The plain `info` query takes the crate name here. The version selector belongs on the `--functions` query.

## Three questions behind a checkmark

| Question | Who answers | What can change it |
| --- | --- | --- |
| **Is this the promise we want?** | A reviewer approves the statement, relevant types, assumptions and authority it grants. | A weaker guarantee, stronger precondition, new effect, changed model or removed clause calls for review. |
| **Was it established?** | The named checker supplies a result for each obligation. A person can also mark a proof or translation as inspected. | A new proof, counterexample, failed goal or unavailable checker changes the evidence. A click cannot manufacture a proof. |
| **Does it apply here, now?** | Rat matches evidence to the actual inputs and project policy. The Den supplies dated observations. | Edits, resolution, build, target, checker changes, age limits and recalls can invalidate the match. |

Keep all three visible. A reviewer can approve a correct requirement while its proof is open. An agent can prove a weak statement nobody wants. A reviewed and proved statement about a different build is still useful history. Give a human acknowledgment of a particular proof its own identity so replacing the proof keeps an unchanged contract approval but reopens inspection of the proof.

### The interaction to build toward

1. **Verify.** Open a function. Show the source as edited, including unsaved modules, the automatic questions, explicit clauses and assumptions. Show what the checker actually read. An unsaved result stays local.
2. **Inspect and edit.** Put old and new statements side by side, with the caller that needs each one. Link the first unresolved step to source, a witness and the generated goal. Let a person edit the source rule or a maintained companion proof. Keep generated output reproducible and clearly separate from authored work.
3. **Check again.** Offer reuse for quick feedback and a fresh run for independent verification. Invalidate the displayed result when any input changes. Distinguish a new attempt from an older answer found in a cache.
4. **Review.** Check off the promise and, separately, the proof inspected. Export chosen approvals for review in version control. CI takes its baseline from the previously accepted revision. A candidate must never grade itself against a list from which it just removed the hard question.
5. **Keep proving.** Rat verifies the locked candidate and the archive that will ship. The Den records admission, then checks again with newly eligible dependencies. A loss brings the affected claim and callers back to the person and the agent.

The agent needs the same information in structured form, including scope, unresolved prerequisites, allowed changes, replay instructions and the reason for stopping. It can try proofs in an isolated copy and return a patch. Changes to what is promised, what is assumed, resource ceilings or release policy go to a person. A proof-only contribution to an immutable release needs an independent replay before it earns a place in the Den.

## What exists at this snapshot

The table describes the state **before** the changes accompanying this review. Commit names distinguish work that can be inspected from a release someone can install.

| Layer | Working evidence | Boundary |
| --- | --- | --- |
| Rox for Rust | [v0.2.1](https://github.com/querygraph/rox/tree/v0.2.1) has Verify, whole-file checks, reasons, rule review, export, `--approved` and `--fresh`. Main `a0f5326` adds `rox verdicts`, shared conversion, stronger examples and editor file-list repair. | The Rust CLI submits private copies to Rattle. It has no persistent editable proof document. The file selected can narrow the functions required to pass even when the crate was checked. |
| Vox for OxCaml | `73ff4f3` prepares 0.8.0. Typed translation, automatic claims, handwritten `.antt` companions, two AnTT checks, access to generated AnTT, `vox verdicts` and `vox check --approved` exist. | Separate extension. The generated model, translation and kernel assumptions matter. Checking a model alone cannot validate the translation. [Vox guide](https://firstpair.org/read/vox/) |
| Box for Blood | Rox branch `box` at `8bc7d56` reads Blood 0.0.24 and 0.0.25 reports, lists functions including skipped ones, checks contract digests and supplies an adapter. | Recorded compiler answers were used here. All listed bounds and arithmetic sites can pass while the function stays partial. Runtime contracts and tests remain separate. |
| Rattle source | Rat has package proofs, trials, tests, `map` and `show`. The integration branch returns proof locations and input identities. | A trial with `--only` cannot certify a package. There is no equivalent native `.rt` Verify experience in the combined extension yet. |
| Rat | [Main](https://github.com/querygraph/rat/tree/348167c) is 35 commits beyond v0.3.0. It has versioned JSON, locks, audit, Cargo and opam support, contracts, workers and rechecks. | `astra/cp-book-check` at `ff19df5` adds exact theorem inputs, freshness, scopes, build receipts and read-only admission replay. Per-crate mismatch rows are separate at `6bcba6c`. Probe capabilities instead of trusting the version string. |
| Den | [Main](https://github.com/querygraph/den/tree/ab3c2eb) has immutable releases, signed lists and proof history. The worker runs apart from the signer. | Staged `75b11d1` checks each eligible release and the complete history transition. It depends on compatible Rat behavior. A Git checkout contains only part of the serving registry. |
| Grotto and the VSIX | [Shared verdicts and core](https://github.com/querygraph/grotto/tree/7a9b35f), local `one-extension` at `ecb7b9b` and `packages-view` at `426702d`. [Rox handoff](ROX.md) records a real VS Code trial with Rox and Box, real Rattle and saved Blood answers. | The combined manifest is `0.0.0` with an empty tool pin list. The Packages prototype reads Cargo and Rat locks on request. No released all-language bundle, automatic Den-to-source jump, or full Vox migration. |

### How much of continuous proving is running?

I verified the signature on Den list **36** using Rat's public key, matched the payload to `den.json`, then matched the history hash and all 26 Rattle index hashes. The list is dated **2026-12-27 19:06:43 UTC**, SHA-256 `ff3ecfa547a658116e00d3d3ee364a99a978edbbc6474e0469201a7761fcaccb`. See [Rat's reader](https://github.com/querygraph/rat/blob/348167c/src/den.rs) and [the release indexes](https://github.com/querygraph/den/tree/ab3c2eb/index).

* **Rattle.** 37 releases across 26 names. One withdrawn release leaves 36 eligible. The history records 27 successful rechecks across 23 names. Nine eligible releases have no recorded recheck, including `orleans_nat` and `brattle_ferry` 0.1.0. Admission still matters. This snapshot alone cannot establish that a particular nightly job missed a release.
* **Rust.** 290 distinct crate names under `copies/`. Revisions and reports are additional files. A changed copy, an upstream crate and a whole-crate proof have different meanings. Routine nightly reproof of this population remains open.
* **Blood.** One package. Rat returned an admission and two subsequent counts for `blood:brattle_ferry`, most recently on 0.0.25. Five sites proved, six tests, one precondition and three postconditions checked at runtime. The Rattle package with the same name has a different record. The nightly tool can detect a new Blood release. Recounting and publishing still involve a keeper.
* **OxCaml.** Rat can describe the shelf and check opam inputs. The intake utility can assemble a record from supplied verdicts and build information. No Vox shelf was present in list 36.

Part I describes list 32. The Orleans experiments used a later snapshot and disposable copies. Keep their dates and populations. A successful rehearsal on a copy cannot advance a public recheck date.

## Findings that block trust in the combined experience

### 1. A reader can promote an unfamiliar answer to proved

On Rox main I passed the `plain` entry in [the shared fixture](rox/tests/verdicts.json) through [the adapter](editors/vscode/adapter.ts) after changing one field at a time. An unfamiliar `ends` value, an unfamiliar rule result, or a conditional panic result with no rule each yielded `proved`. The last sentence ended at “safe, ”. The [shared Rust reader](https://github.com/querygraph/grotto/blob/7a9b35f/verdicts/src/rox_check.rs) is more conservative. A synthetic Box report with a whole-function `proved` also got through its adapter.

These are compatibility tests with altered inputs. I found no evidence that the released producer emitted those combinations. Validate the tool, version, allowed combinations and scope before drawing a checkmark. Make the same negative cases part of every reader's tests.

### 2. A timeout can hide a failed recheck

Start with admission, fail a recheck and time out on the next attempt. Rat main's `src/proving.rs` can fall back to admission. The staged site fixes that sequence. Its `no_answer_cannot_restore_a_lost_proof` test passed here. But `src/main.rs::audit` still supplies the last attempt alone alongside admission. Grotto's `editors/rat/answers.ts::audit` can count the admission as proved again.

Return the latest attempt and last conclusive result together, for a named set of inputs. Keep an unavailable history distinct from an empty history. A later matching pass can restore standing. A timeout, withdrawal, cache lookup or missing row cannot. Apply the same rule to new compiler refusals on the Vox shelf.

### 3. “With these versions” is too weak

Rat and the Packages view each match dependency names and versions. A synthetic audit with an unconfirmed revision still appeared to match. `percent-encoding` shows why two copies of one version matter. Rat's `src/cargo.rs` also makes a release-profile decision without identifying the user's actual target in that decision. `verdicts-1` alone has no structured build identity.

Rat should compute **match, mismatch or unknown**, with reasons. Compare the actual dependency closure, archive hashes, copy revisions, features, compilation settings, target, checker and scope. In `editors/rat/part.ts`, checking the lock and neighboring files misses a member manifest edited during the request. Take and compare all relevant inputs before accepting a late answer.

### 4. A completed process and a reviewed rule each need evidence

In the Packages working tree, `ended` accepts a valid Cargo document even with exit 2 or a terminated process. The same proved count survived both probes. Interpret status per command. A partial `rat prove` document can still contain useful diagnostics. A failed audit transport supplies no verified project summary.

In the import branch, a changed rule can be marked `elsewhere`. Locally it stays unapproved even if the old text returns. I reproduced export of that marker as a normal digest into a new approvals file. Keep comparison markers separate from personal approvals. Test import, restore, export and CLI comparison together.

Rox's existing [approval comparator](rox/src/approvals.rs) checks entries in the supplied file. New promises can be absent and entries for other crates can be outside the check. Preserve that useful selective mode. Offer an explicit complete-review policy for a single crate.

### 5. The keeper and the proof writer must move together

Den main's `tools/prove.py` can accept a nonempty subset. Its staged successor checks completeness, timestamps, concurrent changes and the full before/after record. Rat main's `Check::same` can coalesce distinct failure reasons. The paired branch includes reason and inputs. Pin both ends and reject a missing, extra, duplicate or stale observation before signing. Test the actual writer against the keeper using a disposable shelf. The keeper's preview path can still invoke signing.

## What the two papers and four Lean books change

I read [Continuous Proving I](https://firstpair.org/read/continuous-proving/) in full at `78af65d`, edition 1.1.1, and the complete Part II manuscript and evidence at `f67f7e2` in `papers/continuous-proving-ii`. Part I describes what evidence should survive a release. Part II shows how a checker can change what a successful answer means. Its 190-input table reproduces **40 false acceptances with earlier declarations, four without** on the experimental PluPlu revision, and zero in those groups after repair. I recomputed the table from saved runs.

| First Pair book reviewed | Test Rox should inherit |
| --- | --- |
| [The LeanOx Guide](https://firstpair.org/leanox/pdf/), 0.3.4, chapters 2–3 | A theorem can check while depending on an unwanted axiom. List assumptions reachable from the selected claim. Checking a proof and auditing its axioms answer different questions. |
| [BLean](https://firstpair.org/blean/pdf/), 0.1.1, chapters 4–6 and 19–20 | Keep the reader, checker path and reason for rejection. Test success, success, failure, recovery against a retained baseline. A changed observation can fail a comparison while the Lean theorem still checks. |
| [Orleans](https://firstpair.org/orleans/pdf/), 1.0.0, chapters 4 and 10–16 | Preserve library proof, runtime tests, proofs of tests, independent caller and shipped binary separately. Three identical executables carried different proof obligations. A negative test earns credit only if it reaches the intended check. |
| [PluPlu](https://firstpair.org/pluplu/pdf/), 1.0.0 | Pair accepted and rejected neighbors. Keep the original ordered input alongside the reduced example. Measure rejection cost and abandoned attempts as well as successful replay. |

These are four ways to check Lean artifacts. Their implementation languages do not acquire general source verification from that fact. Keep stock Lean as a reference. Record disagreement and shared machinery. A reference path invoked only after a decline never sees a mistaken acceptance.

Two good human tests follow. Change Vox's volume cap to 99 and inspect input 101. Weaken the promise to a range check and every result can look good. Change only the caller to 37 and the original promise survives. Measure missed weakenings, needless stops and time to a correct decision. For the ferry queue `332` with five seats, distinguish ordinary boarding, which leaves two seats, from refusing an all-or-nothing charter, which must leave five. Add a payment effect and ask whether unchanged seats still mean no sale.

## What to retain, and what to claim publicly

Start with the Orleans experiment at `c2e649d`. Its `tools/cp.py`, `cp_client.py` and `cp_status.py` already separate the packed library, a reviewed caller and subsequent observations. Generalize the comparisons in Rat. Leave the customer's policy and examples under the customer's control.

Keep Rox's [private-copy proof loop](rox/src/check.rs), [input-sensitive cache](rox/src/memory.rs), [rule digests](rox/src/rules.rs) and the distinction between safety, panic freedom and termination. A proof concerns Rattle's build, with checked overflow, debug assertions and abort on panic. It excludes resource exhaustion. Matching those options in Cargo still leaves the compiler and translation to account for. The [old 53-crate measurements](GOAL.md) predate important fixes. Report conditional answers separately and remeasure before extrapolating.

**The defensible claim today is a multilingual registry with continuous rechecking of Rattle releases, partial Rust evidence and Blood recounts.** The opportunity is a common human and agent workflow across all of them. A world-first claim needs a dated comparison with prior work, including the systems Part I cites, and a public replay of the whole workflow. Neither a speed result nor a count of languages settles priority.

## Verification and handoff

On the original checkout, 260 Rust tests and 24 editor tests passed, including the CLI-backed file-list cases. The review also exercised 56 Box tests with saved answers including the local ferry fixture, 30 Grotto core and package-reader tests, Den's 31 main and 36 staged tests with simulated workers, eight OCaml intake tests, six Orleans status tests and the targeted Rat history regression. These runs did not reprove the registry, rerun the Lean kernels, run live Blood or install a combined VSIX.

**Changes accompanying this review** are listed at the top of [ROADMAP.md](ROADMAP.md). All 9 Rust unit tests, 263 integration tests and 27 editor tests passed, as did TypeScript, formatting and Clippy. On a small Rust volume limiter, a fresh Rattle run proved `ensures result <= 100` with one batch and zero cache hits. A repeat loaded two saved answers and sent zero batches. Removing just that promise left the function proved under the remaining obligations. Both `rox compare` and `--require-reviewed` returned status 1 and identified the loss. The approval file in this exercise was built from the reported digest. A round trip through an installed VSIX remains to be tested.
