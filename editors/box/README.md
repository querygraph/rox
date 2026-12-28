# Box for Blood

Open a trusted package containing `package.blood`. Set `box.blood` to an absolute compiler path if `blood` is outside your PATH. Run **Box → Check Setup**. The combined preview also offers these actions in **Rox → Continuous Proving…**. Save the package before checking it.

## Review compiler checks and contracts

Click **Verify** above a function or run **Box → Verify Every Function in This File**. Box reads Blood 0.0.24 or 0.0.25. The results show the arithmetic and bounds checks that Blood proved and the checks that remain at runtime. Compiler coverage is at most **partial**. Functions Blood skips, including generics and methods, stay **unknown**.

Blood checks `requires` and `ensures` at runtime. Read the clauses and approve a rule to record a human decision. Changing the signature or clauses requires another review. **Box → Export Approved Rules…** saves your decisions. Use `box check --require-reviewed approved.json` in CI to require a complete review. Editing a body can break a contract even when this review still matches.

## Prove a selected definition

Use Blood 0.0.25 and a local Docker engine that runs Linux amd64. The combined preview carries both AnTT kernels. The commands use a saved package and a new proof directory. They never grant approval.

1. Run **Box → Open the Blood Packing Example**. Put the cursor in `pair` and run **Box → Prove Blood Function with AnTT**. Inspect the safety and result questions in the read-only summary.
2. Run **Box → Inspect AnTT Proof Files…** to read the generated model, goals and kernel log. **Box → Replay the Last AnTT Proof** builds fresh evidence for comparison.
3. Change `<< 32` to `<< 31` in the body and save. Both shift bounds still hold. A new proof identifies `a = 1, b = 0` as a counterexample. Restore `32` and prove again.
4. Put the cursor in `one_hot` and prove it. Change `requires n < 8` to `requires n <= 8`, save and prove again. Box shows that `n = 8` shifts past the end of an eight-bit word. Restore the guard, save, prove and replay.
5. Use **Box → Save AnTT Verdicts for Rox…** for a portable report. An agent can read it with `rox work FILE`. For persistent replay evidence use `box antt build` and `box antt verify` in [the CLI walkthrough](../../box/README.md).

To compare Blood with C++, install clang++ and libclang and run **Box → Try the Blood and C++ Proof**. Lux extracts `FK::under` and both kernels check its agreement with `words.pair`. For your own inputs use **Prove Against an AnTT Specification…** or **Prove Agreement with C++ via Lux…**. Review the specification as carefully as the implementation. Failure of the companion may leave independent Blood questions proved. Changes to any proof input require a fresh check.
