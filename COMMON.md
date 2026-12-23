# What Rox and Vox share

Rox checks Rust and Vox checks OxCaml. A person who knows one should be able to use the other. This page names the ideas that both have, says where they differ and why, and gives the rule for keeping them aligned.

It was written on 2026-12-22 from Rox's code and from Vox 0.7.2, and corrected the same day by the session that works on Vox.

## The promise to the user

1. You keep your language, compiler and files. The checker never edits them.
2. Ask about one function. The checker follows what it calls.
3. You learn something before you write a rule.
4. A claim names what was proved, by what, about which exact bytes.
5. "Not proved" is never shown as "wrong". Only a concrete input shows that code is wrong.
6. What is outside the proof is listed, not left for the reader to notice.
7. When a rule changes, a person reads it again, even if the new proof passes.

## Ideas

| Idea | Vox today | Rox today | Shared form |
|---|---|---|---|
| **Function** | Top-level binding, by the compiler's parser | Any `fn` with a body, by Rox's own scan | A name, a byte range, a name range and the source's SHA-256 |
| **Snapshot** | The visible text of the module and its companions | The visible text of the crate's files | Each file's exact bytes. A result is dropped if any of them changes. |
| **Safety** | No out-of-bounds read, no wrapped number | No undefined behavior. Panics are a separate question. | Always say which of the two is meant |
| **Requires** | `[@@vox.requires valid]` | `//@ panics only when high < low`, or `//@ requires i < v.len()` on an `unsafe fn` | A condition on the caller. See the difference below. |
| **Ensures** | `[@@vox.ensures correct]` | `//@ ensures result <= 100` | True of each result that is returned |
| **Invariant** | `[@@vox.invariant counted]` | `//@ invariant low <= high` | True each time the loop's condition is tested |
| **Ending** | AnTT checks that the generated definitions end. Callbacks and tasks are assumed to. | Only on request, with `--ends` | Say so whenever a claim leaves it out |
| **Approval** | A SHA-256 of the typed rule and every definition it uses | A SHA-256 of the signature, the rules and the fields of each struct that they lead to | A digest of all that a person must read. The editor keeps it outside the project, and can export it. |
| **Who relies on a rule** | From V67, the direct and indirect callers of a changed rule | A caller is checked against its callee's rule, but isn't listed | Name them when a rule changes |
| **Outside** | Listed per module | `not confirmed`, with the reason | Listed, with a reason |
| **Reuse** | Same inputs, same evidence. From V67, a caller's kernel run is reused if its generated AnTT is identical, byte for byte. | Same files and same Rattle, same answer | A key over everything that could change the answer |

## Verdicts

Both editors show one of these five, with these icons.

| Verdict | Means | Vox | Rox |
|---|---|---|---|
| `proved` | The function meets its rule, or is safe and never panics if it has none | Verified | safe, never panics, or only when its rule says |
| `partial` | Something was proved, but not all that a reader may expect | No direct claim | safe, may panic or may not end, or safe if the functions set aside are |
| `refuted` | A concrete input breaks it | V110 | None yet. With `--examples`, Rox shows an input that panics, but a function that may panic breaks no claim, so it stays `partial`. |
| `open` | Rox or Vox couldn't prove it. The code may still be right. | V302, V303, V402 | not proved safe, or a rule isn't proved |
| `unknown` | There is no verdict, because the code is unsupported or a tool failed | V201, V202, V301, V304, V401, V501 | not confirmed |

An approved rule that has changed (V306 in Vox) is not a sixth verdict. The proof passes and the reader has something to do. The verdict stays `proved`, but the title and the link above the function show a warning in its place, and there is a problem at the function. That holds for every function that a check covers, and also when an approved rule is deleted. If a proof passes but its rule couldn't be compared, the title says that instead. A failed proof keeps its own words.

## Differences that should stay

- **Rules are written differently.** Vox names a predicate that is ordinary OxCaml, so it can also be run and tested. Rox writes an expression in a comment, because Rust has no place for a clause that `rustc` accepts without a macro crate. Both read as code and neither needs AnTT.
- **A failed condition means something else.** Breaking Vox's `requires` leaves the function unspecified. Breaking Rox's `panics only when` makes it panic, which is defined. So Rox doesn't call it `requires`. It keeps that word for an `unsafe fn`, where a failed condition is undefined behavior.
- **The unit of work differs.** Vox proves the selection. Rox checks the crate and shows each function.
- **The evidence differs.** Vox replays its proof with two AnTT kernels and shows the generated AnTT. Rox relies on Rattle's build, and has no proof file to open yet. The editor names the evidence and doesn't suggest that they are equal.

## Approvals that travel

An approval in the editor is private, and is the only one that the editor trusts. On request, the editor exports the approvals of a file to `rox-approvals.json` or `vox-approvals.json`, for the project to commit. A person reviews that file like any other change, and a build holds the code to it, as with `rox check --approved FILE`.

The format is `approved-rules-1`, for both tools:

```json
{
  "format": "approved-rules-1",
  "tool": "rox",
  "rules": [
    {"file": "src/lib.rs", "function": "midpoint", "digest": "…", "contract": {"rules": ["panics only when high < low"]}}
  ]
}
```

- It is the same on every machine. `file` is relative to the file's own folder and uses `/`. There is no full path, name, date or tool version. The rules are sorted.
- `digest` decides. `contract` is there so that a reviewer can read what was approved, and nothing is compared with it.
- **The editor writes this file and never reads an approval from it.** Otherwise an edit to the project could approve itself.
- A build fails if a rule has changed or gone. It says so if it couldn't compare one.

## One editor, two adapters

`editors/core` has everything about VS Code that isn't about a language: the links above functions, the results view, snapshots, stale results, cancelling, approvals and comparing rules. It must never mention a language or a tool, and a test checks that. `core/manifest.ts` makes most of `package.json`. Each extension is a short `manifest.json` and an adapter with these parts, whose types are in `core/types.ts`:

| Part | Job |
|---|---|
| `id`, `name`, `extension` | Prefix commands and settings, and choose files |
| `outline({file, text, options, signal})` | Find the functions. It starts no proof. |
| `capture({file, outline})` | Say which files make up the snapshot |
| `check({snapshot, id, options, signal, progress})` | Run the tool, with progress and a way to cancel |
| `read(report, snapshot, id)` | Check the report, then give each function a verdict, a sentence and rows for the view |
| `rule(result, id)` | Give what has to be read, and its digest. `undefined` says that there is no rule, and `null` that it couldn't be read, as when a proof fails. |
| `commands({context, register, reset, options, log, window, current})` | Add the tool's own commands, such as opening a proof |
| `setup({options, signal, progress})` | Get the tools ready, and say what is there. An error says what is missing. |
| `example` | Name a file in the extension to try things on. The person gets a copy. |
| `affectsOutline(filename)` | Say whether a change to this file makes every function list stale |
| `agrees(snapshot, outline)` | Say whether the files are still the ones that the function list was made from |
| `dispose()` | Stop anything that stays up between checks. It is called when settings change and at the end. |

Vox's checks of its own report, such as both kernels and no axioms, stay in Vox's adapter. The core shows only what an adapter's `read` accepted. All parts after `read` can be left out. `offers` in `manifest.json` names the commands that go with them: `checkSetup`, `openExample`, and `verifyFile`, which lists each function that one check gave a verdict. From that list a person goes to one function, and only there can they approve its rule. `editors/core/test/toy` is the smallest whole adapter.

The editors are written in TypeScript only. `tsc` compiles them to plain JavaScript without a bundler, and Node runs the tests and `dev/` as they are. Nothing that only builds or tests them ships in an extension. The types of one tool's report stay beside its adapter, since the core names no tool.

## Keeping them aligned

- A new idea goes into this page before it goes into either tool. If only one tool can have it, the page says why.
- A change to the core is tested with the toy adapter and Rox's in a real VS Code, and with Vox's when Vox takes the new copy.
- The words in the verdict table are the words in both editors.
- The core and this page live in the Rox repository. Another repository takes a copy together with its hash, and a test there fails if the copy was edited.

## What each could take from the other

- **Rox from Vox:** an input that breaks a rule, `--only`, a worker that stays up between checks, and an offline image in the VSIX.
- **Vox from Rox:** what a function does without any rule, the verdict on every function at once, and a cache that also keeps failures, so that asking again about code that fails is quick.

## When a verdict goes stale

A verdict goes when any file that it depends on has other bytes. VS Code's file watchers can miss a change, so the core also compares the files every few seconds while it shows a verdict. This came up when Rox began to answer from memory in 0.05 seconds, before a new watcher was up.

## Exit status

Both tools give 0 if everything is proved. They give 1 if there is an answer and it is anything else, which includes code that the tool can't read. They give 2 if there is no answer, because a tool is missing, failed or ran out of time. A run that someone stops gives neither 0 nor 1. With several failures, report the earliest in the project's order.

Both test how they compare approved rules against `editors/core/test/cases/approved-rules-1.json`.
