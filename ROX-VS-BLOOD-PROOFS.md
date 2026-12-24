# Rox and Blood: two meanings of "verified"

[Blood](https://blood-lang.org/) is a new language with "built-in verification". Rox checks ordinary Rust with proofs from [Rattle](https://github.com/anthropics/rattle). This compares what each one can promise.

It rests on Blood's own documents at commit `6e9dfaa` of 24 December 2026: its [security policy](https://github.com/anomalyco/blood/blob/6e9dfaa/.github/SECURITY.md), the [notes on its prover](https://github.com/anomalyco/blood/blob/6e9dfaa/compiler/prove/README.md), its [`verify` library](https://github.com/anomalyco/blood/blob/6e9dfaa/pkg/verify/README.md) and its [language reference](https://github.com/anomalyco/blood/blob/6e9dfaa/skills/blood/references/language.md). We didn't run Blood.

**In short:** Blood mostly checks and tests while you develop and run a program. Rox proves things about code that you already have. They overlap at one point: both try to show ahead of time that a line can't overflow or go out of bounds.

## What Blood's verification is

- **Contracts.** `requires` and `ensures` are checked while the program runs. The security policy says: "They are not proofs."
- **The compiler's prover.** It works out number ranges and ownership. A check of bounds or overflow that it can't prove needless stays in the program, in release builds too. It uses no SMT solver.
- **Refinement types.** `type Month = u8 where self >= 1 && self <= 12` is checked by the compiler where it can, and otherwise when a value is made.
- **A model checker.** It tries every state that a finite model can reach, and shows a shortest path to a broken rule. "Proved" there is about the model. Other tests can compare the model with the real code.
- **Property tests.** They run random inputs, and shrink one that fails to a small example.

## Side by side

| | Blood | Rox with Rattle |
|---|---|---|
| Language | A new one | The Rust you have |
| `ensures` | Checked on each run | Proved for every input |
| "This can't panic" | No such answer for a whole function that we found | An answer for each function |
| Unsafe code | Only in trusted packages, and then trusted | Proved, or set aside and named |
| What checks the proof | Blood's own compiler code, which is tested but not itself proved | AnTT's proof checker |
| Down to machine code | Trusts LLVM | Rattle's proof reaches its own x86-64 build, but you ship `rustc`'s |
| Deadlocks and protocols | Yes, on models | No |
| Speed | Part of every compile | 10 to 30 seconds for a small file, and far longer for big crates |

## Where Blood is ahead

- Its checks come with every compile.
- What it checks is the program that you ship. Rox's proof is about Rattle's build, with three Cargo settings that you have to make yourself.
- It can check a design, such as "both doors are never open". Rox can't.

## Where Rox is ahead

- A tick covers every input. A contract that is checked at run time catches only the inputs that occur.
- It works on existing Rust crates.
- It names what it took on trust.

## Limits of both

Blood calls itself early pre-alpha, and says that its ownership checker "still accepts some unsafe programs". Rattle is a research preview with known holes, and Rox can't read all of Rust.

## What Rox could borrow

1. **Shrinking.** Done on 24 December 2026. `--examples` tried only small and extreme values. Now it goes on with random ones, and makes one that panics as simple as it can (`rox/src/examples/tape.rs`).
2. **Rules checked at run time.** Done on 24 December 2026. If an `ensures` can't be proved, `--examples` tests it on random calls. It shows a call that breaks it, or says "tested, not proved".
3. **Planted bugs.** Blood's library can check that a model with a bug put in on purpose is caught. Rox could break a function on purpose to show that a rule isn't too weak.

Model checking needs a model written next to the code. That is a different tool, and Rox leaves it alone.
