# Rox roadmap

27 December 2026 · Proposed build order · [Engineering review and evidence](ASTRA-REVIEW1.md)

**First milestone.** A person opens a dependency in VS Code, chooses an open claim, reviews an agent's proof and verifies it on the selected inputs. After release, a failed Den recheck returns that same claim to the affected project. The agent can perform the same inspection, comparison and replay from a terminal. Neither path can silently change the promise.

## Implementation in the working tree

Use the [CLI walkthrough](README.md#continuous-proving-from-source) and [VS Code commands](editors/vscode/README.md#review-and-replay-in-a-source-build) with a matching source build. The checkboxes here track the Rox portion. The shared release gates below remain open.

- [x] [Inspect Rat evidence](rox/src/status.rs) with `rox status`. Check identity, library scope, target, input digests, admission dependency versions and revisions, withdrawal, cached results and an optional minimum time. Keep the most recent attempt, last conclusive result and last matching success distinct. A missing check history cannot pass.
- [x] [Select work](rox/src/work.rs) with `rox work`. Read archived portable verdicts or the selected functions from the same Rust check. Recompute local verdicts before use. Keep evidence of what is already proved beside the open questions, assumptions and reasons. Give a local job its source digest, promise and recorded build settings.
- [x] [Compare two local runs](rox/src/compare.rs) with `rox compare`. Refuse mismatched recorded settings and return explicit promise changes for human review even if all prior proofs survive. Keep the portable mode for archived reports.
- [x] [Connect the Rust extension](editors/vscode/continuous.ts) to local jobs, saved reports, Rat's Rust and Vox queries, comparisons, replay status and locked Rattle package checks. Recheck the active source hash before jumping to a local job. Archived reports stay detached from the workspace.

**Observed on Intel macOS.** A fresh Rust check and a warm check agreed. Changing division by two to division by zero lost the function and its panic guarantee. Reverting restored both. A changed Rox binary was rejected. The Den report for `percent-encoding` 2.3.2 revision 2 gave 13 partial functions out of 25. The Box sample for `brattle_ferry` gave six unfinished functions and three proved questions. The [VS Code smoke test](editors/vscode/test/small/host.ts) used the built Rox executable and a stand-in Rat that timed out.

**Real Rat replay.** The [disposable shelf test](rox/tests/replay.ts) ran Rat `ff19df5` against the `orleans_nat` 0.1.0 archive in Den `75b11d1`. Rox reported `no-observation → proved → unfinished → proved → withdrawn`. The timeout retained the previous conclusive result. The [Rust tests](rox/tests/continuous.rs) cover a failed check followed by a timeout and recovery. Public history was untouched.

**Boundaries.** These local commands do not change Grotto's pinned core, update Den badges, schedule rechecks, publish packages or install the other language adapters. The job format is local to Rox. Grotto still needs to agree on the shared evidence and review formats. An archived function name alone cannot locate the source in a consumer.

## First changes in Rox

These changes begin the first milestone. They are available from source and are outside the 0.2.1 release.

| Change | Where to review | What remains to establish |
| --- | --- | --- |
| `rox compare BASE NOW` reads two `verdicts-1` files from the same tool. It compares proved functions and individual obligations, including those inside partial functions. Added assumptions can lose a proof. | [Comparison](rox/src/compare.rs), [CLI](rox/src/cli.rs), [integration test](rox/tests/all/verdicts.rs) | Run with real Vox output and check renames and version changes across shelves. |
| `rox check PATH --require-reviewed FILE` requires a nonempty set of approved caller-facing promises and flags missing, changed, gone or unchecked entries. `--approved` remains selective. | [Approvals](rox/src/approvals.rs), [tests](rox/tests/all/answers.rs) | Test a real editor export, deletion and recovery. A file argument limits the proof requirement while strict review covers the crate. Use the crate directory in CI. |
| `rox check --json` adds verification details including prover, selected file, options, saved answers loaded and batches sent. `rox.fresh` requests a cache bypass in VS Code. | [Report](rox/src/report.rs), [cache](rox/src/memory.rs), [adapter](editors/vscode/adapter.ts), [tests](editors/vscode/test/adapter.test.ts) | Extend the fresh and warm checks to mixed runs on real projects. Counts include speculative work. They cannot date an individual proof. |
| The Rust adapter treats unfamiliar statuses and incomplete panic evidence conservatively. A stopped CLI cannot supply a green result just by leaving JSON on stdout. | [Adapter](editors/vscode/adapter.ts) | Finish mixed-version and installed-extension checks. The analogous Box and Packages fixes belong in their own adapters. |

The comparison uses exact file, function and question text. A renamed question loses its old identity. It does not prove logical equivalence, authenticate reports, or establish that the two builds are comparable. The totals include whole functions and their individual questions. Never advertise the sum as a function count.

**Try the comparison.** Take `reviewed.json` from a separately approved revision of the same unit. An incomplete crate can still emit useful verdicts with exit 1. Require both a usable report and the project's own policy before accepting a change.

```sh
status=0
rox verdicts . --fresh > candidate.json || status=$?
case "$status" in
  0|1) rox compare reviewed.json candidate.json ;;
  *) exit "$status" ;;
esac
```

The comparison emits `rox-compare-1` and exits 0 for retention, 1 for a loss, 2 for unusable input. A successful comparison can leave new work open. Use `rox check . --fresh --require-reviewed rox-approvals.json --json` separately where every selected function and every explicit promise must pass.

## 1. Make every view agree on what is known

**Rat, Den and Grotto.** Land the consistent history reader and writer before depending on new status fields. Review Rat `ff19df5` and `rows` `6bcba6c` together with Den `75b11d1`. Test mixed versions and migrate the keeper and CI from older binaries. Pin the actual revisions used.

- [ ] Rat returns admission, latest attempt, last conclusive result, last matching success, evidence availability, withdrawal and an applicability decision with reasons. The CLI, Den pages, badges, Packages and CI consume that decision.
- [ ] Compare package identity, dependency edges, revisions and hashes, features, target, profile, generated files and toolchain. Include the effect of workspace members and parent Cargo configuration. A missing input means unknown.
- [ ] Validate tool, command, exit status, schema and snapshot together. Keep failed checks, time limits, a blocked dependency and a job that never ran distinct. Do not count a Blood function as proved.
- [ ] Keep imported comparison markers out of approval exports. Require an explicit local review, preserve unrelated entries and show callers that depend on changed promises.

**Exit test.** Admit, recheck successfully twice, fail, time out, recover, withdraw. Every view preserves the failure. Only the matching recovery restores the proof. Repeat with an unavailable history, the same version at another revision, the wrong target and a manifest edited in flight. No false green is acceptable.

## 2. Give both clients the same evidence

**Grotto owns the shared schema and fixtures. Rat owns resolution. Language tools own the meaning of each question. Den owns published observations.** Keep `verdicts-1` for display and `approved-rules-1` for reviewed promises. Add a versioned companion for evidence. Start with the staged Rat `src/evidence.rs` input address.

| Record | Minimum content |
| --- | --- |
| Claim | Stable identity, exact statement and signature, language and dialect, revision, obligations, assumptions, effects, owner and caller dependencies. Distinguish inferred, authored and proposed statements. |
| Inputs | Scope, archive and source digests, copy revision, patches, ordered inputs, transitive dependency identities, tool and recipe hashes, target, features, build settings and model. |
| Attempt | Claim and input references, origin, time and limits, checker path, checks reached, result, diagnostics, witness, evidence digest, and link to reused evidence. |
| Review | Reviewer, statement digest, optional proof digest, decision, reason, policy version and any expiring exception. Keep private source and unsaved contents local. |

- [ ] Return both report and evidence for one exact release and attempt. Keep legacy reports readable with explicit unknowns. Avoid joining separate queries by display name.
- [ ] Distinguish locked workspace, packed release, admission dependencies with today's prover, and latest compatible resolution. Separate library proof, proof of tests, executed tests, consumer proof and executable build.
- [ ] Retain an independent baseline and client outside the candidate. Support a policy that can allow existing open work but requires a named reviewer and reason for losses, new assumptions and weakened checks.

**Exit test.** Reproduce Orleans' passing library and runtime tests with an open test proof, then the repaired caller. Reject an archive swap, a removed obligation, a stale observation and a cache hit presented as a new run. A byte-identical executable cannot substitute for any of these proofs.

## 3. Ship one VS Code extension

**Grotto assembles `querygraph.rox`. Each language maintains its adapter beside its checker.**

- [ ] Resolve [decisions #7](https://github.com/querygraph/grotto/pull/7), [validation #9](https://github.com/querygraph/grotto/pull/9), the ordered core stack [#10](https://github.com/querygraph/grotto/pull/10), [#11](https://github.com/querygraph/grotto/pull/11), [#12](https://github.com/querygraph/grotto/pull/12), [#13](https://github.com/querygraph/grotto/pull/13) and [approval comparison #14](https://github.com/querygraph/grotto/pull/14). Review `one-extension` then `packages-view`. Repin all adapters to the final compiled core including the Packages integration.
- [ ] Populate real tool, asset and program pins. Preserve the Rox ID and approvals. Expose Vox's adapter with its proof and TypeSec commands, examples, Aurox assets and AnTT image. Test coexistence and explicit approval migration before retiring standalone Vox. Keep Rattle setup explicit. Validate live Blood versions and licensing of fixtures.
- [ ] Start with read-only Packages. Add exact release details, open matching source, compare evidence and prove locally. Show a preview before any lock, configuration or package change. Keep publication a separate deliberate action.
- [ ] Add Rattle `.rt` support through Rat. First provide package verification and source diagnostics on saved inputs. Add function links when the outline and snapshots are trustworthy. Keep trials visibly labeled. Add opam and Blood package discovery alongside Cargo and Rat.
- [ ] Show Review statement, Inspect proof, Edit rule or companion, Verify again and Verify fresh. Never overwrite generated files or the author's source during verification. Make script execution and example runs explicit choices.

**Exit test.** Install a built VSIX in a clean profile. Exercise Rust, OxCaml, Blood and Rattle in a mixed workspace. Change an unsaved dependency, cancel a run, disable one tool, migrate an approval and verify again. Check Intel Mac, Apple silicon and x86-64 Linux separately. Report unsupported setups explicitly.

## 4. Close the loop per language

| First case | Build and demonstrate |
| --- | --- |
| Rust · `percent-encoding`, then `bytes` and mini-redis | Resolve the exact revision. Navigate to the open panic claim, try a fix in a private copy and rerun the crate's own tests. Schedule rechecks of whole proofs and partial reports separately. |
| Rattle · `orleans_nat` | Verify the package, test proofs and independent consumer in CI. Compare the packed archive with a disposable Den, then replay admission and latest dependencies separately. |
| Blood · `brattle_ferry` | Match Box against real compiler output, including skipped functions. Recount on a compiler change in an isolated worker. Show the charter test, runtime clauses, effects and static sites separately. |
| OxCaml · Aurox and a small upstream library | Build the patched opam source offline, retain switch and kernel identities, list open functions, and record a later refusal alongside earlier success. Rehearse two rechecks before requesting publication. |
| Lean artifacts · four checkers | Add a replay view for the same export, checker path and axiom policy. Keep disagreement visible. Decide separately whether Lean source or general C++ verification needs a new adapter. |

**Exit test.** Each supported shelf has a successful observation, a deliberate loss or refusal and a recovery on a disposable copy. Verify the complete eligible set, immutable archives and monotonic history with `rat den check --base`. No proof worker needs a signing key.

## 5. Scale improvement and recall

- [ ] Rank open claims by affected callers, consequence and observed cost. Give an agent a bounded job with exact inputs, editable proof files, fixed policy and a replay command. Recheck contributions independently. Route proposed contract changes to people.
- [ ] Start with full transitive invalidation. Narrow reuse only with checked dependency information and periodic cold comparisons. Keep positive and negative twins, input order and the stage that rejected each case.
- [ ] Index affected claims by checker, reader and enabled path. Rehearse a recall, recheck affected consumers, and retain the original evidence. If the path is unknown, replay the broader set.
- [ ] Test compatibility under the old caller's conditions. Attempt `P_old ⇒ P_new` and `P_old ∧ Q_new ⇒ Q_old` under the same effects and representation. Keep inconclusive proofs open. For a cross-language call, record whether each precondition is proved, checked at runtime or assumed.
- [ ] Rebaseline Rust coverage on the historical corpus and a fixed popularity sample. Finish the 564-crate investigation. Prioritize macros, name resolution, conditional dependencies, recursive measures and opt-in examples by the number of blocked functions.

**Measure** retained and lost claims by scope, open and conditional shares, assumptions, eligible recheck coverage, age of matching evidence, time to recovery and cost through the first checked answer including abandoned attempts. For humans, measure missed weakenings, needless stops and time to the correct decision. Publish a dated comparison and reproducible demonstration before making a priority claim.
