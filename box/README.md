# Box

Box says what Blood's compiler proved about each function of a package, in the forms that Rox and Vox use. It asks Blood and proves nothing by itself.

Blood's compiler proves in advance that a check of arithmetic or of bounds can't fail, and then takes that check out of the program. Every other check stays, and stops the program when it fails. `blood profile --prove` lists the checks of both kinds for each function. Box finds the functions in the source by itself and reports that list for each of them, also for one that Blood's prover says nothing about.

```
box check [FOLDER]       for a person: a line for each function, and each check that stays in the program
box verdicts [FOLDER]    for other programs, as `verdicts-1`
box contracts [FOLDER]   each function's `requires` and `ensures`, with the digest that a person approves
box functions FILE       the functions of a file, for an editor
box report [FOLDER]      what a registry keeps about the package
box setup                which Blood is here, and whether this Box was tried with it
```

`box --help` says what each takes and what the exit status means.

## What a verdict means

Box never calls a function proved. Blood proves the checks that it lists and nothing else, so a function whose listed checks are all proved is `partial`, with the reason. One with some of them proved is `partial` too, and one with none is `open`, each with a reason for every check that stays. A function that the prover doesn't read is `unknown`, with the cause: it is inside an `impl`, or it has type parameters, or the prover left it out. So is every function of a package that Blood refuses.

## Contracts that a person approved

Blood checks a function's `requires` and `ensures` while the program runs. So whoever deletes an `ensures` deletes a check, and nothing says so. A person can approve a function's contract in the editor, which is its head and those clauses, and export what was approved to a file for the project to keep. Then `box check --approved box-approvals.json` fails a build in which an approved contract has changed or gone. `box contracts --approved` does the same without asking Blood.

## Blood

Box runs the `blood` that the system finds, or the one that `BOX_BLOOD` names. It reads the answers of Blood 0.0.24 and 0.0.25, and of no other version: they change from one version to the next, and Box would have to guess at what changed. With another version, every function is `unknown` and the reason says so.

## Tests

`cargo test` needs neither Blood nor a network. `tests/samples` has small packages. Each has what a version of Blood answered about it, under `answers`, and what Box has to make of that: `verdicts.json`, `check.json`, and a `report-VERSION.txt`, which the registry's own checker wrote from the same answers. `BOX_KEEP=1 cargo test` writes the first two again. Read the change before you commit it. `tests/changed` has answers of the prover that were changed by hand, each with what that checker says to it.

`editors/box` has Box's part of the editor.
