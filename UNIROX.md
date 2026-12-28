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
