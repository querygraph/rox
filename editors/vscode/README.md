# Rox for Rust

For the combined extension and the four walkthroughs, see the
[Rox extension guide](../continuous/EXTENSION.md) and
[Install the four toolchains](../../INSTALL.md).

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

You need Docker. The prover uses x86-64 Linux, so Apple silicon needs emulation.
[The Rox page](https://querygraph.github.io/rox/) lists the contents of the prover.
A proof covers Rattle's build of the code. Your `rustc` build can differ.
Rattle has known soundness gaps.

## Review and replay in a source build

Open a trusted folder and run **Rox → Continuous Proving…**. The menu follows the active file and the tools included in your build. The [combined preview](../continuous/README.md) also lists Vox for OxCaml, Box for Blood, Lox for C++ and Rat’s Packages view. The standalone build includes the Rust adapter and the Rat commands below.

In the combined preview, try **Box → Try the Blood and C++ Proof**. Read the named safety, postcondition and agreement claims. The proof view offers replay and a portable report. A checkmark records a separate decision by a person. The [Blood guide](../box/README.md) explains how to inspect and repeat the check.

Use the matching Rox binary. The Den and Rattle commands need Rat with JSON proof results. They use the machine setting `rox.ratExecutable` first, then the shared extension's `rat.executable`, then bundled Rat, then PATH. Use absolute paths for overrides. The Packages view uses `rat.executable` independently of the Rox override.

The integration branch also offers **Choose Project Claims…** for a folder with `rox.toml`. Check, prove afresh or replay the same selection. Unsaved files are passed in a temporary overlay. See **Rox Project Claims** in Output for statements, assumptions and counterexamples, or choose **Inspect Project Evidence** for the full record. Editing clears the current results. These actions require [Rat’s project interface](../../UNIROX.md#project-commands-on-the-integration-branch).

Use **Select Project Claims for This File** on a source, specification or proof companion. Both sides of a cross-language equality select the same claim. **Choose Project Claims…** shows the current selection. Select all to reset it. The output counts declared units separately from proved claims.

Choose **Review Project Claim…** after a check. The read-only view shows the requirement, assumptions and proof result. Use its links to edit a source or proof companion. Run the check again to see what changed. **Approve statement** records the requirement you intend, even when the current implementation fails it. **Forget approval** removes that decision. Use **Export Approved Project Statements…** to [compare the selected decisions from the CLI](../../UNIROX.md#review-a-statement). Updating an existing file preserves other entries.

If a requirement changes, choose **Compare approved ↔ current** above the statement. The VS Code diff shows the approved and current clauses, assumptions and targets. To compare with another reviewer's baseline, use **Compare with approval file…** and select a trusted export. The comparison needs the old statement text. It grants no approval. Return to the statement to make a decision.

For an edit in progress, right-click the source or hand-written theorem and choose **Rox → Compare File with Project Approval…**. Edit the working file on the right while reading the previous version on the left. This works before proving. After a check, the statement links changed files even if the statement still matches. The file copies stay in local extension storage and are omitted from the JSON export.

Thanks to [Prakalp Choubey](https://x.com/ChoubeyPrakalp) for asking how to review the old and new `ensures` clauses side by side.

- **Review Open Claims from the Last Rust Check** lists the selected file's unfinished work. Choose a function to see the source and its job side by side. Edit the Rust file, verify again and review any changed promise separately. Enable `rox.fresh` for a fresh run.
- **Review Open Claims from a Report** reads a full Rox, Box, Box AnTT or Lox check or a portable `verdicts-1` report. Resolve any refused Rust inputs before creating a work list. **Review Open Claims from the Den** asks Rat for a Rust or OxCaml report, for example `rox:percent-encoding@2.3.2`. Archived jobs have no link to local source.
  For Lox, the picker names the version when recorded and shows each
  condition as written. **Proved under conditions** lists assumptions
  even if the report has no open work. Choose the function for the
  full conditions and questions. For Lox, **to be repeated** means the inline rule came
  from an old or unidentified Lox. Recheck the source before using it
  as a baseline. The report on disk stays unchanged.
  For Box, the picker shows **unknown** and explains when Box could
  establish neither that some input meets the precondition nor that
  none does. If an older report put that warning in the assumptions
  of a proved claim, the picker says **to be repeated**. Selecting it
  opens the original assumptions and the reason for another check.
- **Compare Saved Verdicts** takes the independent baseline first. **Check Replay against Saved Den History** takes the Rat replay receipt first. Both open the CLI result, including any losses. The history command applies no age cutoff.
- **Verify Saved Rattle Package** runs `rat prove --locked --json` from the nearest enclosing `rat.toml` in the workspace of the active `.rt` file. Save local changes first. With `rox.fresh` it also passes `--fresh`. Look for this action above the editor or in its context menu. A failed proof points to the saved source only when the package digest matches and Rat names a file in it. Editing clears the diagnostics. Run it again after editing. A package result cannot certify an individual buffer.

These commands open JSON in untitled documents. Keep private reports local. A review job records what was asked and what still needs work. Only a separate approval records your decision about a rule.
