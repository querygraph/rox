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

## Review and replay in a source build

Open a trusted folder and run **Rox → Continuous Proving…**. The menu follows the active file and the tools included in your build. The shared preview also lists Vox actions for OxCaml, Box actions for Blood and the Packages view for Rat. The standalone build includes the Rust adapter and the Rat commands below.

Use the matching Rox binary. The Den and Rattle commands need Rat with JSON proof results. They use the machine setting `rox.ratExecutable` first, then the shared extension's `rat.executable`, then bundled Rat, then PATH. Use absolute paths for overrides. The Packages view uses `rat.executable` independently of the Rox override.

- **Review Open Claims from the Last Rust Check** lists the selected file's unfinished work. Choose a function to see the source and its job side by side. Edit the Rust file, verify again and review any changed promise separately. Enable `rox.fresh` for a fresh run.
- **Review Open Claims from a Report** reads a saved Rox check or portable `verdicts-1` report, including Vox and Box reports. **Review Open Claims from the Den** asks Rat for a Rust or OxCaml report, for example `rox:percent-encoding@2.3.2`. Archived jobs have no link to local source.
- **Compare Saved Verdicts** takes the independent baseline first. **Check Replay against Saved Den History** takes the Rat replay receipt first. Both open the CLI result, including any losses. The history command applies no age cutoff.
- **Verify Saved Rattle Package** runs `rat prove --locked --json` from the nearest enclosing `rat.toml` in the workspace of the active `.rt` file. Save local changes first. With `rox.fresh` it also passes `--fresh`. Look for this action above the editor or in its context menu. A failed proof points to the saved source only when the package digest matches and Rat names a file in it. Editing clears the diagnostics. Run it again after editing. A package result cannot certify an individual buffer.

These commands open JSON in untitled documents. Keep private reports local. A review job records what was asked and what still needs work. Only a separate approval records your decision about a rule.
