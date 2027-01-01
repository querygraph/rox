# Box for Blood

**Blood already has built-in verification. What does Box add?** Box brings
[Blood’s own verification](https://github.com/anomalyco/blood#readme) into Rox
and lets you ask a question that spans languages. Does this Blood function
return the same value as its C++ counterpart for every allowed input?

New to Box? [Why Box](../WHY-BOX.md) shows on one small example what it
adds for somebody who writes Blood.

For example, [`words.pair`](../box-antt/examples/words/words.blood) packs two
32-bit words into one 64-bit key. Blood proves that the shifts are in range.
Change the left shift from 32 to 31 and it is still in range. But for
`(1, 0)` the key becomes `0x80000000` instead of `0x100000000`. Unpacking
loses the high word, and the result disagrees with [C++ `FK::under`](../box-antt/examples/bridge/under.cpp).

- `box check` reports which arithmetic and bounds checks Blood’s compiler
  proved, which remain at runtime and which contracts changed since review.
- `box antt` translates supported Blood functions into a model. Both AnTT
  kernels check proofs about that model. Here you can prove the unpacking
  contract and, with Lox, agreement with the C++ model for **all** pairs of
  32-bit words. The proofs rely on both translations being faithful.

Rattle checks selected Rust helpers used by Box and Lox. Blood’s compiler
and the AnTT proofs each have their own results, which Box reports separately.

## Try the example

Use `bin/box` from the archive for your platform. Install the Blood version pinned by your release. For a build from this branch you can use [Blood 0.0.29](https://github.com/anomalyco/blood/releases/tag/v0.0.29). Put Box on `PATH`. Setup, site checks and AnTT use the first nonempty value of `BOX_BLOOD` and `BLOOD`, then fall back to `blood` on `PATH`. For VS Code set `box.blood` to an absolute path to override this choice. In the source tree, build with `cargo build --locked --release --manifest-path box/Cargo.toml` and use `box/target/release/box` with `box/tests/samples/pages` as the example.

```sh
box --version
box setup
box check example
box contracts example --json
box verdicts example
```

The example deliberately leaves three checks at runtime, so the check and verdict commands exit 1. In `pages.count`, three of four listed checks are proved. Blood keeps the addition on line 9. The precondition and postcondition are also checked at runtime. `pages.sheets` has no listed checks. This says nothing about the functions it calls.

## Prove a function and check it again

For this part use Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29, a local Docker engine that can run Linux amd64, and the [Vox AnTT archive](https://github.com/querygraph/vox/releases/download/v0.7.0/vox-antt-linux-amd64.tar.gz). Set `BOX_ANTT_ARCHIVE` to its absolute path if the checker image is not already loaded. The shared VS Code preview carries this archive. The standalone Box ZIP requires it separately.

Run from the extracted ZIP. In the source checkout set `examples=box-antt/examples` instead.

```sh
examples=antt/examples
out=$(mktemp -d)
box check "$examples/words" --json
box antt build "$examples/words" --only pair --out "$out/pair"
box antt verify "$examples/words" "$out/pair" --only pair
rox work "$out/pair/report.json"
```

Blood discharges both shift bounds in `words.pair`. AnTT also checks that unpacking the result recovers both arguments. Change `<< 32` to `<< 31` in a copy. The bounds still pass, but the postcondition fails at `a = 1, b = 0`. Replaying against changed files must fail. Save the new result in a fresh directory and compare the two `report.json` files with `rox compare`.

Try `box antt check "$examples/words" --only one_hot` for a shift whose count comes from the caller. The guard `n < 8` keeps the operation in range. Allowing `n <= 8` produces a counterexample at `n = 8`. Restore the guard and check again.

With Lox, FTLC 0.4.24, clang++ and libclang installed, name the two executables in `LOX` and `FTLC`. Check the same packing operation against C++.

```sh
box antt build "$examples/words" --only pair --out "$out/joint" \
  --spec "$examples/bridge/Spec.antt" --proof "$examples/bridge/Proof.antt" \
  --lox "$examples/bridge/under.cpp" --cpp-symbol FK::under
```

Read `antt/README.md` in the archive or [the companion guide](../box-antt/README.md) in the repository for the model, trust assumptions and replay options. The proof covers the named questions about extracted definitions. It makes no claim about memory use or either compiler’s generated machine code. A human review is independent of both checks.

## Using Linux Blood from an Intel Mac

Blood has no native Intel Mac archive. With a local x86-64 Docker engine, download `blood-0.0.29-linux-x86_64.tar.gz` (137 MB) from the [release](https://github.com/anomalyco/blood/releases/tag/v0.0.29). From the extracted Box archive or the `box` source directory, run the following. The archives of 0.0.25, 0.0.26 and 0.0.28 work the same.

```sh
bash dev/linux-blood.sh prepare "$HOME/Downloads/blood-0.0.29-linux-x86_64.tar.gz"
export BOX_BLOOD="$HOME/.local/share/rox/blood-0.0.29/box-blood"
box setup
```

The script verifies the archive digest and builds a local image. The prerequisite build downloads Debian and Clang, and the finished image takes about 1.3 GB in Docker. A second run keeps what is there, renews the launcher, and builds the image again if Docker no longer has it. A second argument names another directory. Every computer gets an image with another ID, so don’t copy `box-blood.image` to another one. Each compiler call runs without a network or a mounted project directory and receives a copy of the visible `.blood` files. Use this helper for self-contained packages. Packages with external dependencies or extra input files need their own environment. For VS Code, set `box.blood` to the absolute path of `box-blood`. Keep `box-blood.image` beside it.

## Review a change

1. Open the folder containing `package.blood` in a trusted VS Code workspace. The shared Rox extension includes Box. Run **Box → Check Setup**. If necessary, set `box.blood` to the absolute compiler path.
2. Save your edits and choose **Verify** over a function. Read the signature and each `requires` and `ensures`. **Approve this rule** records your decision about the contract. It cannot discharge an arithmetic check.
3. Choose **Box → Export Approved Rules…**. Save `box-approvals.json` beside the package or in a parent folder. Keep it under review with the project. A shared extension with **Import Approved Rules…** compares an earlier export against the verified code and lets you choose each matching rule.
4. Run `box contracts . --require-reviewed box-approvals.json --json` to check every stated contract without invoking Blood. Add `box check . --require-reviewed box-approvals.json --json` to check the saved package with the compiler as well.

The optional `--approved FILE` mode compares only the named contracts. It reports unrelated files as unchecked. The stricter `--require-reviewed FILE` needs a nonempty review and rejects missing, changed, deleted or unchecked entries. A matching digest covers the name, signature and clauses. Box ignores comments and normalizes spaces between tokens. Spaces inside string literals matter. If you used an earlier preview, review contracts containing strings once more.

Changes to the body or to definitions behind a named type can change behavior while the digest stays the same. Treat the export as reviewed source and control who can change it.

### Compare the declaration lists

`box contracts . --reconcile --json` checks the package with Blood and asks for its full function map, including private names. Box compares the map with the declarations it found in the package's own non-test files. A match needs one entry on each side with the same file and qualified name. A matching count alone is insufficient. This comparison checks the inventory. It gives no verdict on the body, the clauses or their coverage by a proof.

Read `reconciliation.complete` and `reconciliation.declarations`. Each row has a status and each discrepancy has a reason. A compiler-only name is `missing_from_box`. A source-only name is `missing_from_compiler`, or `unsupported` for a member with no separate map entry. Repeated keys are `ambiguous`. An unavailable compiler or unusable answer leaves the source rows `not_checked` and the compiler count null. The report records the compiler version, check identities, digest of the map and any lockfile digest on a successful read.

Source rows include each clause in order, with its kind, normalized text, one-based line, zero-based index and half-open byte range in the saved file. The map supplies names, so these clause details come from Box alone. Use `--require-reviewed FILE` with `--reconcile` to require both a complete inventory and a passing review.

## For agents and CI

| Command | What it gives |
| --- | --- |
| `box functions FILE` | `box-functions-1` with function positions. Pass `--visible` and a JSON map from absolute paths to buffer text on standard input to scan unsaved text. |
| `box contracts [FOLDER] --json` | `box-contracts-1` with `proof: false`, source digests and all function names. A stated `promise` contains a digest, signature and clauses. A function without one has `null`. |
| `box contracts [FOLDER] --reconcile --json` | The same review plus a [comparison with Blood's function map](#compare-the-declaration-lists) in `reconciliation`. |
| `box check [FOLDER] --json` | `box-check-1` with source hashes, compiler identity, portable verdicts, contract and review data, and per-function `checks.proved` and `checks.remaining`. Two zeroes mean no listed checks. `null` means no count. |
| `box check [FOLDER] --sites` | The same JSON with an ordered `compiler_sites` inventory on each function. Uses the same compiler answers. |
| `box verdicts [FOLDER]` | `verdicts-1` for `rox work` or `rox compare`. A proved question is about the listed checks only. |
| `box antt check FOLDER --only NAME --json` | `box-antt-1` with named claims and a `verdicts-1` projection under the distinct tool name `box-antt`. Use `build` to keep evidence and `verify` to replay it. |
| `box claims REQUEST.json --out DIR` | For Rat. `engine-claims-1` in `DIR/result.json`, and one `engine-run-1` line on standard output, with an answer of its own for each claim of the request: Blood's listed checks, safety, the postcondition, or equality with a companion or a C++ function. The request supplies Lox's model, so Box starts no Lox. The kind `postcondition-if-returns` asks only about the calls that return: a trap doesn't refute it, and a proof says nothing about traps or an end. |
| `box report [FOLDER]` | A registry report with API, test results, contracts and static checks. **Runs package code** with the native and VM test engines. Only run this on trusted code or in an isolated environment. |

For `box check` and `box verdicts` a function can be `partial`, `open` or `unknown`. For example, a function with all listed sites proved remains `partial`. Generic functions, methods and other functions skipped by Blood are `unknown`. See the [tested versions](#take-a-new-version-of-blood) for the compiler and companion.

For `check` and `verdicts`, exit 0 means the prover read all functions and discharged every listed check, with the requested reviews satisfied. Exit 1 means an open check, skipped function, rejected package or failing review. Exit 2 means no usable answer. Read the structured report even on failure. `contracts` exits 0 or 1 according to the requested review, or 2 on an input error. Only `--reconcile` invokes Blood for this command. An incomplete or unavailable comparison also exits 2, even when the review passes.

For `claims`, exit 0 means that every claim is proved. Exit 1 means that each has an answer and at least one is open or refuted. Exit 2 means that an answer is missing or that a replay differs from what was saved. A claim about code that Box or Blood can't read is `unknown` beside the answers of the others. If a tool fails, there is no folder. No listed check at all counts as a missing answer.

### Read compiler sites

With `--sites`, `compiler_sites.status` is `listed` when the prover supplied a usable list for the function. Each entry of `items` has its zero-based index, Blood's file, line, column (`col`), operation (`what`) and reported `proved` flag. Box keeps `fn_name`, `located` and `looped` when supplied. The site status is `proved` or `retained`. A retained site's `stop` indexes the corresponding reason in the portable function's `why` list.

An empty list means Blood listed the function with no sites. A missing function is `not_listed`, and a failed or unavailable profile is `not_checked`. Both have null `items` and a reason. An unrecognized operation makes the inventory `unsupported`. In that case the reported flags are visible, every site status stays `unknown` and the function has no counts. The `needs` list gives service requirements written on the function. The prover may omit a function without specifying the cause.

Count these as compiler sites only. Box AnTT's safety question, the result clauses and any caller obligations have different scopes.

## Reproduce the checks

```sh
cd box
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
BOX_BLOOD=/absolute/path/to/blood cargo test --locked --test all live_blood -- --ignored --exact --nocapture
```

The ordinary tests use saved compiler answers and need no Blood installation. The last command runs the real compiler, 0.0.25, 0.0.26, 0.0.28 or 0.0.29, on temporary copies of the nine samples. It also runs the passing `pages` tests on both engines and checks that the failing `wrong` tests prevent a registry report. Review generated fixture changes before accepting them.

## Take a new version of Blood

Blood has a new version almost every day, and Box reads only the versions that it was tried with: 0.0.24, 0.0.25, 0.0.26, 0.0.28 and 0.0.29 for the compiler's own checks, and the last four for `box antt`. [dev/blood-upgrade.sh](dev/blood-upgrade.sh) holds the steps of taking in the next one, in the order of its first lines:

```sh
cd box
bash dev/blood-upgrade.sh fetch 0.0.29                  # the release's archive, checked against its SHA256SUMS.txt
BOX_BLOOD=/absolute/path/to/blood bash dev/blood-upgrade.sh answers 0.0.29
bash dev/blood-upgrade.sh library /path/to/old/blood /path/to/new/blood
bash dev/blood-upgrade.sh places 0.0.28                 # where the code and the documents name a version
```

`fetch` is the only step that uses a network. `answers` records what the new Blood says about the samples and tells where an answer has other fields than before. With 0.0.29 the [saved maps](tests/samples/map-0.0.29.txt) retain two of the 9,163 library signatures. The package signatures and compiler profiles match 0.0.28 on all five recorded samples. The library comparison found 12,948 unchanged function texts, 476 changes, 35 removals and 287 additions. Run the tests above and those of [the companion](../box-antt/README.md) for each version retained.

Box is distributed under Apache-2.0. The `pages` example carries its own MIT license. The compiler is a separate project and is absent from these archives.
