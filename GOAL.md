# Goal

Build Rox as a practical version of Rust with proofs from Rattle.

**Practical** means that you keep writing Rust in your own `.rs` files, with your own editor and `rustc`. Rox tells you something useful before you write a single rule, and asks for a rule only when it can say what the rule buys.

Continuous proving should let a person and an agent inspect the same open question, preserve earlier proofs and bring changes to caller promises back to a person. [The roadmap](ROADMAP.md) tracks the source implementation and the remaining language integrations.

The [Box walkthrough](box/README.md) demonstrates this with Blood. A person reviews a contract in VS Code and exports the decision. An agent checks it with `box contracts --require-reviewed FILE --json`, asks Blood to verify the saved code, then uses `rox work` and `rox compare` on Box's portable verdicts. A green mark on a reviewed contract records the reader's decision. The proof covers individual sites listed by the compiler.

The same loop can span languages. In the [Box and Lox example](box/README.md#prove-a-function-and-check-it-again), prove the two Blood claims and the agreement with C++ in one run. A change to C++ can leave both Blood claims true. Keep the outstanding equality visible until replay confirms it again.

A second [Blood example](box-antt/README.md#check-a-shift-supplied-by-the-caller) tests the boundary between caller and implementation. Allow one more input to `words.one_hot` and Box finds an out-of-bounds shift at `n = 8`. Restore the guard, replay the proof and compare the results in Rox.

The [calls example](box-antt/README.md#follow-a-call-and-a-constant) follows constants and calls between functions. A caller answers for the contract of what it calls, and a changed constant brings the contracts that mention it back for review.

The [shapes example](box-antt/README.md#use-structs-enums-and-match) does the same for structs, tuples, enums and `match`. The [tables example](box-antt/README.md#read-from-a-slice-or-a-vec) proves reads from a `Vec` within bounds. The [effects example](box-antt/README.md#change-a-parameter-or-fail) proves functions that change a `mut` parameter and can fail. The [turns example](box-antt/README.md#prove-a-loop) proves loops for any number of turns. The [search example](box-antt/examples/search/search.blood) is the one of [WHY-BOX.md](WHY-BOX.md), which says why somebody who writes Blood would want Box. `box antt coverage` says which functions of a package Box can read, and what stops it at the others. `box antt requires` proposes the `requires` that a proof still needs.

Keep the Rattle-checkable Rust shared by Box and Lox in [Rats](https://github.com/querygraph/rats). The two tools share bit layout and proof counts. Each compiler still has to justify the translation of its own source language.

## What we hold to

- **Claim only what a passing build proved.** A function is "never panics" only if one Rattle build proved it along with everything it calls. Anything else is "may panic" or "not confirmed".
- **Say what isn't covered.** A proof is about Rattle's build of the code, and not `rustc`'s. Rattle is a research preview with known holes.
- **Plain words first.** Name the line, the operation and the condition. Keep Rattle's own goal one step away.
- **The user's file is never edited.** Marks go in a private copy.

## Milestones

1. **`rox check FILE.rs`.** For each function: is it safe, can it panic, and where and why.
2. **Rules beside the code.** A one-line rule, such as "panics only when `high < low`", kept where `rustc` ignores it. Rox puts it in the private copy. A caller is then checked against the rule.
3. **VS Code.** Verify above each function, the reason at its line, and Review the rule, on a core that Vox can share.
4. **Real projects.** Files with `mod` and `use crate::`, then a Cargo package, with the crates that it uses. Say exactly what stops the rest.
5. **More to prove.** Loops that always end, loop invariants and full contracts.

## Coverage

The aim, set on 2026-12-22, is all of Rust, or at least its most common subset. Two numbers say how far that is, over every function in a set of published crates that nobody changed: how many get an answer about safety, and how many about panics.

On 53 crates with 1,554 functions, 886 get an answer about safety (57%): 214 are safe, and 672 are safe if the parts set aside are. 862 get one about panics (55%): 487 never panic, and 375 may. Ten crates give nothing. These crates are small, and many use no others, so Rust at large will do worse. These were measured before 0.2.0, which leaves out more to be safe, so measure them again. The next set should be the most downloaded crates, taken in order and not picked by hand.

## Now

Each milestone works on its test files, and milestone 4 on some real crates. [ROX.md](ROX.md) has the evidence, the gaps and what to do next. [COMMON.md](COMMON.md) has what Rox shares with Vox.
