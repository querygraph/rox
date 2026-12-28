# Box for Blood

In the shared Rox preview, open a trusted package folder and choose **Rox → Continuous Proving…** or the **Verify** link above a function. Run **Box → Check Setup** to check which compiler answered. See [the CLI walkthrough](../../box/README.md) for the example, strict review mode and agent commands.

Box shows what Blood's compiler proved about each function of a package. It asks Blood and proves nothing by itself.

Blood's compiler proves in advance that a check of arithmetic or of bounds can't fail, and then takes that check out of the program. Every other check stays, and stops the program when it fails. Click **Box: Verify** above a function, and Box says how many of the checks that Blood lists in it are proved. Each check that stays is marked at its line. **Box: Verify Every Function in This File** lists them all.

Box never calls a function proved. Blood proves the checks that it lists and nothing else: it checks a `requires` and an `ensures` while the program runs. So whoever deletes an `ensures` deletes a check, and nothing says so. Once you have read a function's contract, choose **Approve this rule**. If the head of the function, a `requires` or an `ensures` changes later, Box tells you. **Box: Export Approved Rules…** writes what you approved to a file for the project to keep, and `box check --approved box-approvals.json` fails a build in which an approved contract has changed or gone.

You need Blood. Box runs the `blood` that the system finds, or the one that the setting `box.blood` names. Blood reads the files from the disk, so save them before you verify. Box reads the answers of Blood 0.0.24 and 0.0.25, and of no other version, because they change from one version to the next. **Box: Check Setup** says which Blood is there.

Blood's prover says nothing about a function inside an `impl`, or about one with type parameters. Box lists such a function without a verdict, and says why.
