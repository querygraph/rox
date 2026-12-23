# Rox for Rust

Click **Rox: Verify** above a function. Rox asks Rattle whether the function is safe and whether it can panic, and shows the reason at its line. It reads what is on the screen, saved or not, and never changes your files.

To say more, write a rule above the function. `rustc` sees only a comment.

```rust
//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}
```

Once you have read a rule, choose **Approve this rule**. If the signature, a rule or a type that they mention changes later, Rox tells you, even if the new proof passes.

You need Docker, and the file `rox-rattle-ID.tar.zst` in `~/.cache/rox`. `rox setup` downloads it, or see [querygraph.github.io/rox](https://querygraph.github.io/rox/). A proof covers Rattle's build of the code and not `rustc`'s. Rattle is a research preview with known holes.
