# Rox for Rust, OxCaml, Blood and C++

Prove a claim, change a line and see which guarantee you lost. Repair the line and ask Rat to replay the saved proof. Rox shows the claim, its assumptions and the evidence. A person decides whether the claim says what it should.

## Run your first lesson

Open a new, empty local folder you trust. In the Command Palette choose **Rox: Check Lesson Setup**. Select a language for its setup instructions or walkthrough. **Rox: Install the Four Toolchains** opens the included instructions at any time. Install just the tools for the lesson you want.

| Choose | Prove | Break it |
| --- | --- | --- |
| Rust | Split a bill safely | Reproduce a division by zero |
| OxCaml | Deliver a $50 order for free | Charge 499 cents at the threshold |
| Blood | Wrap a ring index | Step past the only slot |
| C++ | Pack two words like a Blood function | Shift by 31 and compare the two keys |

Use **Rox: Open Lessons…** to switch languages. The lesson works on a disposable copy. The source editor can hold an unsaved change while Rat keeps the evidence for the original. A walkthrough tick records a completed action. It can mean you found a counterexample.

The tools run locally in a trusted window. All four exercises use Docker. **Rox: Check Setup** downloads the Rust prover the first time. **Rox: Check Lesson Setup** only checks existing tools. On an Intel Mac it can start the local Blood launcher to read its version.

## Review a project

Choose **Rox: Continuous Proving…** with the project open. For a project with a `rox.toml` file, check the selected claims, inspect the results and compare any changed statement with the last one you approved. **Rox: Compare File with Project Approval…** shows the old and new inputs. Read changes to assumptions as carefully as changes to conclusions.

Use **Rox: Prove Project Claims Afresh** after a tool change. **Rox: Replay Project Claims** checks saved evidence. A successful proof and a reviewed statement are separate decisions. An agent can use the same project files with `rox list-claims`, `rox check`, `rox prove` and `rox replay`. A project outside a lesson needs its own Rat engine configuration.

**Rox: Review Open Claims from a Report…** reads saved results. **Rox: Compare Saved Verdicts…** checks for lost proofs. Use the Packages view to ask Rat about releases in the Den. Reading the Den needs a connection. A package report describes what was checked for that release. It cannot verify the editor buffer.

## What each check covers

* **Rust** uses Rattle and AnTT. Rattle has known soundness gaps and can interpret code differently from `rustc`. In the bill lesson, Rox also runs the exact built-in edit under `rustc` to reproduce the panic.
* **OxCaml** uses Vox with the typed output of OxCaml 5.4.0+ox. The proof concerns a model. You rely on its translation.
* **Blood** uses Box. A check by the compiler and a model checked by the two AnTT kernels answer different questions. Box reads a subset of Blood. An unsupported feature can leave a claim open.
* **C++** uses Lox and FTLC 0.4.24 for the supplied `FK::under` example and its one-bit edit. Box compares that translation with the Blood model. Both translations are trusted. The extension makes no general C++ verification claim.

Find the [guide, film and examples](https://querygraph.github.io/rox/) and the [sources, licences and checksums](https://github.com/querygraph/rox/releases/tag/v0.3.0). The extension includes a list of tools in `contents.json` and the program sources and versions in `rox/sources.json`.
