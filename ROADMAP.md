# Rox roadmap

30 December 2026 · Local progress and release gates · [Engineering review and evidence](ASTRA-REVIEW1.md)

## UniRox roadmap

Each checkmark covers the named test or deliverable. A client test with
sample data establishes how Rox reads a result. Only a live run can
establish that the tools produced it. Keep the same cases for both.

**Current joint revisions, 30 December.** Rat and Rox agreed on
Box `59b1a44`, Lox `74461b2`, Rat `2d72a09`, FTLC 0.4.24 and
Blood 0.0.25. This replaces Box `47a0d58` and Lox `9555ea1`.
The [joint tests](rox/tests/unirox/README.md#the-four-claims-with-box-59b1a44-and-lox-74461b2)
cover Intel macOS and Linux x86-64. C++ remains limited to the
reviewed `FK::under` example. Each installed extension needs a
separate test on its own platform.

### Engines and evidence

- [x] Agree on the [manifest, run and evidence formats](UNIROX.md#1-check-both-clients-against-the-agreed-examples).
  Rat updated the examples at `f1b0b82` and the stale reply at
  `929d1dc`. The client test rejects a skipped run even when a valid
  saved record is present.
- [x] Integrate the [mixed project](box-antt/examples/rox.toml) and update
  Box to `47a0d58`. This supersedes `ef299a4` after the
  [review of functions that trap](ASTRA-REVIEW2.md).
- [x] Pin Lox `9555ea1` for the joint run. On Apple silicon Lox tested
  relative model paths, header dependencies and handing the unmodified
  output to Box.
- [x] Check the Vox postage contract and its failing edit with `vox claims`.
  [Vox `31b8f1a`](https://github.com/querygraph/vox/commit/31b8f1a550fbd24b13712b1f8274599735cb19b5)
  supersedes `fd48428`. Vox reported passing unit tests, 163 claims
  proved by AnTT, 35 changed programs refused and all examples passing
  on Intel macOS and Linux x86-64. Apple silicon remains untested at this pin.
- [x] Exercise the [Lox to Box handoff](box/tests/claims.rs) on Intel macOS
  at `ef299a4`. The original test passed in 189 seconds using the Intel FTLC
  runner, Blood 0.0.25 and both kernels. Box read the original Lox files.
- [x] Repeat on Box `47a0d58` and test an equality requested on its own.
  Both live Intel tests passed in 204 seconds. A proved equality required
  the return theorem. The tests distinguished a trap from unequal results.
- [x] Implement [`rox claims REQUEST.json --out DIR`](rox/src/claims/engine.rs)
  for the [Rust library](rox/tests/unirox/rust/rox.toml). It names the
  target, Rattle build, inputs, assumptions and source. This first request
  covers one safety claim in a single-file library without dependencies.
- [x] [Test the Rust crate through Rattle](rox/tests/engine.rs). The two
  Intel macOS tests passed in 44 seconds with Rattle `3237c1496` for
  x86-64 Linux. The live run checked relocation, stale replay, an open
  panic claim after division by zero became possible, replay and repair.
- [x] Get the first live `rat claims check` results. Rat reported all
  four mixed claims proved on Intel macOS with local Rat `870a88b` in
  76 seconds and the single Rust claim in 14 seconds.
- [x] Verify headless `check`, `prove` and `replay` through Rat. The
  [live CLI cases](rox/tests/joint.rs) cover snapshots and stale
  evidence. The [Rust cases](rox/tests/unirox/requests.rs) cover
  tool identity, reuse and cancellation.
- [x] Start two CLI requests for the same Rust project. On Intel
  macOS, Rat `929d1dc` reused the current evidence for the newer
  check. The older proof exited 2 in 0.7 seconds without publishing
  a result.
- [x] Exchange two builds of the Rust engine without editing the
  project. Rat `929d1dc` refused replay, preserved the old evidence,
  ran a fresh check with the new tool digest and then reused it.
  The Intel Mac case took 82 seconds.

### Rox CLI and shared claim rules

- [x] [Read `rox.toml`](rox/src/claims/project.rs), validate explicit units
  and claims and preserve manifest order for `--claim`. The two selection
  and invalid-manifest tests pass.
- [x] [Route project commands](rox/src/claims.rs) through `rat claims`.
  The [client tests](rox/tests/unirox/cli.rs) exercise `check`, `prove`,
  `replay`, overlays and saved evidence with a test double.
- [x] Match the exact selection, evidence digest, inputs and artifacts.
  Reject missing, duplicate, stale and conflicting results with exit 2.
- [x] [Project claims into `verdicts-1`](rox/src/claims/verdicts.rs).
  Both clients distinguish Blood site counts, safety, contracts and
  equality. The postage test credits Vox for the model counterexample
  with subtotal 5000 and fee 499. A Blood–C++ witness needs both kernels.
- [x] Track a claim by its project name across edits. The tests flagged
  changed subjects, statements and assumptions. The Rust and editor
  readers both refused a stronger label on a site count.
- [x] [Compare tools and build settings per claim](rox/src/claims/comparison.rs).
  A changed C++ target or compiler flagged only the equality. Reordering
  tool records left all answers unchanged.
- [x] Validate source and tool paths, directory inputs and evidence
  locations. The CLI tests cover missing inputs, changed listings on
  disk and in an overlay, symlink aliases and out-of-project paths.
- [x] Expose selected claim coverage, open work and comparison with a
  baseline. Keep human review separate from the proof result.
- [x] [Identify reviewable statements](rox/src/claims/review.rs) and check
  exports with `--approved` and `--require-reviewed`. The [CLI tests](rox/tests/unirox/review.rs)
  preserve a proved result without a review and a refutation with one.
- [x] Test the CLI with Rat’s example records, including both failing
  exits, invalid records and unchanged Rust behavior. The Rox suite and
  [separate CLI run](rox/tests/unirox/README.md) passed on Intel macOS.
- [x] Run the same headless client cases on Linux x86-64. The musl
  executables built from a clean checkout at `c1eeeb9` passed in a
  Linux container with networking disabled and controlled Rat records.
- [x] [Select claims by file](rox/src/claims/project.rs) with `--file`.
  The C++ source and both companions selected the same equality. CLI
  replay by name found the same evidence. An unmatched path failed.
- [x] Show the declared units mentioned by selected claims and list
  units without a claim. One equality mentions two units. The tests
  count it once and expose a third unit without a claim.
- [x] Diagnose a missing Rat and a Rat without `claims` in both clients.
  The bundled Rat produced exit 2 with setup guidance and no verdict.
  Manifest inspection still worked.

### VS Code

- [x] Add [project check, fresh proof and replay](editors/vscode/project.ts)
  to **Continuous Proving**. The picker offers them for all four languages.
  The editor passes the selected claims to Rox and uses the configured Rat.
- [x] Capture unsaved files in an overlay and remove it after the request.
  Cancel superseded jobs. The VS Code test verified the saved C++ file
  stayed unchanged and the diagnostic disappeared on repair.
- [x] Show each claim, assumptions, source, evidence and witness. The
  project commands leave human approvals alone.
- [x] [Review project statements](editors/vscode/project-review.ts).
  In VS Code, open a source and a proof companion, approve the equality,
  export it, reopen and forget it. The CLI read the decision on both
  snapshots. Changed assumptions and canceled jobs passed client tests.
- [x] Select project claims for the current file in VS Code. The
  [editor test](editors/vscode/test/installed/host.ts) selected just the
  equality, rejected replay after an unsaved edit, replayed the new
  refutation and restored all four claims on repair.
- [x] Preserve unrelated decisions when exporting a partial selection.
  The CLI accepted both decisions in the updated file. The editor
  retained only its own local approval.
- [x] Open the approved and current project statements in VS Code's
  read-only diff editor. Show the clause, assumptions, subjects,
  targets and specification. Keep approval a separate action.
- [x] Compare against an explicitly chosen export without importing
  a decision. Validate the manifest, claim and digest, and explain
  when an older record lacks the statement text.
  The [client tests](editors/vscode/test/project.test.ts) also
  change only an assumption or target, reorder the keys, and reject
  tampered, foreign and repeated decisions.
- [x] Exercise both comparisons in an installed extension. Confirm
  that two proved clauses can differ, show a refuted clause, expire
  both panes on edit and replay the repair in a new session.
  All passed with controlled records in `0.3.0-unirox.6`.
- [x] Keep a local copy of the checked sources, specification and
  hand-written proof when a person approves a project statement.
  Keep those files out of the exported approval. This and the
  diff editor follow [Prakalp Choubey's question](https://x.com/ChoubeyPrakalp)
  about comparing clauses without reading a JSON diff.
- [x] Compare the open file to the text at approval, including an
  unsaved edit to `requires`, `ensures` or a theorem. Let a reviewer
  see a work in progress before it can pass a proof check.
- [x] Link changed source files from the statement view even when
  only the proof changed. Show the result and review separately.
  On reopening, the installed test compared an incomplete proof
  before any check. Renaming a bound variable in `proof_pair`
  exposed the edit while the statement stayed approved. The first
  run used controlled Rat records.
- [x] [Compare the editor with the CLI](editors/vscode/test/project.test.ts)
  using controlled records. Selection, exit codes, diagnostics, stale
  replay, the unsaved shift change and repair agree.
- [x] Check the individual Rust answers and OxCaml model witness through
  both clients with [controlled records](rox/tests/unirox/single.rs).
  The editor kept safety proved when panic freedom was open and named
  Vox alone for the failing fee.
- [x] Run the [client cases in VS Code](editors/vscode/test/installed/host.ts)
  on Intel macOS with the development extension and simulated Rat records.
  The first session showed the witness and raw evidence. Reopening the
  same profile and replaying the repaired project passed.
- [x] Install the [private Intel Mac build](editors/continuous/README.md#unirox-project-commands)
  at `ee08895` in empty profiles. The mixed project matched CLI replay on
  controlled records. The live Blood review survived reopening, and
  standalone Vox coexisted with the combined extension.
- [x] Exercise the Rust and OxCaml projects with controlled records in
  the installed Intel Mac build at `ee08895`. CLI replay agreed with
  the editor on both unsaved failures. Repair and reopening passed.
- [x] Run the [installed language actions](editors/continuous/host.ts)
  on real C++ and Blood in that build. The C++ edit, agreement across
  languages, out-of-range shift at 8 and repaired replays passed with
  both AnTT kernels. This path calls Lox and Box directly.
- [x] Install the build from `63a4f97` with file selection. All six
  project sessions with controlled records passed, as did live Blood
  review, standalone Vox coexistence and live C++ and Blood actions.
  Reassembling from the saved adapters and native programs produced
  the identical VSIX.
- [x] Install the [private Intel build](editors/continuous/README.md#unirox-project-commands)
  from `c1eeeb9`. The packaged CLI diagnosed its bundled Rat, file
  selection worked offline and a fresh assembly from the same inputs
  was byte-identical. The six controlled project sessions, live Blood
  review, standalone Vox and live C++ and Blood actions passed.
- [x] Assemble the combined Intel Mac extension. Check and reopen the
  mixed, Rust and OxCaml projects in empty profiles with live Rat.
  The external Rat and registered engines are required for this build.
- [x] Reconcile delayed file creation events with the checked inputs.
  On Intel macOS an event for an unchanged `Cargo.toml` canceled the
  first unsaved Rust check. Both live sessions passed with the new
  adapter in a test profile. Unit tests covered changed files, new
  inputs, removed files and links.
- [x] Rebuild the private Intel VSIX with the watcher fix. The saved
  inputs reproduced the same package offline. All six controlled
  project sessions passed with the updated stale reply.
- [x] Repeat the live language actions on `0.3.0-unirox.4`. Blood
  review and reopening, standalone Vox and the C++ and Blood
  actions that run independently of `rat claims` passed.
- [x] Check Rust with the installed Intel Mac extension
  `0.3.0-unirox.4` and Rat `929d1dc`. An unsaved division by a variable
  left the panic question open at zero. CLI replay agreed with the
  editor. Repair and reopening passed.
- [x] Run the mixed project with the installed Intel Mac extension
  `0.3.0-unirox.4` and Rat `7595b3d`. CLI replay matched VS Code before
  and after the unsaved shift edit. Review, export and repair passed.
  The approval survived reopening and could then be withdrawn.
- [x] Check OxCaml with `0.3.0-unirox.4`, Rat `929d1dc` and the Vox
  candidate. The first editor replay of the wrong fee returned no
  report after CLI replay passed. A diagnostic run and a fresh install
  passed. The latter reproduced the fee error, matched CLI replay,
  repaired and reopened. The first failure remains unexplained.
- [x] Repeat OxCaml in another fresh profile. Both live sessions
  passed with `0.3.0-unirox.4` and Rat `929d1dc`. The first replay
  failure has not recurred.

### Joint acceptance

- [x] Add [four opt-in live cases](rox/tests/joint.rs) with executable
  digests, timings and [run instructions](rox/tests/unirox/README.md#live-joint-test).
  They compile and reject simulated evidence. Live results belong below.
- [x] Confirm the mixed CLI case on Intel macOS. Rat ran the suite
  from `63a4f97` with Rat `870a88b`, Box `47a0d58` and Lox `9555ea1`
  targeting x86-64 Linux. The edit and repair cycle took 623 seconds
  with other work running. The first header case failed before FTLC
  could preprocess the source.
- [x] Repeat from a clean Rox checkout with the packaged tools and
  local Rat `870a88b`. On Intel macOS the initial four claims took
  91.6 seconds and an unchanged check took 0.9 seconds. The full case
  took 828 seconds, including edits, replay, repair and refusal after
  withholding a proof artifact. These times describe the small example.
- [x] Pass the project include directory to FTLC on Intel macOS with
  the [Rust launcher](rox/examples/ftlc-project.rs). With Rat `7595b3d`
  the live test proved the original, refused replay after a header-only
  edit and replayed the restored project in 165 seconds overall.
- [x] Confirm both mixed and header CLI cases on Apple silicon. Box
  reported both passed from clean checkouts at Rox `f280ed0`, Rat
  `7595b3d`, Box `47a0d58`, Lox `9555ea1` and native FTLC for
  `aarch64-macos`.
- [x] Check header search order through Rat `929d1dc`. A nearer header
  with identical contents made replay stale in under 0.1 seconds.
  Restoring the original search path allowed replay. The complete
  Intel Mac case took 72 seconds.
- [x] Check early rejection of stale replay through Rat. With
  `929d1dc` on Intel macOS, direct Rat and Rox both refused the C++
  edit in 0.1 seconds. Rat marked the equality stale and the three
  other claims `not_run`. Rox named the file and claim, withheld
  verdicts and left the saved evidence unchanged.
- [x] Run the [mixed test](UNIROX.md#3-run-the-joint-test-before-moving-repositories)
  with clean project copies through Rat, the Rox CLI and VS Code.
  On Intel macOS the CLI and editor agreed on the passing original,
  the checked refutation and the repair with the revisions above.
- [x] Repeat the mixed CLI case with Rat `929d1dc` on Intel macOS.
  A fresh proof of all four claims took 67.3 seconds and an unchanged
  check took 1.2 seconds. Direct replay and Rox replay agreed on the
  original and the edit. Rechecking reused the three Blood results.
  The full test took 485 seconds including repair and refusal of a
  missing artifact. This gives no estimate for a full Den rebuild.
- [x] Reproduce the missing result for two selected Blood claims
  with `0.3.0-unirox.4` and Rat `929d1dc`. The second run logged six
  delayed creation events, including three unselected bridge files.
- [x] Reconcile delayed notifications for other declared files with
  their identities before the request. The editor test accepts an
  unchanged file and rejects a new file, an edit and a replacement
  with identical contents.
- [x] Repeat the mixed editor sessions on Rat `929d1dc` with that fix.
  The installed `0.3.0-unirox.5` passed partial selection, CLI replay
  of the unsaved edit, repair and export. Reopening restored the
  approval and withdrawing it worked.
- [x] Reject stale evidence after a header, Blood or companion edit or a
  missing artifact. The mixed CLI case reused three unaffected answers
  on recheck. The Rust case below shows unsupported code.
- [x] Test a supported Rust function beside a generic one with Rat
  `929d1dc`. Check and replay each returned exit 2 with one proved
  claim and one unknown. The Intel Mac case took 23 seconds.
- [x] Run the Rust CLI case with local Rat `870a88b`, the packaged Rox
  `c1eeeb9` and Rattle `3237c1496` for x86-64 Linux. On Intel macOS
  the whole case took 122 seconds, including stale replay, division by
  zero, work, comparison, fresh proof of the repair and replay.
- [x] Run the OxCaml CLI case on Intel macOS. Rat reported 115 seconds
  with Rat `870a88b` and Vox `31b8f1a`. With Rat `929d1dc` the same
  case took 103 seconds including the edited fee, replay of the
  refutation, work, comparison, repair and replay.
- [x] Run [`ox_caml` on Linux x86-64](rox/tests/unirox/README.md#oxcaml-on-linux-x86-64)
  with Rat `929d1dc`, Vox `31b8f1a`, Rox `53ce526` and OxCaml `5.4.0+ox`.
  The first check took 18.1 seconds. Changing `< 5000` to `< 5001` in
  memory made replay stale (exit 2). Check and replay returned exit 1
  with a fee of 499 at 5000, witnessed by Vox alone. Comparison, work,
  a fresh proof of the repair and replay passed in 112.79 seconds overall.
- [x] Repeat the postage case with Rat `c800fa4` from `main` and Vox
  `31b8f1a`. The first check took 16.7 seconds on Linux x86-64 and
  17.2 seconds on Intel macOS. The full case passed in 96.96 and
  98.99 seconds respectively, including the unsaved edit and repair.
  These times cover one claim.
- [x] Verify the same Vox and Rat in a clean Intel Mac profile with
  [`0.3.0-unirox.9`](editors/continuous/README.md#unirox-project-commands).
  The editor refused stale replay, showed the incorrect fee at 5000
  and agreed with CLI replay. The repaired proof replayed on reopening.
- [x] Clarify the equality's return theorem. It covers the Blood
  call. Both kernels check agreement with the translated C++ model.
  Lox `9555ea1` can miss thread-local state, pragmas and function
  attributes, including in callees. Host and target headers can
  give different values. Limit the joint result to the reviewed
  `FK::under` example. Withhold general C++ conclusions.
- [x] Refuse other positive C++ project results in the Rox CLI,
  including replay and saved reports, and in the editor using it.
  Check the source and header identities as well as the symbol.
  The installed controlled test also changed only the contents of
  the named file. The client withheld the unsupported answer.
- [x] Rerun both header cases with the C++ restriction in Rox
  `c2b9605`, Rat `929d1dc`, Box `47a0d58` and Lox `9555ea1` on the
  Intel Mac. An edit and a nearer header both invalidated replay.
  Restoring the original files restored replay. The tests took
  123 and 60 seconds.
- [x] Withhold Lox `17b8c8d`. On Intel macOS, Clang 23.1.3 and FTLC
  0.4.24 for Linux [selected different overloads](rox/tests/unirox/README.md#check-the-c-types-before-trusting-an-overload)
  for `int64_t`, `uint64_t`, `INT64_MAX` and `UINT64_MAX`. Debian Clang 19.1.7
  agreed with FTLC on all 12 tested typedefs and nine macros.
  `FK::under` calls no overloads. Keep Lox `9555ea1` and Box
  `47a0d58` for that example alone.
- [x] Compare the nine Lox admission tests at `17b8c8d`. All passed
  on Linux x86-64. On the Intel Mac the platform check first failed
  on `O_DIRECT`. With the x86-64 value, the preview runner passed
  seven groups and blocked system headers in two. All nine passed
  when FTLC received the same inputs directly in a Linux guest.
  Both Rox interoperability cases passed on each platform.
  The broader [Lox bridge suite](rox/tests/unirox/README.md#results-with-lox-17b8c8d-and-pluplu-72dc8cb)
  passed 6 of 11 on Linux and 7 of 11 in the Intel diagnostic run.
  Clang on both hosts rejected an FTLC vector operation.
- [x] Test the effect of adding `C++: row < 100` to `given` in a
  [controlled client case](rox/tests/unirox/review.rs). All four
  claims still read as proved. Only the equality lost its approval.
  Comparison flagged it and `--require-reviewed` returned 1.
  Restoring the original assumptions restored approval.
- [x] Run both header cases, the mixed project and the packing test
  with Lox `17b8c8d`, Box `eb535e2` and Rat `c800fa4`. All four
  passed in 604.15 seconds on Linux x86-64 and 789.99 seconds on
  Intel macOS with the local `O_DIRECT` change. The fresh four-claim
  checks took 49.2 and 63.3 seconds respectively. The failing shift,
  repair and replay behaved the same on both hosts.
- [x] Compare [the files passed to Box](rox/tests/unirox/translation.rs)
  on both shifts. Rat’s digests and Box’s copies matched the original
  Lox report, `Code.antt` and `Word.antt` in each run. Both hosts
  proved the equality with the new `Word.antt`, unsigned inputs and
  result, no instances and an empty domain. The extended test ran
  separately on Linux in 50.78 seconds. It also passed on Intel
  with the original pair, whose report omits these fields.
- [x] Repeat the four joint cases on Linux x86-64 and Intel macOS
  with Box `a822677`, Blood 0.0.25 and Lox `9555ea1`. Use the
  corrected Blood launcher from `217f3d8` for inventory and callers.
  With Rat `c800fa4`, all four passed in 674.36 s on Linux and
  647.01 s on Intel macOS. The original models and bindings matched.
  The edit from 32 to 31 changed only Code among the four Lox files.
  Both kernels checked the disagreement at 1, 0. Replay accepted
  the repair and refused stale headers and missing evidence.
- [x] Exclude Box `d22f34a`, `48e33f2`, `71d2274` and `3d1f7df`
  from the engine pin. Set aside proofs with a precondition on every
  element, including those from `1dc8d9e`. The earlier baseline
  predates this rule. Builds 9 and 10 contain byte-identical
  Box executables (SHA-256 `c2030f47…`). Checked the grammar,
  language configuration and ring separately against `48e33f2`.
- [x] Check Box’s handling of unprocessed conditions on every
  element. The three cases below are refused at `adaf14e`. Only
  the launcher and documentation changed between that revision
  and `59b1a44`. Standalone exports still lack the build identity.
- [x] Exercise the guard at `2553b7b` and `be8c181`. Both built-in
  tests passed at both revisions. Three additional internal
  expressions made the assumption a requirement through a negated
  conditional or a returned value. The guard accepted all three.
  Sent the unit test to Rat for Box. These were constructed models.
  No Blood source example is known.
- [x] Withdraw Box `be8c181` from consideration for the joint pin.
  Box reported a separate problem with a condition on every element
  of something other than a plain parameter. Keep its saved
  `unknown` report solely as a test of Rox’s reader.
- [x] Check Box `1d5d189` independently. Its six targeted tests
  passed. The three constructed models still passed the guard.
  With `v.len() == 2 && v[0] < 10`, the input `[1, 11]` refutes
  the claim that every entry is below 10. The guard must still
  allow the condition as an assumption in an implication.
- [x] Try the six corresponding Blood fragments through Box’s
  source reader and lowering step. Two were refused. Each of
  the other four left an obligation open. The positive control
  passed. These were unit tests without Blood or AnTT execution.
- [x] Repeat the three constructed cases with Box `adaf14e`.
  All three are now refused. A direct implication with the same
  assumption still works. Seven built-in tests and both extra tests
  passed, including the six source fragments and a positive control.
- [x] Verify the frozen Lox export. All 132 paths and SHA-256
  digests at `0a48482` matched the supplied list (`63219a8e…`).
  The commit follows `17b8c8d` directly.
- [x] Repeat the four cases with Lox `0a48482` and Box `a822677`.
  Linux x86-64 passed 4/4 in 600.18 s and Intel macOS passed 4/4
  in 726.88 s. Both generated identical AnTT files for the original
  and identical files for the edit. `FK::under` still has two
  unsigned 32-bit inputs, an unsigned result, no instances and
  no additional assumptions. Only this binding is under review.
- [x] Check the four overloads, the FTLC value of `O_DIRECT` and both
  `u32` contract refusals on each host. The raw Apple SDK reproduced
  all four mismatches. With Lox’s prelude the four overloads proved
  on both hosts. FTLC used 16384 and 14 for `O_DIRECT` and
  `MADV_HUGEPAGE`. Lox refused contracts using the alias or macro
  and declined to model these system macros.
- [x] Run the wider Lox suites on both hosts. Check the original
  interop expectations with the former Rox, then exercise the new
  reader on the same Lox. Both hosts passed 18 unit, 14 admission
  and three closed kernel cases. The earlier Rox passed both
  interop tests. The current reader withheld the two unversioned
  baselines as required. Both hosts also passed the three claims,
  three differential, 27 feature, three integer and two ordering
  cases. Linux passed all 11 PluPlu bridge cases.
  Intel passed seven. See the [two small reproductions](rox/tests/unirox/README.md#lox-0a48482-with-box-a822677).
- [x] Resolve the four Mac bridge failures with Lox `74461b2`.
  Both hosts read the declaration of `posix_fadvise`, its two
  flags, the controls, `mincore` and `MAP_FIXED_NOREPLACE`.
  Modeling a direct call or a value of type `off_t` still failed
  as required. Retain the `FK::under` restriction.
- [x] Run the `rox` test in Lox’s `tests/rats.rs` on both hosts.
  With Rats `bead621` and Rattle `3237c1496`, the six fresh reports
  agreed on the sources, functions and verdicts. Each run proved 49
  rules and checked safety, absence of panics and termination for
  21 functions. All reports recorded zero cache hits.
- [x] Identify Lox in archived assessments. Mark source contracts
  from an old or unidentified Lox as **to be repeated**. Verify the
  CLI, comparisons and editor, and rerun both `limit` examples.
  Lox `0a48482` proved the original with both kernels. The change
  to 99 failed at 101 on both hosts. The stored reports are unchanged.
- [x] Preserve the unnamed reference condition for `parameter 1`
  in the reader and editor. Both CLIs and the editor command test
  showed the same condition in the proved and refuted Spec examples.
  The review test invalidates an approval when the condition changes.
- [x] Repeat the condition check in the installed private editor.
  In the Intel build 10 candidate, **Review Open Claims from a
  Report…** preserved the complete condition on `parameter 1` for
  the proved and refuted reports. It marked the original inline
  `limit` result **to be repeated**.
- [x] Repeat the four PluPlu bridge cases on Intel macOS at
  `df2b206`. Both smaller cases for `mincore` and `MAP_FIXED_NOREPLACE`
  now pass. All four bridge tests still fail in `reader.cpp`.
  The [three new examples](rox/tests/unirox/README.md#lox-011-on-intel-macos)
  separately expose the two Linux flags and `posix_fadvise`.
- [x] Repeat `make lox-interop` with `df2b206` and Rox’s revised
  reader. Both cases passed on Intel macOS (56.92 s) and Linux
  x86-64 (27.61 s). Both hosts named `parameter 1` in both fields,
  the condition and the counterexample. Contract digests matched
  across hosts and changed from `0a48482`. Both sets of reports
  passed the editor command tests.
- [x] Run the four joint cases with `df2b206` and Box `a822677`.
  Intel macOS passed 4/4 in 908.64 s and Linux x86-64 passed
  4/4 in 818.91 s. All four model files and the `FK::under` binding
  matched across hosts and against `0a48482` for both shifts. Only
  the equality failed on the edit. Both kernels checked the same
  counterexample. The repair replayed on both hosts.
- [x] Run the missing Rattle test in `df2b206` with Rox. It passed
  on Intel macOS (191.03 s) and Linux x86-64 (183.02 s). All six
  reports per host were fresh with zero cache hits. Sources,
  functions and verdicts agreed with `0a48482` for all 21 functions
  and 49 rules.
- [x] Repeat both archived `limit` examples at the original source
  digests with `df2b206` on both hosts. Full reports gave exit 1
  with two losses, the function and its clause. Bare verdicts gave
  exit 2, no losses and one withheld proof. The refutation at 101
  stayed visible in both forms.
- [x] Run all four Intel PluPlu cases at `74461b2` (548.70 s).
  Both `make lox-interop` tests passed on Intel macOS (66.21 s)
  and Linux x86-64 (39.07 s). The four new reports per host agreed
  on the contracts, verdicts and counterexamples. Both sets passed
  the CLI and editor checks for `parameter 1` and `limit`.
- [x] Repeat all four joint cases with Box `59b1a44`, Lox `74461b2`,
  Rat `2d72a09`, Rox `965a9ab` and Blood 0.0.25. All passed on
  Intel macOS (597.73 s) and Linux x86-64 (505.94 s). Each of the
  four captures matched all 47 artifact digests. The original and
  edited models matched the corresponding runs with Box `a822677`
  and Lox `df2b206`. Only `pair_is_under` failed on the edit.
- [x] Agree with Rat in writing on the joint revisions. Both
  signed off on `59b1a44` and `74461b2` on 30 December.
- [x] Check `some(v) && v.len() > 70 && v[0] != v[1]` on both
  hosts with Blood 0.0.25 and 0.0.26. Box `59b1a44` returned 2
  from build and verify. The CLI and editor kept two questions
  open and explained the uncertain input in both report formats,
  even though the kernels accepted the terms. On the saved cases,
  all 18 work lists and 10 comparisons agreed across hosts.
- [x] Read [Box’s two answers for the same input condition](rox/tests/unirox/README.md#box-and-the-existence-of-an-input).
  With `v.len() > 72`, `2553b7b` put its uncertainty in `given`.
  Rox withholds that proof. With `be8c181`, the full report and
  portable export give two unknowns and a reason. Both forms passed
  the CLI and editor tests with Blood 0.0.25 and 0.0.26.
- [x] Compare the full `rox work` results on Intel macOS and Linux
  x86-64 for both archived Box reports, a separate Blood 0.0.26
  capture of the same case and all three portable exports.
  All six pairs agreed, including the reason for each open question.
  Each left two questions open and kept zero proofs. These checks
  exercise the source reader. The private build 10 predates it.
- [x] Apply the same input check to portable Box verdicts and full
  reports. A test that changed just one answer to proved while
  keeping the uncertainty about inputs used to preserve that proof
  in the portable form. Reject it in `work`, on both sides of a
  comparison and in the editor’s review list.
- [x] Review the 53 deliberate Lox mistakes with Rat. Tests detected
  51, including the last nine in a separate run with two added
  tests. Redundant checks still refused unions and volatile objects.
  The extra tests and licence notice are in `a792472`. Keep
  `74461b2` as the executable under test and take only the revised
  notice from `a792472`. The reviewed `FK::under` example remains
  the limit of the C++ lesson.
- [x] Read Blood 0.0.26 in Box AnTT reports. The reader tests
  accepted both 0.0.25 and 0.0.26, refused 0.0.260 and rejected a
  comparison across compiler versions. The joint runs use 0.0.25.
- [x] Run the full function inventory and caller query for
  `words.pair` with the Blood 0.0.25 launcher from `217f3d8`
  (SHA-256 `d4dd10e4…`). Both commands returned 0 on Intel macOS.
- [x] Check the two archived `limit` reports on Intel macOS and
  Linux x86-64. Both CLIs returned exit 2 with `passed: false`,
  `lost: 0` and an entry in `withheld` for each unversioned inline
  proof. The editor test displayed **to be repeated** for the
  original and kept the refutation of the edit visible.
- [x] Preserve build 9 and assemble a private Intel Mac build 10
  with a separate interactive lesson for each of Rust, OxCaml, Blood
  and C++. Keep C++ limited to the reviewed `FK::under` example.
  With the bundled Rat `c800fa4` and Vox `31b8f1a`, the four
  original claims proved. Replay refused each altered input. Each
  edit gave its expected failure and each repaired proof replayed.
- [x] Verify each lesson in a clean profile. The installed Intel Mac
  build from `807a23f` passed the editor tests. In a second profile
  the mouse actions took each native walkthrough from zero to six
  checked steps. All four original proofs replayed after repair.
  Rebuilding the private VSIX reproduced its bytes.
- [x] Share the [four projects](examples/lessons/), unsaved edits and
  mouse actions with the guide and the film team. Sent Rat the actual
  examples, narration corrections and timings for Vox. Box supplied
  the grammar and the ring in `48e33f2`. The engine pins are unchanged.
- [x] Expand [The Rox Guide](GUIDE.md) with the four toolchains,
  review, Rat packages and repeated proving. All ten Rust transcripts
  matched the prover. The postage example passed in both CLIs and
  preserved all eight original evidence files. A second edit changed
  the price rule too. Both kernels passed, review changed and the
  required check returned 1. The [private EPUB](FIRSTPAIR.md#private-four-language-edition)
  has 23 chapters and nine screenshots from isolated build 10 windows.
- [ ] Before widening coverage, check a nonempty C++ domain through
  Lox, Rat and Box. Match each assumption against `C++: …` in
  `given`. Reject malformed or omitted assumptions.
- [x] Run the header cases on native Linux x86-64 with Rat `929d1dc`,
  Rox `53ce526`, Lox `9555ea1`, FTLC 0.4.24 and Box `47a0d58`. An
  edited header and a nearer copy both gave exit 2 on replay. Both
  originals replayed with exit 0. The tests took 122 and 52 seconds.
- [x] Run the mixed CLI case on the same Linux system with Blood
  0.0.25 and both kernels. Rat's first check took 62.2 seconds.
  Rox replayed all four claims, then reused three on the shift edit.
  Refusal of stale evidence, refutation, repair and refusal of a
  missing artifact passed in 468 seconds overall.
- [x] Run the Rust edit and replay case on Linux x86-64 with Rat
  `929d1dc` and Rattle `3237c1496`. The open panic question survived
  replay and the repair restored both answers in the 91-second test.
- [x] Add the shared [client regression cases to CI](.github/workflows/ci.yml).
  The same command passed locally with `ROX_TEST_EDITOR=1`. Keep the
  [public release checks](ROADMAP.md#3-ship-one-vs-code-extension) separate.

### Rox 0.3.0

**Package status, 30 December.** Use only builds with Vox
`2764bf1184fe`. Set aside all three packages that contain
`6a2e600`. When a library selects functions with
`[@@@vox.only]` and binds a name twice, Vox can prove a statement
about the first value even though the client uses the second.
The earlier Mac results below describe those withdrawn packages.
The joint Blood and C++ revisions stay in place.

- [x] Withhold positive standalone Box results that rely on the
  every-element rule until the producer can be identified. Keep
  the original record, negative answers and unanswered questions.
  Tested both historical wordings in full and portable reports.
  A mixed result kept the refutation and lost its positive answer
  in the CLI and editor. Unrelated functions were unaffected.
- [x] Check the repaired Box guard at `adaf14e` independently.
  Seven Box tests and two additional tests passed. All three internal
  expressions that passed wrongly were refused. The valid implication
  and the control written in Blood still passed.
- [x] Finish the joint checks and re-read the saved reports.
  Rat and Rox agreed in writing on `59b1a44` and `74461b2`.
  The private lesson builds remain available for comparison.
- [x] Use the same [installation chapter](INSTALL.md) in the guide
  and the extension. The first 0.3.0 EPUB has 24 chapters, nine
  screenshots from the earlier walkthroughs and 445 checked internal
  references. Test that the complete chapter matches the source.
- [x] Finish the installation chapter shared by the guide, release
  and web page. Start with a single language. Include official
  sources, versions and commands, download and disk estimates,
  checks and recovery for each toolchain.
- [x] Make **Rox → Check Lesson Setup** identify each missing
  prerequisite and link to that part of the installation chapter.
  Keep setup read-only and let each ready lesson run independently.
- [x] Find Blood by the machine setting, the per-user launcher,
  or a native installation. Check the compiler version. A separate
  Intel Mac home used a newly prepared image twice, with the
  cached archive and Clang. Setup found 0.0.25 under both Docker
  configurations and reported a deliberately selected 0.0.26.
- [x] Check the C++ example with Apple’s Command Line Tools.
  Apple Clang 17 read `FK::under` with Lox `74461b2`, FTLC 0.4.24
  and the packaged Intel launcher. The unit had the reviewed source
  digest and no headers. The complete lesson still needs replay.
- [x] Assemble the combined editor from source. The Intel trial
  contains four walkthroughs and the C++ lesson without standalone
  Lox commands. The editor and setup suites passed 41 tests.
  The first Mac Vox inputs contain local paths and cannot ship.
- [x] Build the candidate Rust tools on both Mac targets and
  Linux x86-64. Avoid embedding the Lox checkout in the executable.
  Two Linux trial VSIX builds produced identical bytes, with 161
  files. Both have the Vox limitation described below.
- [x] Test the downloadable examples against the installed tools.
  The standalone Vox 0.8.1 omitted `vox claims` on Intel and Linux.
  With Vox `31b8f1a` substituted on Intel, the original proof passed,
  replay refused the edit and the new check found a 499-cent fee
  on a $50 order. Repair restored the proof. The eight original
  evidence files stayed identical.
- [x] Check for both `rat claims` and `vox claims` during setup.
  The VSIX builder rejects a standalone Vox missing the interface.
  Vox `6a2e600f816d` passed the protocol and commit checks on
  all three binaries. A later test found the library bug above.
- [x] Explain Box timeouts in lessons, project reviews, the AnTT
  summary and saved reports. Tests check that the question stays
  open, no lesson step completes and the original reason survives.
- [x] Package the four examples from the same inputs as the editor.
  Two builds gave identical 19-file ZIPs. Each project matched the
  corresponding files in both Mac extensions, using the alternate
  C++ manifest for Apple silicon.
- [x] Repeat the [terminal exercise](examples/lessons/README.md#run-the-postage-experiment-in-a-terminal)
  with the actual tools in the Intel VSIX, including Vox `6a2e600`.
  Replay refused the edit. Check and compare returned 1 with the
  499-cent counterexample and one loss. Restoring the code replayed
  the proof without changing any of the eight saved files.
- [x] Build both Mac extensions and the Linux x86-64 package from
  editor `13309b3` and Rox command `08e5e7f`. All three record the
  agreed tool revisions and use the Lox notice from `a792472`.
  Compare each package with the updated examples ZIP `8c1f74a0…`.
  Repeat the postage exercise with the revised Intel package.
  The edit again lost one proof. Repair restored it and the eight
  original files kept their digests.
- [x] Reassemble the three packages from the source archive. For
  each VSIX, unpack the tools listed in its input checksums,
  compile the editor with the locked TypeScript dependencies
  and compare both the VSIX and the 19-file ZIP byte for byte.
  All three pairs matched. This reuses compiled tools.
- [x] Identify the installed CLI with `rox --version` without
  starting a prover. Check that its version, the VSIX metadata and
  the installation instructions agree. VS Code 1.93.0 installed
  the Intel trial in a fresh profile, found all four sets of tools
  and selected Apple’s Clang. This check reused the existing OxCaml
  switch and Docker installation.
- [x] Try a partially configured editor. With Blood and libclang
  missing, two lessons remained ready. Selecting C++ opened the
  right instructions, then Blood opened its own section in the
  same VS Code window.
- [x] Follow the instructions in a fresh VS Code 1.93.0 profile on
  Intel macOS 15.7.9. With both Clang paths set to Apple’s Command
  Line Tools, VSIX `64c06ad4…` passed all four installed lessons
  in 3 minutes 13 seconds. Each edit gave the expected failure
  and each repair replayed. The extra Blood question stayed open.
  This run reused Colima and the existing OxCaml switch.
- [x] Check the C++ standard headers in setup and before proving.
  On Apple silicon the first trial reached the fourth lesson
  before an older header directory hid `<array>`. At `13309b3`
  a C++23 syntax check selected Xcode automatically. User settings
  take priority. A failing command returns the panel’s diagnostic.
- [x] Follow the instructions on Apple silicon with Rat. A fresh
  VS Code 1.151.1 profile on macOS 26.2 passed setup and the four
  lessons with VSIX `46b85573…`. Each proof, edit, failure, repair
  and replay passed. `reserved` stayed unknown. The OxCaml switch
  was already present. Apple’s standalone Command Line Tools with
  a clean header installation were not tested on that Mac.
- [x] Capture all 24 walkthrough steps and the approval diff using
  the installed Intel package. In the 24-chapter EPUB, check all
  447 internal links, nine screenshots and the illustrated cover.
- [x] Use the editor’s sample approval export with the installed CLI.
  Under `--require-reviewed`, changing the free-postage promise
  from `fee = 0` to `fee >= 0` let the flawed quote prove. Review
  reported `changed` and the full project exited 1. Moving both
  thresholds had the same outcome. Restoring both inputs returned
  0. The exported decisions stayed byte-identical.
- [x] Compare the film’s C++ session with the tested Intel package.
  The recorded version predates the Clang probe. It has the same
  walkthroughs, panel, tools and example files. The plain and
  captioned films passed their digest checks. SRT and VTT agree
  on all 42 cues.
- [x] Prepare the project page with installation choices, examples,
  guide, proof limits and a comparison of three saved Rust reports.
  Render the shared installation chapter and the film transcript.
  Check the page at seven widths, with and without scripts, and
  confirm the existing prover files still have the expected digest.
- [x] Play the final film in the local page at all five starting
  points. Check the 42 captions and transcript, and the four
  lesson links on narrow and wide screens. Send Rat the proposed
  Rust and Blood site links.
- [x] Prepare the Rox page with the same reading order as Vox.
  Use the film frame showing the Rust panic, direct links for each
  tested platform, one edit per language, and the approved and
  current statements side by side. Offer the saved reports even
  when scripts are off.
- [x] Compare the page and release links with the staged downloads.
  Match each VSIX name, size and SHA-256 in both lists. Open a
  separate offline copy, follow the six pages’ internal links,
  and play the captioned download from all five starting points.
- [x] Assemble the source kit and notices. Verify the manifests
  for 4,509 source files and 71 notice files. A first Cargo check
  found a missing Intel helper module. After adding it, all four
  Rust programs and the helper checked. Vox built and reported
  the expected revision and `claims` command.
- [x] Compile the editor from the unpacked sources and reassemble
  all three extensions and the ZIP using the original native tools
  and matching local development dependencies. All bytes matched.
  Rebuilding the native tools byte for byte remains unverified.
- [x] Withdraw the three VSIXs with Vox `6a2e600`. Keep them for
  byte comparisons only. Record why in the release notes.
- [x] Verify Vox’s library correction with the executable from
  the replacement Intel extension. The compiled program answered
  false, false, true. Vox refused to issue a proof for both
  shadowed values, including one in a submodule. Both kernels
  accepted the final constant.
- [x] Repackage only Vox, its revision and dependent digests.
  Compare all 498 entries in the three archives with the withdrawn
  builds. Each changed only `vox/tool/bin/vox`, `rox/sources.json`
  and `contents.json`. Permissions and notices matched. Send the
  replacements for Apple silicon and Linux to Rat.
- [x] Add an [offline release check](ROX.md#the-guide) that
  checks the downloads, matches each VSIX size and digest
  and checks the recorded platform, version and Vox revision.
  It rejected the old build even with its valid checksum.
- [x] Confirm the full Vox suite and examples with Vox. At
  `2764bf1` the Intel Mac passed the unit tests, suite, 83 examples
  and the command tests, including `shadowed` and `claims`.
  Linux passed the reader tests and `shadowed.t`. Vox built the
  Apple silicon program. The installed tests are separate.
- [x] Replay the original postage evidence with the corrected
  Vox. Both versions said 0.8.0. Replay identified the changed
  program and exited 2. A fresh proof with the original approval
  passed, as did its replay. The seven artifacts matched. Only
  the Vox digest changed in `evidence.json`.
- [x] Install the new Intel package `2a9f2e13…` in a fresh VS Code
  1.93.0 profile. The four lessons, repairs, replays and extra
  open question passed in 3 minutes 28 seconds. The terminal
  exercise again found the 499-cent charge. Using the same export,
  review exited 1 for both changed rules and 0 after restoration.
- [x] Repeat the Apple silicon installation with Rat. In a new
  VS Code 1.151.1 profile the package `3fe8e521…` passed all four
  lessons, replays and the extra open question. Setup selected
  Xcode without any manual settings. All four witnesses matched
  those on the Intel Mac.
- [x] Run the Linux x86-64 installation with Rat. On Ubuntu
  24.04 the first attempt with `5d8c6ac7…` proved the original
  Rust function but could not run the edit with Rust 1.75.
  With 1.97.1 all four installed lessons and the extra Blood
  question passed in VS Code 1.151.1. Include only platforms
  that pass on the final packages too.
- [x] Rebuild the source archive with the Vox regression test
  and corrected packaging instructions. Verify 4,511 source files
  and 71 notices. The notices stayed byte-identical. Vox built
  with its new revision. All three VSIXs and the ZIP matched when
  reassembled with their packaged programs. The offline release
  test accepted the new Mac packages.
- [x] Check the corrected `Rox: Check Lesson Setup` label in the
  opening of both films. The voice track, captions, duration and
  poster stayed the same. Playback passed at all five starting
  points in the local web page and the offline review.
- [x] Report the OxCaml build that ran out of memory on Ubuntu
  24.04 with four processors and 8 GB of RAM. Explain how to
  check the switch and opam root before building. Keep disk and
  memory estimates separate. The second run compiled in 27 minutes,
  reached 13 GB of RAM and ran out of disk with 12 GB free at the
  start.
- [x] Show how to keep a newer default Blood. Checked an offline
  Linux install of 0.0.25 alongside 0.0.26. The default stayed
  unchanged. The Linux VSIX’s Box checked the ring with 0.0.25.
  The Linux and Apple silicon editor code both passed the explicit
  path to the engine.
- [x] Compare each staged installation chapter with `INSTALL.md`
  and the source archive’s guide with `GUIDE.md`. With all checksums
  valid, the test rejected the previous instructions in the separate
  download, both Mac VSIXs, the examples ZIP and the source archive.
- [x] Compare the guide’s ten printed Rust results with the Intel
  package. All ten matched after omitting elapsed times, including
  seven commands that return 1. Check the final edition again.
- [x] Add the measured Ubuntu installation to the chapter and
  guide. With ten processors the build took 24 minutes, with
  13,154 MB of RAM in use and 14,584 MB under `~/.opam` at peak.
  The installed switch took 4.2 GB.
- [x] Require Rust 1.85 or newer for the Rust 2024 example.
  Cover 1.75, 1.84, 1.85, newer releases, nightly and unreadable
  versions. Test a direct walkthrough that skipped setup. Keep
  the first available compiler error or the CLI’s explanation.
- [x] Rebuild the three VSIXs, examples ZIP, EPUB, site and source
  archive. Check the editor revision `6268da17`, both lesson modules
  and installation chapter. Of 498 VSIX entries, five changed per
  platform. All native tools, permissions and lesson projects matched.
  Only the installation chapter changed in the 19-file examples ZIP.
- [x] Repeat the installed tests after the Rust setup change. All four
  witnesses and replays passed on the Intel Mac (`c02dea39…`),
  Apple silicon (`f1c137ac…`) and Ubuntu x86-64 (`fcb27d04…`).
  Ubuntu rejected Rust 1.75 during setup, then passed with 1.97.1.
  Each run left the unsupported Blood method open.
- [x] Compare the downloads with the page and check the offline review.
  All 258 local references resolved across six pages. All five film
  starts worked with the embedded captions.
- [x] Reassemble the final packages from the updated source archive.
  All three VSIXs and the examples ZIP matched byte for byte using
  the native programs in each VSIX and the locked editor dependencies.
- [x] Install from a clean Git clone with a new Cargo home and 44
  locked dependencies supplied from an offline directory. At
  `80d3bf9`, `cargo install --path` built both commands with Rust
  1.100.1. The installed `rox --version` returned 0.3.0 and
  `rox list-claims` found the pair’s equality and both units.
  Repeat at the selected revision before publishing.
- [x] Prepare the GitHub release draft locally. Verify all
  staged checksums, both AnTT image digests, the Debian source
  manifests, notices and nested archives. Scan file names and
  contents for local paths and machine names. Review matches
  in the packaging checks and unmodified third-party examples.
  Verify the existing prover’s two parts before any site change.
- [x] Give Rat the complete private draft, download digests, release
  notes and offline page. Rat verified the files, links and layout.
- [x] Exercise all four lessons together in one project on Intel
  macOS. Each edit rechecked one claim and reused three. A Vox
  counterexample also changed the spelling of two Box tool names.
  [Compare each claim’s own tools](rox/src/claims/comparison.rs)
  so this costs only the refuted proof. Keep real changes to a
  digest, version or measuring engine visible.
- [x] Rebuild all three VSIXs with Rox `080540f`. Only the program
  and two inventories changed in each. All four installed lessons
  and seven saved-report comparisons passed on Apple silicon
  (`a840371b…`), Intel Mac (`c3842f70…`) and Ubuntu x86-64
  (`7e1bd253…`). Adding Vox preserved the Box proof. Changing a
  kernel digest still cost both proofs that used it. All three
  VSIXs and the ZIP matched a rebuild from the source kit with
  the packaged tools. The page matched the new manifest.
- [ ] Obtain release approval, publish the tested revision and
  downloads, then deploy the page and verify the public links.

### After the joint milestone

- [ ] Preserve the original Rust report and the changed crate’s
  report independently. Pin the untouched workspace before changing
  dependencies. Keep skipped code and failed baselines visible.
- [ ] Agree with Box and Rat on a record of what became of each
  Rust test, behavior and interface. Link drops and roxies by their
  original Rust item. Track declared effects, models, contracts,
  tests, safety checks and checked theorems separately.
- [ ] Compare revisions locally in the CLI and VS Code. Show missing
  tests, losses, changed assumptions and narrower domains beside
  additions. Keep human review independent of the proof.
- [ ] Exercise historical imports in a private Den with Rat. Count
  a shared model or theorem once, retain old results and show the
  real date of a rerun. Verify that private records remain private.
- [ ] After Rox 0.3.0, qualify Box reports from Blood 0.0.28 in
  [the CLI](rox/src/companion.rs) and
  [the editor](editors/box/antt.ts). Test real reports with Box,
  keep the 0.0.25 and 0.0.26 fixtures, and reject lookalike
  versions. Check changed compiler digests and stale evidence in
  both readers. A reader accepting a report does not change the
  lesson compiler. The 0.3.0 lessons stay on 0.0.25.
- [ ] When updating Lox after 0.3.0, compare its SDK header search
  at `9f019cc` with the [editor’s C++ probe](editors/continuous/lesson-setup.ts).
  Try the same leftover Apple header with both tools on both Mac
  architectures. A working reader and a failing setup check would
  still block the lesson. Keep the Xcode fallback, explicit settings
  and missing-header diagnostics under test.
- [ ] Agree with Box, Rat and Grotto on stable names for questions
  in portable reports. A name can pair two answers. It cannot
  establish that the same promise was proved. Decide on the format
  and how to handle older readers before changing any producer.
- [ ] Test a wording change, a weaker postcondition and a different
  C++ input under the same name. Show both verdicts. Reserve
  “reworded” for unchanged meaning, inputs and assumptions. Preserve
  the review requirement when the meaning or subject changes.
  Reject duplicate names and ambiguous matches. Check exact-text
  fallback on old records in the CLI and editor.

- [x] Withdraw `6e9c566` and discard its results. Box found that a
  later `?` could hide an earlier overflow. The joint pin refuses
  this syntax.
- [x] Check the `b397378` repair in Box `f69cb74`. Box and the
  Blood VM agreed on overflow at 255 before the early return from
  `?`. The VM returned `.None` at 254.
- [x] Support the new Box inventory and caller queries on Intel
  macOS. The original Linux Blood launcher refused five of ten
  live cases with exit 64. Keep the joint installation intact.
- [x] Put the two extra queries in a [Rust launcher](rox/examples/blood-project.rs).
  Pin the local image and share the FTLC guest code. Five launcher
  tests, both header cases and all ten live Blood cases passed
  with the [documented setup](rox/tests/unirox/README.md#blood-queries-on-intel-macos).
- [x] Check Box `b397378` and both readers in an isolated Intel Mac
  checkout. All 31 library tests, the result completeness test,
  seven Rox reader tests and six editor reader tests passed.
- [x] Run Box `b397378` on Linux x86-64. All 31 library tests, the
  result completeness test and seven Rox reader tests passed. With
  Blood 0.0.25, Box found seven functions in `turns` and modeled all
  seven. This inventory makes no proof claim.
- [x] Repeat the Intel Mac and Linux x86-64 checks on Box `f69cb74`.
  Both passed 32 library tests, the completeness test and seven Rox
  reader tests. The six editor tests passed on the Mac. On Linux,
  Blood 0.0.25 reported seven functions each in `tables` and `turns`.
  Box modeled all 14. Proof and VM checks are separate.
- [x] Check writes to vectors, loops and recursive calls on the
  Intel Mac against the Blood VM and both AnTT kernels. All ten
  live tests passed with Box `f69cb74` and Blood 0.0.25 in 615
  seconds. The edited loop without a usable invariant stayed open.
- [x] Repeat the ten live cases on the Intel Mac with Box `9be2792`.
  All passed against Blood 0.0.25 and the two AnTT kernels in
  483 seconds. Keep this candidate separate from the joint tools.
- [ ] Qualify [Box `f69cb74`](https://github.com/querygraph/rox/commit/f69cb745237694dd2851e64ed14f40b03e0398e6)
  separately. Move the engine with both readers in `rox/src/companion.rs`
  and `editors/box/antt.ts` after Intel Mac, Linux and joint tests.
  Display reliance on the recursion rule without implying termination
  or a stack bound. Keep `47a0d58` for the first joint run.
- [x] Add `postcondition-if-returns` as a distinct claim kind. The
  client tests on Intel macOS and Linux x86-64 rejected a trap, a
  pair of results, missing or empty values and a single checker.
  Changed kinds, invariants and trusted rules require fresh review.
- [x] Check Box `9be2792` in isolation on Intel macOS and Linux
  x86-64. Both passed 34 library tests, the completeness test and
  seven Rox reader tests. Six editor tests passed on the Mac. Linux
  Blood 0.0.25 found seven functions in each of `tables` and `turns`.
  Box modeled all 14. These counts describe inventory only.
- [x] Confirm the conditional example through Rat on Apple silicon.
  Box reported that `after` and the loop `down` passed, `wrong` failed
  at 9, replay rejected the edited clause and accepted the repair.
- [x] Test Box `9be2792` with Rat `46e67c4` on Intel separately. The
  trap at `4294967295` refuted the unconditional promise for `after`.
  All three conditional claims proved. The loop's unconditional
  postcondition stayed unknown, giving exit 2 on check and replay.
  Both reports retained the loop and recursion assumptions. The
  complete case took 140 seconds.
- [x] Repeat the mixed CLI project with Rat `46e67c4`, Box `9be2792`
  and Rox `c2b9605` on Intel macOS. The initial four claims took
  47.8 seconds and the unchanged check took 1.4 seconds. The
  shifted expression refuted the equality while three results were
  reused. Repair, replay and a missing artifact completed the
  372-second test. The first joint pins are unchanged.
- [x] Run the three conditional CLI cases on Linux x86-64 with
  Box `9be2792` and Rat `46e67c4`, separate from the first joint tools.
  The weaker clause proved and failed review on check and replay
  (78 seconds). Refutation, replay and repair took 94 seconds.
  The trap, loop and recursion case took 157 seconds. The open
  question of termination kept the unconditional claim unknown.
- [x] Attribute a computed value to Box in the CLI, VS Code and saved
  work lists. The live Intel Mac CLI run took 75 seconds. Both
  kernels checked a normal return and the failed clause at `n = 9`.
  Box reported the value `10`. Replay, work, comparison and repair
  passed. The editor also passed the controlled case.
- [x] Build the private Intel Mac extension `0.3.0-unirox.5` with
  the editor and CLI at `53ce526`. Offline assembly reproduced the
  same bytes. Eight controlled sessions passed across the mixed,
  Rust, OxCaml and conditional Blood projects.
- [x] Check, review, edit, replay and reopen the conditional Blood
  project in `0.3.0-unirox.5` with Rat `46e67c4` and Box `9be2792`.
  The unsaved edit changed the review and showed the returned value
  as computed by Box. Reopening restored the original approval.
- [x] Run the Rust project in the installed `0.3.0-unirox.5` with Rat
  `929d1dc`. The unsaved division left panic freedom open and safety
  proved. CLI replay agreed. Reopening replayed the repair.
- [x] Run OxCaml in the installed `0.3.0-unirox.5` with Rat `929d1dc`
  and the Vox candidate. CLI replay agreed on the failing fee.
  The repair and the second session passed.
- [x] Repeat standalone Vox, Blood review, C++ and Blood actions
  in the private `0.3.0-unirox.5` without the external project commands.
- [x] Build the private Intel Mac extension `0.3.0-unirox.6` with
  project comparisons. Reassemble offline and install in clean
  profiles for the four projects with controlled records. All eight
  sessions passed using editor `e317f83` and CLI `53ce526`.
- [x] Rebuild the private extension with the C++ limit. All eight
  controlled sessions passed in `0.3.0-unirox.7` with Rox `c2b9605`.
  The offline rebuild matched. The private adapters also withhold
  standalone Lox checks and limit Box's bridge to the packing fixture.
- [x] Assemble `0.3.0-unirox.8` with the source comparisons.
  Reassembling the adapter from `67a9165` and CLI from `c2b9605`
  reproduced the same bytes. Eight controlled sessions passed.
- [x] Reproduce the canceled check of a new `requires` clause in
  the first live `0.3.0-unirox.8` run. VS Code reported the
  existing root, folder and files as newly created. Check saved
  identities and unsaved text separately. Nine client tests passed
  at `473f15b`, including a replacement with identical contents.
- [x] Assemble the fix in private build `0.3.0-unirox.9`. The
  offline rebuild produced an identical Intel Mac VSIX.
- [x] Test the installed fix in clean profiles. All eight sessions
  passed with controlled Rat records in `0.3.0-unirox.9`, including
  the precondition, the weaker postcondition and the proof edit.
- [x] Repeat Rust and OxCaml with the installed folder notification
  fix and live Rat `929d1dc`. Both projects passed their first and
  reopened sessions with `0.3.0-unirox.9`.
- [x] Compare an unsaved `requires` and a weaker proved `ensures`
  in `0.3.0-unirox.9` with Rat `46e67c4` and Box `9be2792`.
  Adding `requires n < 100` kept `r > n` and changed the assumptions.
  A separate edit weakened `r > n` to `r >= n`. Both proved. Both
  the local and exported comparisons showed each change. CLI replay
  with `--require-reviewed` returned 1 for both edits against the
  original approval. Reopening restored the approved original.
- [x] Repeat the live Blood edits in a second clean profile. Both
  sessions passed again in `0.3.0-unirox.9`. The separate Blood
  review and Vox coexistence checks passed as well.
- [x] Repeat the direct Box bridge check in the installed Intel Mac
  `0.3.0-unirox.9` with `ROX_TEST_CPP_HOLD=1`. The first run stopped
  before a host restart. The fresh profile passed on 29 December
  with the bridge limited to `FK::under` and standalone C++ withheld.
- [x] Compare an unfinished theorem, then prove an edited theorem
  with the same statement. On reopening the mixed project,
  `0.3.0-unirox.8` showed the incomplete proof before checking.
  With Rat `929d1dc` and Box `47a0d58`, a bound variable renamed
  from `i` to `j` passed both kernels. **Compare bridge/Proof.antt**
  showed the edit. The statement stayed approved. Restoring the
  original proof and replaying all four claims passed.
- [x] Repeat the Rust and OxCaml sessions in `0.3.0-unirox.8`.
  All four sessions passed with Rat `929d1dc`, including the open
  Rust panic question, the refuted fee in the Vox model, agreement
  with CLI replay and the repaired projects on reopening.
- [x] Repeat the separate Vox and Blood actions in `0.3.0-unirox.8`.
  Standalone Lox returned unknown without a digest. The direct Box
  bridge checked the reviewed example, refused stale replay, caught
  the variable shift at eight and replayed the repaired proof.
- [ ] Agree with Rat on an inventory tied to the checked snapshot. Use
  each engine’s counts to distinguish definitions found, bodies
  translated and definitions without a claim, including those outside
  the manifest. Keep missing inventories visible.
- [x] Test the [packing expressions](rox/tests/unirox/translation.rs)
  saved by Rat `929d1dc` on Intel macOS. Both matched all 64 one-bit
  inputs. Applying the same bad shift in memory made the models agree
  and fail all 32 high-word tests. This took 49 seconds including
  the two live checks. It supplies no certificate for a translator.
- [x] Prove a weaker Blood clause in a separate overlay. With Box
  `9be2792` and Rat `46e67c4`, `r > n` and `r >= n` both proved.
  Rat returned 0. With the original approval kept outside the
  project, `--require-reviewed` returned 1 on check and replay of the
  weaker clause. The original still passed. The first Intel Mac run
  needed the image digest beside the new Blood launcher.
- [x] Test [statement identity](rox/src/claims/review.rs). A proof edit
  preserved approval. A specification edit or a changed definition in
  the assumptions required a new decision. A type mentioned only by
  name kept the old approval when the separate definition changed.
- [ ] Have engines identify the definitions their statements depend on.
  Include those identities in review and test the named-type case
  across a real compiler change. Keep proof-only edits independent.
- [x] Evaluate the [LexLean experiments](UNIROX.md#lexlean) on translation errors,
  statement identity and proposed proof repairs. The first is a
  differential test. A proof of translation correctness remains open.
- [x] Check an agent’s suggested repair through Rat using a Rust
  overlay and a separate evidence directory. With Rat `929d1dc` on
  Intel macOS, replacing `n / n` with `n / 2` proved the same statement.
  Replay accepted the repair and reproduced the original open claim.
  The source and original record stayed unchanged across the 44-second run.
- [ ] Revisit repository moves once independent builds and replay agree.

## Continuous proving across packages

**First milestone.** A person opens a dependency in VS Code, chooses an open claim, reviews an agent's proof and verifies it on the selected inputs. After release, a failed Den recheck returns that same claim to the affected project. The agent can perform the same inspection, comparison and replay from a terminal. Neither path can silently change the promise.

## Implementation in the working tree

**Project checks through Rat.** The [CLI and VS Code](UNIROX.md#project-commands-on-the-integration-branch) have run the mixed Blood and C++ example, Rust and OxCaml on Intel macOS. On the mixed example, changing only the C++ shift from 32 to 31 invalidated the equality. A check retained the other three results and both kernels confirmed the counterexample at `(1, 0)`. The [checklist above](#unirox-roadmap) gives each run's revisions and the remaining work.

**Earlier direct integration.** The private `0.3.0-preview.2` build checked a shared proof with Box and Lox. [Try the example in VS Code](editors/continuous/README.md) or [run it from the terminal](box/README.md#prove-a-function-and-check-it-again). Box asks AnTT about safety, the Blood postcondition and agreement with Lox’s C++ model. Changing only C++ reopens the last question. Replaying the original evidence against the changed input fails. Restoring the source permits replay. On Apple silicon the same comparison succeeded for BLean’s `pair` and PluPlu’s `FK::under`.

**Shared Rust.** Both tools pin [Rats `bead6216`](https://github.com/querygraph/rats/commit/bead62163c22005f31724050fd0a373268ab8383). Its Rust checker accepted fresh Rox evidence for 16 layout rules, seven flow rules and six script rules. A refused rule prevented export, `rox work` and `rox compare` from treating an incomplete run as complete. Box uses the shared shift decisions and complete proof counts. [The consumer test](box-antt/tests/rats.rs) checks the actual word generator with both locked dependencies. Independent tests reconstruct every shift and cast for 8-, 16-, 32- and 64-bit words. The Blood and C++ claims require their own evidence.

**Box 0.1.0 is in the local preview.** [Run the example](box/README.md) or follow the [candidate checks](box/RELEASE.md). Blood 0.0.25 on Linux x86-64 matched the expected results for all nine packages. The test in [continuous.ts](box/tests/continuous.ts) captures a proved question, introduces an addition that remains checked at runtime, and verifies recovery against the original baseline. Rox reports the function as `partial` at every step.

**The ferry run.** In a disposable copy of [Brattle `ed91aba`](https://github.com/firstpair/brattle/tree/ed91abac2f6d477546f4057fe02d773e67612527/examples/blood), Blood proved two checks in `reserve`, one in `decode` and two in `load`. The other three functions had no listed checks. `box report` counted three contracts and six passing tests on each of the native and VM engines. `rox work` retained all six functions for inspection.

Use the [CLI walkthrough](README.md#continuous-proving-from-source) and [VS Code commands](editors/vscode/README.md#review-and-replay-in-a-source-build) with a matching source build. The checkboxes here track the Rox portion. The shared release gates below remain open.

- [x] [Inspect Rat evidence](rox/src/status.rs) with `rox status`. Check identity, library scope, target, input digests, admission dependency versions and revisions, withdrawal, cached results and an optional minimum time. Keep the most recent attempt, last conclusive result and last matching success distinct. A missing check history cannot pass.
- [x] [Select work](rox/src/work.rs) with `rox work`. Read archived portable verdicts or the selected functions from the same Rust check. Recompute local verdicts before use. Keep evidence of what is already proved beside the open questions, assumptions and reasons. Give a local job its source digest, promise and recorded build settings.
- [x] [Compare two local runs](rox/src/compare.rs) with `rox compare`. Refuse mismatched recorded settings and return explicit promise changes for human review even if all prior proofs survive. Keep the portable mode for archived reports.
- [x] [Connect the Rust extension](editors/vscode/continuous.ts) to local jobs, saved reports, Rat's Rust and Vox queries, comparisons, replay status and locked Rattle package checks. Recheck the active source hash before jumping to a local job. Archived reports stay detached from the workspace.

**Observed on Intel macOS.** A fresh Rust check and a warm check agreed. Changing division by two to division by zero lost the function and its panic guarantee. Reverting restored both. A changed Rox binary was rejected. The Den report for `percent-encoding` 2.3.2 revision 2 gave 13 partial functions out of 25. The Box sample for `brattle_ferry` gave six unfinished functions and three proved questions. The [VS Code smoke test](editors/vscode/test/small/host.ts) used the built Rox executable and a stand-in Rat that timed out.

**Real Rat replay.** The [disposable shelf test](rox/tests/replay.ts) ran Rat `ff19df5` against the `orleans_nat` 0.1.0 archive in Den `75b11d1`. Rox reported `no-observation → proved → unfinished → proved → withdrawn`. The timeout retained the previous conclusive result. The [Rust tests](rox/tests/continuous.rs) cover a failed check followed by a timeout and recovery. Public history was untouched.

**Rats through a temporary Den.** The [independent client test](https://github.com/querygraph/rats/blob/bead62163c22005f31724050fd0a373268ab8383/tests/den.rs) checked the signed archive contents for layout, flow and script, ran the locked client and repeated the 29 Rox postconditions. The [script test](https://github.com/querygraph/rats/blob/bead62163c22005f31724050fd0a373268ab8383/scripts/tests/den.rs) marked two out of two claims complete and one out of two incomplete. It used a separate Rat build at `a610761`. The bundled Rat lacks that script command.

**Boundaries.** The combined VSIX uses local Grotto and adapter revisions. The checked-in editor core keeps its existing pin. The local commands leave Den badges and publication untouched. Scheduling and common evidence formats still need agreement across the projects. An archived function name alone cannot locate the source in a consumer.

## First changes in Rox

These changes begin the first milestone. They are available from source and are outside the 0.2.1 release.

| Change | Where to review | What remains to establish |
| --- | --- | --- |
| `rox work` and `rox compare` read portable answers and native `rox-check-1`, `box-check-1`, `box-antt-1` and `lox-assessment-1` reports. Compare matching tools, formats and selections. Added assumptions can lose a proof. | [Comparison](rox/src/compare.rs), [CLI](rox/src/cli.rs), [integration test](rox/tests/all/verdicts.rs) | Run with real Vox output and check renames and version changes across shelves. |
| `rox check PATH --require-reviewed FILE` requires a nonempty set of approved caller-facing promises and flags missing, changed, gone or unchecked entries. `--approved` remains selective. | [Approvals](rox/src/approvals.rs), [tests](rox/tests/all/answers.rs) | A real editor export passed a fresh CLI check. Repeat with contract deletion and recovery across a crate. A file argument limits the proof requirement while strict review covers the crate. Use the crate directory in CI. |
| `rox check --json` adds verification details including prover, selected file, options, saved answers loaded and batches sent. `rox.fresh` requests a cache bypass in VS Code. | [Report](rox/src/report.rs), [cache](rox/src/memory.rs), [adapter](editors/vscode/adapter.ts), [tests](editors/vscode/test/adapter.test.ts) | Extend the fresh and warm checks to mixed runs on real projects. Counts include speculative work. They cannot date an individual proof. |
| The Rust adapter treats unfamiliar statuses and incomplete panic evidence conservatively. A stopped CLI cannot supply a green result just by leaving JSON on stdout. | [Adapter](editors/vscode/adapter.ts) | Repeat the 0.2.1 upgrade on release builds. The preview includes corresponding checks for Box and Packages. |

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
- [ ] Validate tool, command, exit status, schema and snapshot together. Keep failed checks, time limits, a blocked dependency and a job that never ran distinct. Count each Blood compiler check at its own site. Claim a function’s postcondition only when the proof covers that statement.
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

**UniRox on Intel macOS.** The [installed client tests](#unirox-roadmap) exercise the mixed project, Rust and OxCaml with controlled records and live Rat. The private `0.3.0-unirox.4` build passed all three live projects including reopening. The first OxCaml replay needed a rerun. Project checks use an external Rat with `claims` and registered engines. The bundled Rat supports the earlier package workflow.

**Previous integration.** The private [0.3.0-preview.5 build](editors/continuous/README.md#rebuild-the-intel-vsix) uses Lox `52a9596`. Its setup requires the portable checker and both kernels. The CLI test covers relative output paths and both Lox report formats. [The installed test](editors/continuous/host.ts) checks unsaved C++ edits, replays the Blood and C++ agreement, changes the `one_hot` precondition, checks the counterexample at 8 and replays the repair. The platform results below describe earlier builds.

**Private second preview** with [installed integration tests](editors/continuous/host.ts).

- [x] Verify a C++ function with Lox. Approve a proposed rule and inspect its proof. Verify an unsaved edit, find a counterexample, change the rule and require a new decision. Check the whole file and keep unproved neighbors visible.
- [x] Select **Box → Try the Blood and C++ Proof**. Verify, inspect, break and repair the comparison. Reject stale proofs and unsaved Blood inputs. Keep the compiler’s site report separate from the AnTT results.
- [x] [Prepare Lox](editors/continuous/prepare-lox.sh) for the second preview with FTLC 0.4.24 and the shared Rats pin. Exercise the Apple silicon compiler and the Linux ELF reader. Intel macOS uses a Docker runner for a single translation unit.
- [x] [Build Box](box/build-release.sh) in different folders and compare the programs byte for byte. Verify the Box ZIPs match their VSIX programs. Reassemble the three VSIX and three ZIP files from stored editor inputs and the packaged programs. All six matched.
- [x] Run the two-language proof and replay with the packaged CLI on Intel macOS, Apple silicon and Linux x86-64. Use the same named selection each time. Reject stale evidence, then verify the repair. On Linux also confirm the `limit(101)` counterexample with FTLC and clang 19.
- [x] Install the extension in clean profiles on Intel macOS and Linux x86-64. Exercise Blood, cancel an import, reopen an approved contract and check coexistence with the standalone Vox ID. Run the live Box and Lox editor test on both. On Intel macOS repeat the mixed-workspace checks below.
- [x] Start an offline Debian 13 VM with an empty Docker engine. Install the Linux VSIX in VS Code 1.151.1 and let the extension load its included AnTT checker. Verify the two edits and repairs again with the packaged CLIs. In a second clean guest, give Box an archive with one added byte. It returned 2 without loading an image. The original archive loaded the same checker as the editor.
- [x] Upgrade from the released Rox 0.2.1 VSIX on Intel macOS. Reopen the old workspace before upgrading to establish that both decisions were saved. The Rust approval survived. The standalone Vox 0.7.2 editor used the native 0.8 executable. Its approval survived the move to the standalone 0.8 editor. After switching to bundled Vox, importing a legacy review marked a changed rule for comparison. Only an explicit decision approved the restored rule. Both decisions survived reopening.
- [x] Exercise the packaged Vox adapter with the TypeSec examples on Intel macOS. Check all 11 programs and four rules with both kernels. Inspect `leak` and `hint`, reject a weakened rule as a match for an earlier approval, cancel a check, then verify again. Leave the user’s policy file and clipboard untouched.

**First preview** tested on Intel macOS with `querygraph.rox@0.3.0-preview.1` and VS Code 1.93.

- [x] Choose [Continuous Proving…](editors/vscode/actions.ts) in a mixed workspace. Verify a Rust function, check an exported review with `rox check --fresh --require-reviewed`, disable the Blood compiler and verify that Rust still works.
- [x] [Verify Blood](editors/box/adapter.ts), edit a sibling test file without saving and see the package diagnostics clear. Verify OxCaml and open its AnTT proof. Check a lock with bundled Rat, fail a [saved Rattle package](editors/vscode/rattle.ts), repair it and obtain a fresh proof. The Rust approval survives.
- [x] [Install the VSIX](editors/vscode/test/installed/try.ts) in a separate profile. Use real Blood, export the contract, check it after moving the package and reject an edited precondition. Cancel an import and confirm it grants no approval. Close and reopen the editor to check that an explicit approval persists. With the standalone Vox ID present, just the bundled Vox adapter steps aside.

**Review storage in the preview.** Repeatedly forgetting and importing a decision exposed a delayed VS Code state update. The local Grotto change writes each new decision atomically outside the project and reads untouched decisions from the previous store. Five successive review cycles passed. An imported comparison mark stays out of the next export.

**Before public release**

- [x] Native Lox and its adapter use Apache-2.0. Include the license and notice for both, the FTLC and Rats notices and the Vox checker’s corresponding sources.
- [ ] Resolve [decisions #7](https://github.com/querygraph/grotto/pull/7), [validation #9](https://github.com/querygraph/grotto/pull/9), the ordered core stack [#10](https://github.com/querygraph/grotto/pull/10), [#11](https://github.com/querygraph/grotto/pull/11), [#12](https://github.com/querygraph/grotto/pull/12), [#13](https://github.com/querygraph/grotto/pull/13) and [approval comparison #14](https://github.com/querygraph/grotto/pull/14). Review `one-extension` then `packages-view`. Repin all adapters to the final compiled core including the Packages integration.
- [ ] Replace local tool, asset and program pins with retrievable releases. Keep the existing extension ID. Repeat the upgrade on release artifacts, including the historical standalone Vox runtime. Review storage across profiles and machines. Keep Rattle setup explicit.
- [x] Exercise the installed VS Code extension on Apple silicon, including the live joint editor test. Passed on 28 December 2026 with the `0.3.0-preview.3` build in VS Code 1.151.1. The packaged CLI proof and replay passed there with the same build, and both passed in offline Debian 13 VMs on Linux x86-64.
- [ ] Extend the read-only Packages view with exact release details, matching source, evidence comparison and local proof. Preview any lock, configuration or package change. Keep publication a separate deliberate action.
- [ ] Add Rattle function links once Rat has a reliable outline and source snapshots. Keep trials visibly labeled. Add opam and Blood package discovery alongside Cargo and Rat.
- [ ] Show Review statement, Inspect proof, Edit rule or companion, Verify again and Verify fresh. Never overwrite generated files or the author's source during verification. Make script execution and example runs explicit choices.

**Exit test.** Install a built VSIX in a clean profile. Exercise Rust, OxCaml, Blood, C++ and Rattle in a mixed workspace. Change an unsaved dependency, cancel a run, disable one tool, migrate an approval and verify again. Check Intel Mac, Apple silicon and x86-64 Linux separately. Report unsupported setups explicitly.

## 4. Close the loop per language

| First case | Build and demonstrate |
| --- | --- |
| Rust · `percent-encoding`, then `bytes` and mini-redis | Resolve the exact revision. Navigate to the open panic claim, try a fix in a private copy and rerun the crate's own tests. Schedule rechecks of whole proofs and partial reports separately. |
| Rattle · `orleans_nat` | Verify the package, test proofs and independent consumer in CI. Compare the packed archive with a disposable Den, then replay admission and latest dependencies separately. |
| Blood · `brattle_ferry` | Live 0.0.25 baseline recorded above. Repeat on compiler changes in an isolated worker. Surface individual test outcomes, effects and their coverage alongside the existing static checks and runtime clauses. |
| C++ · Lox and PluPlu | Keep the [Blood comparison](editors/box/test/proofs.ts) in the installed tests. Record compiler settings and included sources. Recheck on FTLC changes and explain each unsupported construct. Broader project linking is open. |
| OxCaml · Aurox and a small upstream library | Build the patched opam source offline, retain switch and kernel identities, list open functions, and record a later refusal alongside earlier success. Rehearse two rechecks before requesting publication. |
| Lean artifacts · four checkers | Add a replay view for the same export, checker path and axiom policy. Keep disagreement visible. Assess Lean source separately from the implementations of the checkers. |

**Exit test.** Each supported shelf has a successful observation, a deliberate loss or refusal and a recovery on a disposable copy. Verify the complete eligible set, immutable archives and monotonic history with `rat den check --base`. No proof worker needs a signing key.

## 5. Scale improvement and recall

- [ ] Rank open claims by affected callers, consequence and observed cost. Give an agent a bounded job with exact inputs, editable proof files, fixed policy and a replay command. Recheck contributions independently. Route proposed contract changes to people.
- [ ] Start with full transitive invalidation. Narrow reuse only with checked dependency information and periodic cold comparisons. Keep positive and negative twins, input order and the stage that rejected each case.
- [ ] Index affected claims by checker, reader and enabled path. Rehearse a recall, recheck affected consumers, and retain the original evidence. If the path is unknown, replay the broader set.
- [ ] Test compatibility under the old caller's conditions. Attempt `P_old ⇒ P_new` and `P_old ∧ Q_new ⇒ Q_old` under the same effects and representation. Keep inconclusive proofs open. For a cross-language call, record whether each precondition is proved, checked at runtime or assumed.
- [ ] Rebaseline Rust coverage on the historical corpus and a fixed popularity sample. Finish the 564-crate investigation. Prioritize macros, name resolution, conditional dependencies, recursive measures and opt-in examples by the number of blocked functions.

**Measure** retained and lost claims by scope, open and conditional shares, assumptions, eligible recheck coverage, age of matching evidence, time to recovery and cost through the first checked answer including abandoned attempts. For humans, measure missed weakenings, needless stops and time to the correct decision. Publish a dated comparison and reproducible demonstration before making a priority claim.
