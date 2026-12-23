# Rox for Rust

Start with **Rox: Check Setup**. The first time, it downloads the prover, 158 MB, and has Docker unpack it, which takes 1.4 GB. Then it proves a small function, to see whether that works on your machine. **Rox: Open an Example** gives you a file to try things on.

Click **Rox: Verify** above a function. Rox asks Rattle whether the function is safe and whether it can panic, and shows the reason at its line. It reads what is on the screen, saved or not, and never changes your files. **Rox: Verify Every Function in This File** lists them all, each with its verdict.

To say more, write a rule above the function. `rustc` sees only a comment.

```rust
//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}
```

Once you have read a rule, choose **Approve this rule**. If the signature, a rule or a type that they mention changes later, Rox tells you, even if the new proof passes.

You need Docker. The prover is for x86-64, and nobody has tried it on an Apple chip yet. [querygraph.github.io/rox](https://querygraph.github.io/rox/) says what is in it. A proof covers Rattle's build of the code and not `rustc`'s. Rattle is a research preview with known holes.
