# UniRox

**One verification platform, four language engines.** A developer should be able
to open a mixed project in Rox, state a property in the language of the code,
see what was checked and replay the proof after an edit.

This is a design proposal. The combined editor preview and the Blood–C++
bridge already work. The unified command line, project graph and repository
consolidation below are proposed next steps.

## Today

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

## Share the work around a proof

Grotto assembles the combined `querygraph.rox` extension from language
adapters. The portable `verdicts-1` format lets Rox present work and compare
results. Keep the native reports for the exact statements, build identities,
assumptions and evidence each checker knows how to validate.

Move the following responsibilities into the shared platform as their
interfaces stabilize.

- Discover projects, dispatch commands and snapshot source files, unsaved
  buffers, local dependencies and companion specifications.
- Run proof tools, record versions, cache by the actual inputs and
  distinguish reused evidence from fresh replay.
- Present diagnostics, examples, counterexamples and proof coverage in one
  editor. Track human approval separately from mathematical proof.
- Compare the same claims across changes. Report removed obligations,
  changed assumptions, unsupported constructs and stale inputs explicitly.
- Package the adapters, verify the programs shipped with them and exercise
  installation, editing, replay and repair on each supported platform.

Keep compiler integration, typed representations, language semantics, proof
generation and standard library models with each engine. An unsigned shift,
an array access and a callback can have different obligations in different
languages. A shared status must preserve those differences.

## Prove agreement across languages

Blood’s own verifier gives Box a starting point. The additional question is
whether a Blood implementation preserves a property that another program
depends on. Give each result its own name, assumptions and evidence.

In the working example, Blood’s `words.pair` and the C++ helper `FK::under`
pack two 32-bit inputs into one 64-bit value. Box asks Lox for the selected
C++ model. A companion maps the two word representations and proves equality
for every input pair. Both AnTT kernels check that theorem.

Changing a shift from 32 to 31 can leave the operation in range while breaking
agreement. For inputs 1 and 0 the expected result is 4,294,967,296 and the
edited result is 2,147,483,648. A useful report shows the surviving safety
claim, the failed equality and a witness. Replay must notice an edit to
either source, including a header, and pass again after repair.

## Proposed user interface

These commands illustrate the intended experience. Use the individual
engine commands for language-specific checks today.

```sh
rox check .
rox check main.cpp
rox check sort.ml
rox check kernel.blood
rox check lib.rs
rox prove .
rox replay .
rox coverage .
```

Project verification should identify the chosen engine for each definition
and the owner of each cross-language claim. A project summary should let a
reader move from a count to the exact source, property, tool and proof.

## First milestone and owners

**Rat on Morro Bay coordinates UniRox.** Rat keeps one list of owners,
dependencies, pinned revisions and test results. Rox owns the integration
branch and reviews changes to the shared interface. Each language team owns
the meaning of its claims and the evidence needed to replay them.

Start with one mixed project. From a clean checkout a contributor should be
able to run `rox check .` on the [Blood and C++ example](https://github.com/querygraph/rox/tree/lox/rox-interop/box-antt/examples),
inspect the result in the editor and run `rox replay .`. These project
commands are the first deliverable. Today the example uses `box antt`
with `--lox` and the combined editor.

### 1. Agree on the inputs and results

Rox and Box should check in the smallest project description that names
the Blood entry point, C++ source and symbol, companion specification and
proof. Cross-language claims must be explicit. A shared function name
alone gives no reason to expect two implementations to agree.

Rox should record the engine, claim, source locations, input digests, target,
tool versions and native report for each result. Reuse `verdicts-1`,
`rox work` and `rox compare` for review. Keep the native proof artifacts
for replay. Show a missing tool or an unsupported body as a gap in coverage.

### 2. Work in parallel

| Owner | First change | Acceptance test |
| --- | --- | --- |
| Rox | Dispatch the project from the CLI and editor. Keep the existing Rust path through Rattle. | The same saved inputs select the same claims in both interfaces. A Rust-only crate still passes its existing tests. |
| Box | Own the mixed example, the correspondence between word types and the equality theorem. Invoke Lox once per selected C++ model. | Report Blood compiler checks, safety, the postcondition and equality separately. Changing only C++ can break equality while the Blood claims stay proved. |
| Lox | Supply the C++ model and the exact inputs used to extract it, including headers, flags, target and FTLC version. | A header-only change invalidates replay. An unsaved edit is checked without changing the file on disk. |
| Vox | Supply a small OxCaml example, its native proof and a failing edit. Exercise the same result interface while continuing OxCaml coverage work. | Rox can show the claim, locate it in the source, replay it and report the failing edit without losing OxCaml-specific assumptions. |
| Grotto and Rox editor maintainers | Assemble the pinned adapters and tools from a clean checkout. | Install into an empty profile, verify, edit, replay, repair and reopen on each supported platform. |
| Rats and Rat/Den maintainers | Factor out repeated pure decisions as Rattle-checked Rust. Supply shared scripts through the Den with dialect `rats`. | Reject omitted or duplicate claims and stale inputs. Test a pinned script with both complete and incomplete results. |

### 3. Run the joint test before moving repositories

Rat schedules the shared workers and collects the following evidence from
the owners. Rox runs the same cases in CI and records the first failing step.

1. Prove and replay the original pair with both AnTT kernels. Record the
   native reports, selected claims and tool revisions.
2. Change only the C++ shift to 31. Reject the previous replay, recheck and
   show the difference at `(1, 0)`. Keep the independent Blood results.
3. Restore the C++ code. Repeat with an edit to Blood, a changed companion
   and a missing proof artifact. Each must invalidate the affected evidence.
4. Restore all inputs, replay successfully and compare with the baseline.
   Run one Rust and one OxCaml example through the same workflow.

Once these checks pass, use the recorded dependencies to rerun only affected
claims and report project coverage. Then consider moving Lox into Rox.
Schedule that move independently of new C++ and OxCaml language support.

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

## How to contribute

Pick a real function the engine cannot yet model or a property it cannot
yet prove. Include a minimal example, the intended statement, a failing
edit and the repaired proof. Say which compiler behavior is assumed.
For Lox, useful next cases include instance methods and fields, references
and aliasing, array bounds, loops with invariants and object lifetimes.

Count definitions discovered, bodies translated, claims requested and
claims proved separately. An unsupported definition, a missing specification,
an inconclusive proof and a counterexample call for different work.
