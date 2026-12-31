# UniRox

**One verification platform, four language engines.** A developer should be able
to open a mixed project in Rox, state a property in the language of the code,
see what was checked and replay the proof after an edit.

**Rox leads integration.** Keep changes to each language engine separate
from the joint test. Use the revisions in the
[UniRox roadmap](#unirox-roadmap) while the shared workflow takes shape.
The combined editor preview and the Blood–C++ bridge already work.

**Joint pin, 30 December.** Use Box `59b1a44`, Lox `74461b2`, Rat
`2d72a09`, FTLC 0.4.24 and Blood 0.0.25 for the
[joint tests](rox/tests/unirox/README.md#the-four-claims-with-box-59b1a44-and-lox-74461b2).
Rat and Rox agreed on these revisions after all four cases passed
on Intel macOS and Linux x86-64. The installed lessons have a
separate test on each platform.

**C++ scope.** Use the reviewed
[`FK::under` example](box-antt/examples/bridge/under.cpp) only.
The kernels compare the translated values. The return theorem belongs
to the Blood function. Earlier preview builds do not enforce this limit.
The previous Lox `9555ea1` can overlook thread-local state, pragmas
and function attributes, including attributes on callees. System
headers can supply different values on the host and the target.

Earlier Lox `17b8c8d` illustrates why the target matters. For example,
`uint64_t` names `unsigned long long` in the Intel Mac SDK and
`unsigned long` in FTLC for Linux x86-64. Both use 64 bits, but
`choose(uint64_t{})` can select different overloads. The same
difference affects `int64_t` and both 64-bit maximum constants.
The packing example uses built-in types and calls no other function.
Lox `0a48482` corrects the four overload choices on the Intel Mac.
It still needs a separate check of each use. A const reference to a
record with an unread volatile member can still receive a model that
assumes stable contents. In a source contract, a parameter name in
`ensures` denotes its value on entry.

**Earlier Blood proofs.** With Box `47a0d58`, set aside selections with a
shorthand pattern such as `{ CONST }` where a field and constant
share a name. Also set aside a pattern binding inside a negated
`&&` that shadows an outer name used after `||`. Box can refer to
the wrong value in either case. The packing example uses neither
form. The [joint tests](rox/tests/unirox/README.md) cover the
replacement Box `a822677` separately.

**Later Box reports.** Repeat any proof with a condition on every
element from `d22f34a`, `48e33f2`, `71d2274` or `3d1f7df`. For
example, if `none(v)` requires every element to be zero, no vector
can satisfy `none(v) && v.len() == 2 && v[0] != v[1]`. A proof
under those assumptions says nothing about a call that can occur.
Box `1dc8d9e` fixes that case. With the new joint pin, Box also
checks for unprocessed conditions and can leave a question open
when it cannot establish that an input exists. A check that hits
its time limit on a busy computer can return `unknown` too.

Standalone Box 0.1.0 reports and their portable exports do not
identify the build that used this rule. In the source reader,
`rox work` marks these positive answers **to be repeated**, and
`rox compare` withholds them on either side. A counterexample
remains visible. The Blood compiler version cannot date Box.

Build 10 takes only the Blood grammar, language configuration and
ring example from `48e33f2` in that interval. Its Box executable
is the same one as in build 9.

## Today

**Try the four lessons.** The local 0.3.0 candidate has one
[VS Code walkthrough per language](GUIDE.md#four-lessons-in-vs-code).
Use the builds with Vox `2764bf1184fe`. Both Mac installations
and Ubuntu 24.04 x86-64 passed all four lessons. The Rust panic
example needs Rust 1.85 or newer. A separate library test caught a wrong
proof in the earlier Vox `6a2e600`. See the
[replacement checks](#rox-030).
Follow [the installation chapter](INSTALL.md) for your language.
In an empty folder you trust, choose **Rox → Check Lesson Setup**.
Follow a proof through a counterexample and repair. The six steps
record your progress. [Approving a statement](GUIDE.md#who-approved-that-rule)
is a separate review decision. The [four projects](examples/lessons/)
also work from the command line with the matching tools.

| Engine | Program input | How a claim reaches the checker |
| --- | --- | --- |
| Rox for Rust | Rust crates, dependencies and contracts | Rox prepares the crate, tracks claims and asks Rattle to prove them using AnTT. |
| Vox for OxCaml | The OxCaml compiler’s typed tree, annotations and companion proofs | Vox selects definitions, models supported operations and generates AnTT obligations and proof terms. |
| Box for Blood | Blood compiler results and selected definitions | `box check` reports Blood’s own checks. `box antt` models supported definitions and checks separate safety, result and agreement claims. |
| Lox for C++ | FTLC units, libclang’s typed expressions and user specifications | Lox translates selected C++ definitions into a word model and checks equations in AnTT. It can also generate C++ from executable AnTT and check the result. |

Rattle already knows a great deal about Rust. Vox, Box and Lox each need a
translator that accounts for their own language. In the current preview
these three use the same portable AnTT checker image. Both kernels check
the generated proof terms. The translation from source to model remains a
trust assumption. A theorem about a selected function does not establish
the correctness of the compiler, the executable or the entire application.

## Where Rox ends and Rat begins

**Rat operates continuous proving. Rox owns the developer experience and
the shared meaning of proof results.** Each language engine defines how its
source becomes a mathematical statement. The designated checker determines
whether the evidence establishes that statement.

| Decision | Rox | Rat |
| --- | --- | --- |
| What should we check? | Select the project, definitions, claims and review policy. Capture unsaved editor changes. | Resolve the exact source snapshot, dependencies, targets and tool versions. |
| What must run? | Request a check, a fresh proof or a replay from the CLI or editor. | Build the graph, schedule workers, run engines and checkers, cancel superseded jobs and manage caches. |
| What did we learn? | Interpret the evidence per claim. Show scope, assumptions, counterexamples, coverage and changes since review. | Return the requested and completed work, native reports, diagnostics, proof artifacts and whether evidence was reused or freshly checked. |
| Is this still current? | Match the result to the current buffer and claim. Withdraw stale diagnostics and flag changed assumptions. | Recompute input identities, invalidate affected work and verify replay against the pinned inputs. |
| Who can accept it? | Record human approval separately and apply project review policy. | Manage build and proof provenance, signed packages, scripts and retrieval through the Den. |

### One request, one record of the run

Rox sends Rat a project, selected claims, source overrides and the requested
operation. Rat returns a versioned record that binds the inputs, engine and
checker identities to each native result. A headless run and an editor run
on the same snapshot must agree. Rat owns this execution interface. Rox
owns the rules for projecting results into `verdicts-1`, reviewing them with
`rox work` and comparing them with `rox compare`. Grotto supplies the shared
format and assembles the combined `querygraph.rox` extension.

The engine must state the exact proposition, assumptions and source mapping.
Rox can label a claim proved only with matching evidence for that claim.
It cannot infer a function contract from a count of safe operations, infer
equivalence from two independent proofs, or promote an approval to a proof.
Rat must distinguish a successful process exit, a cache hit and a fresh
checker verdict. A missing obligation or checker result stays visible.

### Conditional postconditions

Box can check a loop without proving that it terminates. Ask for
`postcondition-if-returns` explicitly in this case. The manifest,
request and answer must all name that kind. The statement says that if
the function returns normally, the result satisfies the stated property.
A proved conditional claim establishes neither termination nor freedom
from traps. It cannot supply the return theorem required for equality.
A refutation needs an admitted input and a normally returned result that
violates the property.

Keep a request for an unconditional postcondition visible when it cannot
be answered. Readers that lack the conditional kind must refuse it. Name
the invariants and any trusted loop rule in the assumptions of every
affected claim. A change in the kind or these assumptions requires review.

In the [Blood example](rox/tests/unirox/conditional/words/words.blood),
`after(n)` adds one to an unsigned 32-bit integer. At the largest input it
traps. The promise that a returned result exceeds `n` still holds. Edit the
clause to `r != 10` and the call at `n = 9` refutes it. Both kernels check
that this call returns normally and that the clause fails. Box evaluates
the model to produce the displayed value `10`. The theorem does not
certify that number. Rox keeps that attribution in the diagnostic,
statement review and saved work list.

Use the [separate conditional test](rox/tests/unirox/README.md#conditional-blood-claims)
for these revisions. The first joint tools do not accept this kind.

## Loxies in the Den

A **loxie** is a versioned C++ source package prepared for verification
with Lox and distribution through the Den. It can contain a header-only
library or a project built from several translation units. The proposed
name `lox:fmt` illustrates the Den namespace.

The package carries its build recipe, dependencies, contracts and available
proof evidence. Rat records the target, compiler and build inputs for each
run. Rox shows which claims were proved, which remain open and which code
was outside the check. Calling a package a loxie makes no claim about its
proof coverage.

## Prove agreement across languages

Blood’s own verifier gives Box a starting point. The additional question is
whether a Blood implementation preserves a property that another program
depends on. Give each result its own name, assumptions and evidence.

Blood’s [`words.pair`](box-antt/examples/words/words.blood) and the C++
helper [`FK::under`](box-antt/examples/bridge/under.cpp) pack two 32-bit
inputs into one 64-bit value. In the preview, Box asks Lox for the C++
model. A [companion](box-antt/examples/bridge/Spec.antt) maps the two word
representations. Both AnTT kernels check the
[proof of equality](box-antt/examples/bridge/Proof.antt) for every input pair.

Changing a shift from 32 to 31 can leave the operation in range while breaking
agreement. For inputs 1 and 0 the expected result is 4,294,967,296 and the
edited result is 2,147,483,648. The [engine test](box/tests/claims.rs)
keeps all three Blood claims proved and reports the equality as `refuted`
after both kernels check the counterexample. A rejected proof without a
checked witness leaves the equality `open`.

## Project commands on the integration branch

Use `rox list-claims` to inspect a manifest without a prover. The other
commands need a Rat build with `rat claims`, available on
[Rat main at `c800fa4`](https://github.com/querygraph/rat/commit/c800fa4485d97d84e82ac01a5b54cc9e26f4b1ab).
Both clients have passed tests with Rat’s sample records. The live
CLI has checked the mixed, Rust and OxCaml projects. On Intel macOS
the installed editor and CLI agreed on the mixed project before and
after an unsaved C++ edit. The review of the restored equality
survived reopening and replay. The
[roadmap](#unirox-roadmap) records the tested revisions for each run.

```sh
cd box-antt/examples
rox list-claims . --json
rox check . --claim pair_safe --claim pair_is_under
rox check . --file bridge/under.cpp
rox replay . --file bridge/Proof.antt
rox prove .
rox replay .
rox coverage .
```

Use the same selection for replay. By default Rox keeps the evidence for
each project and selection in its cache. Use `--out DIR` outside the project
to choose a location, and `ROX_RAT` to select the Rat executable. Save
`--json` output for `rox work FILE` or `rox compare BASE NOW`. Only a
replay checks saved evidence against the current project.

Use one `--file` or one or more `--claim` arguments. A file path is relative
to the folder with `rox.toml`. The example's C++ source, specification and
proof companion all select `pair_is_under`. The Blood source selects all
four claims. Rat receives the names in manifest order. A path with no
matching claim gives an error. Header dependencies still belong to Rat's
snapshot and replay checks.

The selected equality mentions two declared units and counts as one
claim. `coverage.units` lists the selected units and any declared units
without a claim. These counts say nothing about functions outside the
manifest, how many bodies translated, or whether every function is safe.

In VS Code open the project folder and choose **Rox → Continuous Proving…**.
Use **Choose Project Claims…** or **Select Project Claims for This File**,
then check, prove afresh or replay. The selected names stay in effect
for that project in the current session, even when you switch files. Use
**Choose Project Claims…** and select all to reset. A project command
uses unsaved buffers and leaves the saved files alone. **Inspect Project
Evidence** opens the last report as JSON. Editing withdraws the displayed
results.

### Review a statement

[Prakalp Choubey](https://x.com/ChoubeyPrakalp) asked whether a reviewer
could see the old and new `ensures` clauses side by side without reading
a raw `approvals.json` diff. His question prompted the project diff views.

After checking the project, choose **Review Project Claim…** and open
`pair_is_under`. Read the statement, assumptions, targets and source links.
Open `bridge/Proof.antt` to inspect or edit the companion. After an edit
run another check. Approve a displayed statement only if it says what you
want verified. You can forget the approval in the same view.

**What changed in the requirement?** After checking a changed claim,
choose **Compare approved ↔ current** above the statement. VS Code's
diff editor puts the last local approval on the left and the current
statement on the right in side-by-side mode. It follows your diff layout.
Both panes show the assumptions, subjects, target, build options and
specification identity. For example, a change from `r > n` to `r >= n`
can show **Proof · proved** and **Statement review · changed**.

To review a teammate's change, choose **Compare with approval file…**
and select the protected export. This works even on a machine with no
local approval. The file must identify this manifest and claim. Rox
checks the stored statement against its digest. A digest alone cannot
recover the old text. The file's origin still matters. Either comparison
is read-only and expires on a project edit. Return to the statement
to approve it separately.

**What changed in the file?** In a source file, specification or proof,
choose **Rox → Compare File with Project Approval…** from the context
menu or Command Palette. If several approved claims use that file,
pick the one you want. The left side shows the text at approval. The
right side is your working file, including unsaved edits. Rox reads
the manifest without asking Rat to run a proof. This works while a
theorem is incomplete and after you reopen the project.

Try these edits one at a time. Compare the file before a check,
then check it and review the statement.

| Edit | Effect on review |
| --- | --- |
| Add `requires n < 100` to [`after`](rox/tests/unirox/conditional/words/words.blood) | The same `ensures` now covers fewer inputs. The new assumption requires review. |
| Change `r > n` to `r >= n` | The weaker promise also proves. The changed statement requires review. |
| Rename a bound variable in [`proof_pair`](box-antt/examples/bridge/Proof.antt) | The statement stays approved. The edited proof still needs verification. |

**Review Project Claim…** links the changed files even when the
statement stays approved.

The [installed test](editors/vscode/test/installed/host.ts) tried
the two Blood edits against one export of the original. Rat returned
0 for each proof. CLI replay with `--require-reviewed` returned 1
for each changed statement. Both checks used unsaved text.

Rox keeps copies of the claim's checked source files, specification
and proof companion in local extension storage. **Forget approval**
removes that decision and its stored copies. The exported JSON carries
the statement and digest. It cannot reconstruct an old proof file.
For an older local approval with no saved files, review the current
statement and choose **Confirm statement and remember files** to start
comparing future edits.

Change the C++ shift from 32 to 31. The intended equality stays the same.
Its review can still say **approved** while the proof says **refuted**.
Changing the specification, assumptions, subjects or target requires a
new decision. For Blood's compiler checks the reviewed statement also
depends on the source that determines which checks exist.

Use **Export Approved Project Statements…** to share the current selection's
approved statements. Save the file beside `rox.toml` or in a parent folder.
Updating an existing file keeps entries outside the export. The editor
never takes a local approval from this file. A colleague or agent can use
it as a baseline.

```sh
rox check . --approved approved-claims.json
rox check . --claim pair_is_under --require-reviewed approved-claims.json --json
```

`--approved` fails if a reviewed statement changed, disappeared or can no
longer be identified. `--require-reviewed` also requires a matching approval
for every selected claim. An unselected claim still declared in the manifest
is marked `not checked`. The report keeps Rat's exit in `run.exit`, review
in `review` and the combined command status in `exit`. A failed review can
raise a successful check to exit 1. Missing evidence or invalid input still
gives exit 2.

For a required CI check, run the whole project with no selection. Use
a baseline from the protected branch or a separate trusted checkout.
Keep the job, its choice of tools and that file outside the proposed
edit. For instance, if the export sits one level above the project and
names `project/rox.toml`, the job can run
`rox check project --require-reviewed approvals.json`. Never regenerate
the approvals from the branch under review. A passing proof in the Den
does not establish a reviewer's intent. A change from `r > n` to
`r >= n` can be provable and still fail this check.

A review covers the statement the engine actually records. If it
mentions a type by name alone, a change to the definition can escape
review. Rat can recheck the changed source while Rox still shows the
same statement. Review the referenced definitions separately until
engines include those dependencies.

### What happens when a compiler changes?

A proof is evidence for the recorded inputs and tools. A required
proof can block an upgrade. A reporting job can instead display an
open claim while allowing a separate compilation job to finish.
Make that choice explicit in CI.

Keep the old evidence directory and the JSON report. Replay against
the new setup first. A tool mismatch can give exit 2 before a new
proof is attempted. Use `rox check` in a separate output directory to
get a current answer, or `rox prove` to ask for a fresh proof. In a
required job run all claims, keep the command's exit status, and
require the approved statements. A current open or refuted claim gives
exit 1. An unknown answer or unusable evidence gives exit 2. A stale
record alone says nothing about whether the new build is correct.

The [postage example](examples/lessons/oxcaml/) went through this
when Vox changed from `6a2e600` to `2764bf1`. Both executables
reported 0.8.0. The code and the approved rule were unchanged.
Replay exited 2 and named the changed tool, `vox`, and the affected
claim, `quote_standard`. With the original approval, `rox prove`
ran that claim fresh and exited 0. Replay then passed. The seven
proof artifacts matched byte for byte. Only the SHA-256 of Vox
changed in `evidence.json`.

The [Rust engine test](rox/tests/unirox/requests.rs) changed the
executable with the source held fixed. Replay refused the old record
and preserved it. Check ran a new proof, then reused it on the next
unchanged check. This measures a change of engine on a single function.
It gives no time estimate for a compiler upgrade across the Den.

### Try an agent's repair without changing the baseline

Keep the original record outside the project in `../baseline`. Put the
proposed files in `../edit`, using their project-relative names. Choose
a separate output for the trial. These commands assume an existing
baseline for the same selection.

```sh
rox prove . --overlay ../edit --out ../proposal --json
rox replay . --overlay ../edit --out ../proposal --json
rox replay . --out ../baseline --json
```

Look at the statements as well as the verdicts. A changed promise needs
review even if the proposal passes. The [Rust case](rox/tests/unirox/requests.rs)
tries a change from `n / n` to `n / 2`. Its last replay must still show
the original panic question at zero. A passing trial does not apply the
edit or approve it.

## First milestone and owners

**Rox maintains this plan and the integration branch.** Rox owns the CLI,
the editor workflow and the common rules for showing and reviewing claims.
Lox owns C++ extraction and the record of its inputs. Rat on Morro Bay
coordinates UniRox and tracks owners, dependencies, pinned revisions and
test results.

The first milestone uses one [Blood and C++ project](box-antt/examples).
With the configured engines a contributor can run `rox check .`, inspect
the result in the editor and run `rox replay .`. Rat owns the project run.
The earlier `box antt` workflow with `--lox` remains a separate direct
test of the two engines.

### 1. Check both clients against the agreed examples

Rat, Rox and Box agreed on three formats. Rat’s hand-written examples in
`tests/claims` describe the expected results below. In a live run Rat
calls the owner separately for each claim, so it can keep an independent
answer when the C++ code changes. Each entry in `calls` identifies its
claims. The native files live in `ENGINE/CLAIM/` and the shared C++ model
in `lox/under/`.

- `rox.toml` (`rox-project-1`) names the units, symbols and claims. Only
  `pair_is_under` joins both units and names the specification and proof.
- Both Rox clients call `rat claims`. Rat takes the snapshot, including
  any unsaved edits, asks Lox for the model and passes it unchanged to Box.
  The response (`rat-claims-1`) identifies the selected claims, whether each
  result was fresh, reused or replayed, and where to find the evidence.
- `evidence.json` (`evidence-1`) records each selected claim once with its
  statement, assumptions, inputs, tools, checkers and artifacts. A human
  approval stays in `approved-rules-1`.

| Mixed project case | What the CLI and editor should show | Exit |
| --- | --- | --- |
| Check the original | All four claims pass. Blood discharges two compiler checks. The kernels confirm safety, the postcondition and equality. | 0 |
| Change only C++ to shift by 31 and replay the old proof | Identify `bridge/under.cpp` and the stale equality. Rat marks the other three claims `not_run`. Withhold all four verdicts and leave the record intact. | 2 |
| Check the edited project | Keep the three Blood claims proved. Show `pair_is_under` refuted at `(1, 0)` with both results and both checkers. | 1 |

Always say who checked a counterexample. For the OxCaml postage contract,
Vox can demonstrate a wrong fee by evaluating its model at `subtotal = 5000`.
With `witness.checked_by = ["vox"]`, show **Refuted in the Vox model**.
The two-kernel requirement for the Blood–C++ equality still applies.
A missing tool or unsupported body leaves a visible coverage gap.

For [the Rust example](rox/tests/unirox/rust/rox.toml), the one safety
claim asks two questions about Rattle's build. Does `half` avoid undefined
behavior, and can it panic? Replacing `n / 2` with `n / n` leaves the first
answer proved and the second open at zero. The Rust engine makes a fresh
check for both operations and compares the complete directory on replay.
See [the request and test procedure](rox/tests/unirox/README.md#rust-engine).

### 2. Work in parallel

| Owner | First change | Acceptance test |
| --- | --- | --- |
| Rat | Build and run the mixed project headlessly, including Lox extraction, Box proofs and kernel replay. | An unchanged run can reuse evidence. A changed header invalidates dependent work. Missing evidence fails replay. |
| Rox | Send the same requests from CLI and editor. Define the common claim and review rules. Supply the Rust case through Rattle. | Both interfaces select the same claims and explain the same changes. A Rust-only crate still passes its existing tests. |
| Box | Own the mixed example, the correspondence between word types and the equality theorem. Consume the model produced by Lox. | Report Blood compiler checks, safety, the postcondition and equality separately. Changing only C++ can break equality while the Blood claims stay proved. |
| Lox | Supply the C++ model and the exact inputs used to extract it, including headers, flags, target and FTLC version. | A header-only change invalidates replay. An unsaved edit is checked without changing the file on disk. |
| Vox | Supply a small existing OxCaml example, its native proof and a failing edit. | Rox can locate the claim, request replay and report the failing edit without losing OxCaml-specific assumptions. |
| Grotto and Rox editor maintainers | Assemble the pinned adapters and tools from a clean checkout. | Install into an empty profile, verify, edit, replay, repair and reopen on each supported platform. |
| Rats and Rat/Den maintainers | Factor out repeated pure decisions as Rattle-checked Rust. Supply shared scripts through the Den with dialect `rats`. | Reject omitted or duplicate claims and stale inputs. Test a pinned script with both complete and incomplete results. |

### 3. Run the joint test before moving repositories

Rat schedules the shared workers and collects the following evidence from
the owners. The [live test procedure](rox/tests/unirox/README.md#live-joint-test)
records the tool identities and first failing step. CI exercises the clients
with controlled records. Track live runs in the [roadmap](#unirox-roadmap).

1. Prove and replay the original pair with both AnTT kernels. Record the
   native reports, selected claims and tool revisions.
2. Change only the C++ shift to 31. Reject the previous replay, recheck and
   show the difference at `(1, 0)`. Keep the independent Blood results.
3. Restore the C++ code. Repeat with an edit to Blood, a changed companion
   and a missing proof artifact. Each must invalidate the affected evidence.
4. Restore all inputs, replay successfully and compare with the baseline.
   Run one Rust and one OxCaml example through the same workflow.

The milestone passes when all four engines work through Rat and Rox from
a clean checkout, the mixed example passes the edit and repair cycle, and
CLI and editor agree on coverage and proof status. Rat records the tested
revisions and Rox records the expected user-visible results.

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

- [x] Agree on the [manifest, run and evidence formats](#1-check-both-clients-against-the-agreed-examples).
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
- [x] Run the [mixed test](#3-run-the-joint-test-before-moving-repositories)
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
- [x] Evaluate the [LexLean experiments](#lexlean) on translation errors,
  statement identity and proposed proof repairs. The first is a
  differential test. A proof of translation correctness remains open.
- [x] Check an agent’s suggested repair through Rat using a Rust
  overlay and a separate evidence directory. With Rat `929d1dc` on
  Intel macOS, replacing `n / n` with `n / 2` proved the same statement.
  Replay accepted the repair and reproduced the original open claim.
  The source and original record stayed unchanged across the 44-second run.
- [ ] Revisit repository moves once independent builds and replay agree.

## Repositories and migration

- [Rox](https://github.com/querygraph/rox) owns the product, Rust integration
  and combined editor. Box lives in the integration branch. Bring Lox into
  this tree once independent builds and proof replay are reproducible there.
- [Lox](https://github.com/querygraph/lox) remains independently buildable
  during the transition. Preserve its CLI, tests and proof inputs.
- [Vox](https://github.com/querygraph/vox) can keep its OxCaml build and
  Aurox library while participating in the same checks and release tests.
- [Rats](https://github.com/querygraph/rats) holds the Rattle-provable Rust
  shared by Box and Lox. They use layout and proof-completeness functions.
  Lox also uses flow summaries. Proving these functions covers those
  functions alone.
- Rat resolves locked packages and retrieves scripts by dialect. The Den
  serves signed packages and single-file scripts. Keep them independently
  usable. Grotto supplies common infrastructure. Revisit its repository
  boundary once there is experience with a unified Rox build.

Start with shared reports, command dispatch and reproducible builds. Then
share the project graph and replay rules. Move code only when the same
positive and negative examples still pass from a fresh checkout.

## Related Work

### LexLean

[LexLean][lexlean] starts with a document in a controlled language. It
generates both readable LaTeX and a Lean 4 program from one typed
representation. `lexlean verify` checks the generated modules, replays them
with `leanchecker` from the same toolchain, audits the axioms each declaration
uses and records the evidence.

LexLean uses [translation validation][lexlean-validation] for functions
selected for Rust generation. Its [`checkedSum` example][lexlean-sum] adds
two `UInt32` values and returns `Option UInt32` to account for overflow.
For each entry point Lean checks a chain of proofs relating the source
definition to an intermediate program and then to the generated Rust syntax
tree. The composed theorem covers representable inputs under LexLean’s Rust
semantics. The text printer, export wrappers and `rustc` are outside the
theorem. LexLean tests them separately by comparing results.

UniRox starts with independently written programs. Both AnTT kernels check
that the models of `words.pair` and `FK::under` agree. We still
[trust the translations into those models](box-antt/README.md#scope-and-trust).
Consider a second experiment beyond the C++ edit above. Keep the shift at
32 in both sources and deliberately make both translators emit a shift by
31. Equality alone could still pass. The Blood postcondition would catch
the error if translated faithfully. A separate [translation check for each
function][lexlean-certificate] should reject both faulty models.

The [packing experiment](rox/tests/unirox/translation.rs) now reads the
two emitted expressions, recognizes their widening, shifts and OR, and
compares the result with the concatenation of the two words' bytes.
With the faulty shift from the C++ edit applied to both expressions in
memory, input `(1, 0)` gives two equal results of `2147483648`. The
independent check expects `4294967296` and rejects both. This experiment
tests individual inputs and relies on the meanings of the named
operations. A certificate for the whole translation remains future work.

Two other ideas from LexLean helped shape the client tests.

- **What did the reviewer approve?** LexLean’s [statement ID][lexlean-id]
  omits the proof and includes the declarations the statement refers to.
  Today a definition behind a named type can change without changing
  [Box’s review digest](box/README.md#review-a-change). Our
  [review test](rox/src/claims/review.rs) reproduced this limit. Include
  the definition in the assumptions and a change requires review.
  Editing the proof alone leaves the approval intact.
- **Did a suggested repair work?** LexLean tries an
  [`unfold` edit][lexlean-repair] on a copy and offers it only if Lean
  accepts it. The original run still fails. In the
  [Rust repair test](rox/tests/unirox/requests.rs) Rat checked an agent's
  proposed edit on a separate snapshot. The proposal proved the same
  statement while the original still had an open panic question.
  Neither the source nor the original evidence changed.

[lexlean]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/README.md#what-it-does
[lexlean-sum]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/examples/production/src/Main.lex.tex#L7-L15
[lexlean-validation]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/CONFORMANCE.md?plain=1#L408-L418
[lexlean-certificate]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/crates/lexlean/src/production/certificate.rs#L1-L20
[lexlean-id]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/crates/lexlean/src/artifact/declaration_id.rs#L176-L201
[lexlean-repair]: https://github.com/UOR-Foundation/lexlean/blob/b77bae8666b8d502a2df987f8e86f816d232dfa0/crates/lexlean/src/verify/repair.rs#L1-L15

## How to contribute

Pick a real function the engine cannot yet model or a property it cannot
yet prove. Include a minimal example, the intended statement, a failing
edit and the repaired proof. Say which compiler behavior is assumed.
For Lox, useful next cases include instance methods and fields, references
and aliasing, array bounds, loops with invariants and object lifetimes.

Count definitions discovered, bodies translated, claims requested and
claims proved separately. An unsupported definition, a missing specification,
an inconclusive proof and a counterexample call for different work.
