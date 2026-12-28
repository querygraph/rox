# Box 0.1.0 release checklist

Box connects Blood to Rox. Use the [walkthrough](README.md) to try the CLI and the editor on the same package. The shared extension keeps the ID `querygraph.rox`. A standalone Box installation is optional for people using VS Code.

## What a passing check means

Blood reports specific arithmetic and bounds checks. In `box check` the strongest verdict for a function is `partial`. A skipped body remains `unknown`. A human approval records a decision about a signature and its clauses. Even a fully reviewed contract still needs its runtime checks.

`box antt` checks a separate model of a selected definition. Confirm that a failed C++ agreement can leave the independent Blood questions proved. A compiler site report must never substitute for `box-antt` evidence. An unsigned local preview is for testing only.

On the `pages` example, check that the file shows three of six listed checks proved. The warning on line 9 should identify the addition in `pages.count`. After approving and exporting its contract, a stricter precondition must fail `box contracts . --require-reviewed approved.json --json`. A source edit must clear old results in the editor.

## Test the candidate

Run the commands in [Reproduce the checks](README.md#reproduce-the-checks). Also run the editor tests from the repository root, with Node 24 or later and the appropriate platform VSIX.

```sh
(cd editors && npm ci)
editors/node_modules/.bin/tsc -p editors
BOX_PROGRAM="$PWD/box/target/release/box" node --test --test-concurrency=1 editors/box/test/*.test.ts
BOX_BLOOD=/absolute/path/to/blood node box/tests/continuous.ts box/target/release/box rox/target/release/rox
BOX_BLOOD=/absolute/path/to/blood node editors/box/test/proofs.ts box/target/release/box rox/target/release/rox
BOX_LIVE_BLOOD=/absolute/path/to/blood node editors/vscode/test/installed/try.ts "$VSIX"
BOX_BLOOD=/absolute/path/to/blood ROX_TEST_JOINT=1 node editors/vscode/test/installed/try.ts "$VSIX"
```

The proof test requires the [companion prerequisites](../box-antt/README.md), `LUX`, `FTLC`, clang++ and libclang. It compares both report types, breaks and repairs the Blood and C++ examples separately, and checks replay against stale input. Run the live and bridge tests in that guide as well. Test the installed binary with the examples extracted from the same archive by passing the absolute path to `antt/examples` as the third argument to `proofs.ts`.

The continuous proving test adds a rounding step to a temporary copy of `pages.count`. It checks that `rox compare` catches the lost guarantee about the listed sites and recognizes its recovery after restoring the original body. The whole function stays `partial`.

The installation test uses a disposable profile. With `BOX_LIVE_BLOOD` set, it verifies a Blood package, exports a reviewed contract, checks the export in a relocated package and rejects a stronger precondition. It cancels the import picker and confirms that a comparison cannot grant approval. After local approval it reopens the editor with the same profile to verify persistence. A separate pass checks activation beside an extension with the standalone Vox ID. The driver edits temporary files only.

Run the assembled extension's shared-core and adapter suites as well. Include a dirty sibling file, an unsupported compiler, an interrupted run and a failed test. Confirm that a rejected package, an unavailable tool and a successful proof of a listed check stay distinguishable.

## Assemble the CLI archives

From a checkout and again from the unpacked source archive, run [the release builder](build-release.sh) with a new output directory. Use the same Rust toolchain, SDK and targets for both. Compare the results with `cmp`. The builder uses a temporary workspace so moving the local `box-antt` dependency does not change the compiled program. Cargo may warn that it ignores the two package profiles. The workspace itself enables the same overflow checks.

```sh
bash box/build-release.sh "$PWD/box-programs" \
  x86_64-apple-darwin aarch64-apple-darwin x86_64-unknown-linux-musl
```

Use the resulting `box-programs/TARGET/box` for each matching VSIX. A host with a single target can give just that target to the script.

Use only the candidate VSIX files you built and verified. The packaging script executes the program for the local platform. It checks the Box version, processor architecture and the binary digest recorded in each extension's `contents.json`.

```sh
BOX_OUT="$PWD/_build/continuous/box" node box/package.ts _build/continuous/rox-*.vsix
(cd _build/continuous/box && shasum -a 256 -c SHA256SUMS)
```

Each archive contains that same `bin/box`, the licenses and notices, the walkthrough, the optional x86-64 Linux helper, `pages` and the Blood and C++ proof examples. Install [Blood](https://github.com/anomalyco/blood/releases/tag/v0.0.25) separately. Keep the compiler archives and package caches outside the distribution.

## Compatibility

An approval now preserves spaces inside a string in the signature or a clause. Earlier local builds could treat two different strings as the same. Box requires a fresh decision for contracts containing strings, including the version with a single space. The regression test checks both directions and a raw string containing clause keywords. The registry report keeps the registry's own formatting. Use `box contracts` for review digests.

## Before publishing

- Land the reviewed Grotto revisions and replace local adapter and program pins with publicly retrievable commits and assets. Rebuild from a clean checkout.
- Check `box-antt/Cargo.toml`, the Box and companion locks, and all three Lux dependencies against the same Rats Git revision. Both lockfiles for Box must contain layout and script. Lux also needs flow. The current integration uses `4241c794a7a47012ce1758cffeaae2c4f7714269`. Run `make check` from that checkout and the [locked word generator test](../box-antt/README.md#test-the-checker) in Box. Keep the shared checker and Rat packages in Rats. There is no crates.io release.
- Repeat the install, proof and review cycle on each advertised platform. Record the CPU, compiler version and any emulation. Cross-compilation alone establishes the executable format.
- Inspect the contents, checksums, notices and corresponding sources for the included tools. Native Lux and its adapter use Apache-2.0. Include Lux’s license and notice alongside the FTLC and Rats notices. Keep a record of the exact adapters and compilers.
- Confirm the release version and get the maintainer's approval before pushing Box to main, tagging, publishing a release or listing the extension.
