# One Rox extension

For the four lessons, see [the extension guide](EXTENSION.md) and
[Install the four toolchains](../../INSTALL.md). The [0.3.0 build and
test instructions](RELEASE.md) use the TypeScript sources in this
checkout. Only the supplied C++ example and its shift edit are in scope.

## Earlier integration tests

The notes below record earlier private packages. To reproduce the last
of those packages, use the corresponding source at `807a23f` and the
saved inputs. Do not use its machine-specific setup for 0.3.0.

The shared preview uses `querygraph.rox`. It brings together Rox for Rust, Vox for OxCaml, Box for Blood, Lox for C++ and Rat’s Packages view. Install the VSIX for your platform in a clean profile. An existing standalone adapter can take precedence. Run **Rox → Continuous Proving…** from a trusted folder. The actions follow the active file.

## Learn in VS Code

**Private build 10, Intel Mac.** Open an empty local folder in a clean
profile. Install the VSIX, trust only the folder you prepared, then run
**Rox → Check Lesson Setup**. This command checks the local tools without
installing anything. Choose a language, or run **Rox → Open Lessons…**
to open a [VS Code walkthrough](https://code.visualstudio.com/api/ux-guidelines/walkthroughs).
**Rox → Show Four Examples** arranges four disposable source copies in
a grid. Use a separate window for that view.

Each of the [four projects](../../examples/lessons/) has one claim.
Choose **Read the question** and follow the first link. Continue
with the buttons beside the source. A [walkthrough step](https://github.com/microsoft/vscode-docs/blob/main/api/references/contribution-points.md#contributeswalkthroughs)
listens for the success of its own action. Seeing the counterexample
earns one of those ticks. A lesson never approves a statement.

The editor works with a draft in a temporary directory. An edit clears
the displayed result and cancels any pending check. An unexpected edit
is left alone. The program that can run under `rustc` is restricted by
digest to the exact built-in Rust example. The other counterexamples
come from Vox's model and the two AnTT kernels used by Box. In the
Blood lesson, try `reserved` after replay to see the third outcome,
an unsupported definition.

The lesson setup expects an existing Rattle image and local Docker,
an installed Rust compiler, the 5.4.0+ox switch in the default opam
root, the local Blood 0.0.25 image named by the packaged launcher,
and Intel LLVM in `/usr/local/opt/llvm`. The lesson supplies the paths
to Rat and the four tools for each check. Other projects still use
the machine's engine configuration. This build includes no Blood
image. Its launcher can only use the corresponding prepared image.

The small OCaml grammar is for these examples. Box supplied the
Blood grammar, language configuration and ring example in `48e33f2`
under Apache-2.0. The older stand-alone Blood commands work on a
saved project. The lesson checks an unsaved snapshot.

### Rebuild the private lesson package

[build-lessons.ts](build-lessons.ts) starts with the exact ninth
VSIX. Its digest is checked before extraction. Point `TOOLS` at an
isolated folder containing the following inputs. Keep `OUTPUT` new.

| File | Intel build input |
| --- | --- |
| `rox` and `ftlc-project` | This revision, `cargo build --manifest-path rox/Cargo.toml --release --locked --bin rox --example ftlc-project` |
| `rat` | Rat `c800fa4`, `cargo build --release --locked --bin rat` |
| `vox` | Vox `31b8f1a`, OxCaml 5.4.0+ox, Dune release profile, unsigned executable with debug information stripped |
| `box-blood` and `box-blood.image` | The prepared Blood 0.0.25 launcher from Box `217f3d8` and its local image ID |

Use a path-remapped Rust build. For the Intel tool builds use Rust
1.100.1, one code generation unit and an isolated target folder.
For Vox use the [release Dune command](../../rox/tests/unirox/README.md#oxcaml-on-linux-x86-64).
Two compiler-library defaults embed the opam prefix. Packaging uses
the same generic `/opt/oxcaml` prefix as build 9. The commands use the
existing source checkouts, tools and project dependencies.

```sh
node --no-warnings --test --test-concurrency=1 editors/continuous/test/lessons.test.ts
node --no-warnings editors/continuous/build-lessons.ts "$NINTH" "$TOOLS" "$OUTPUT"
ROX_TEST_LESSONS=1 node --no-warnings editors/vscode/test/installed/try.ts \
  "$OUTPUT/rox-0.3.0-unirox.10-darwin-x64.vsix"
```

The last command runs all four checks with the installed extension.
It also checks that the edited document is dirty, the disk copy is
unchanged and the diagnostic goes away on repair. For the manual
check return to the Welcome tab after replay. All six steps of
that language should be checked. Check each language separately.

## Follow a claim

**Current C++ limit.** The steps below describe prior test runs.
Use only the reviewed [packing example](../../UNIROX.md#unirox)
with Lox `9555ea1`. Wait for the replacement translator and a fresh
proof before relying on other C++ examples. This includes standalone
Lox commands in earlier private builds.

1. In a C++ file choose **Lox → Open Example** and verify `limit`. Inspect the proposed rule, approve it and replay the proof. Change `return 100u;` to `return 99u;`. Verify without saving. The counterexample uses `101`. The file on disk should be unchanged.
2. Restore the example. Change the rule as well as the body. A fresh proof can succeed and still require review. Open the generated AnTT before making a new decision.
3. With Blood 0.0.25 available, run **Box → Try the Blood and C++ Proof**. The two AnTT kernels check the safety of the Blood expression, its postcondition and the equality with the C++ model. [The Box walkthrough](../box/README.md) explains how to edit, inspect and replay it.
4. Use **Rox → Review Open Claims from a Report** or `rox work FILE`. Compare two reports of the same kind with `rox compare BASE NOW`. A report describes one check. A reviewer decides whether to accept the rule. A replay checks the evidence again.

Rat’s archived function views currently cover Rust and OxCaml. For Blood and C++, save local reports. Checking a Rattle package or a Rats library does not certify the application that uses it.

## UniRox project commands

The integration branch adds [project checks, review and replay](../../UNIROX.md#project-commands-on-the-integration-branch).
They require a Rat that understands `rat claims`. Set the machine setting
`rox.ratExecutable` to its absolute path when the bundled Rat lacks these
commands. This is independent of the existing **Box → Try the Blood and
C++ Proof** action.

[Prakalp Choubey](https://x.com/ChoubeyPrakalp) asked whether reviewers
can compare two `ensures` clauses side by side. See [Review a statement](../../UNIROX.md#review-a-statement)
for both the statement diff and **Compare File with Project Approval…**.

Private Intel Mac client builds 1 through 9 use the preview.5 assembly
recipe and its Grotto core, bundled Rat and Vox, with Box `47a0d58` and
Lox `9555ea1` plus the [Intel FTLC change](lox-intel.patch). The adapter
tests used that same core in isolated checkouts. Blood 0.0.25 was external.
The [language test](host.ts) uses the real compilers and both AnTT kernels.

| Local build | Rox | Checks on Intel macOS |
| --- | --- | --- |
| `0.3.0-unirox.1` | `ee08895` | Two editor sessions per project on controlled records, live Blood review, standalone Vox coexistence and the live language test |
| `0.3.0-unirox.2` | `63a4f97` | The same cases with file selection, a retained approval and CLI replay of unsaved buffers |
| `0.3.0-unirox.3` | `c1eeeb9` | All ten sessions passed again, including live Blood and C++ actions. The packaged CLI listed claims offline and refused the older Rat with setup guidance. |
| `0.3.0-unirox.4` | Adapter from `f280ed0`, CLI from `c1eeeb9` | Both live mixed sessions passed with Rat `7595b3d`. Rust and OxCaml passed with Rat `929d1dc`. OxCaml required a rerun after the first editor replay returned no report. |
| `0.3.0-unirox.5` | `53ce526` | Eight controlled and eight live project sessions and the separate language actions passed. The mixed, Rust and OxCaml projects used Rat `929d1dc`. Conditional Blood used Rat `46e67c4` and Box `9be2792`. |
| `0.3.0-unirox.6` | Adapter from `e317f83`, CLI from `53ce526` | Eight controlled sessions passed, including local and exported statement comparisons, a weaker proved clause, a refutation and the repaired project on reopening. |
| `0.3.0-unirox.7` | `c2b9605` | Eight controlled sessions passed. The editor withheld an unsupported C++ source with the same function name. The private adapters hold standalone Lox verification and limit the direct Box bridge to the reviewed packing example. |
| `0.3.0-unirox.8` | Adapter from `67a9165`, CLI from `c2b9605` | Eight controlled sessions passed. Six live sessions passed across the mixed, Rust and OxCaml projects. Both kernels checked the edited proof after reopening. The separate Vox, Blood and bridge tests passed with standalone C++ withheld. |
| `0.3.0-unirox.9` | Adapter from `473f15b`, CLI from `c2b9605` | A delayed folder notification canceled the first live precondition check in build 8. This build checks the saved file and parent folders separately from the unsaved text. Eight controlled sessions passed across all four projects. Live conditional Blood, Rust and OxCaml passed first and reopened sessions. |
| `0.3.0-unirox.10` | `807a23f`, Rat `c800fa4` and Vox `31b8f1a` | All four installed lessons and all 24 native walkthrough steps passed. The price list edit passed both kernels. The editor showed the changed review and the CLI rejected it against the original export. |

Assembling build 10 twice from the same source and native inputs
gave SHA-256 `31afe9fcf60b1b2cc36a2361d5b0d9b722b2e2ece08667a9a65896a0e514bfc9`.
It keeps build 9's Box and Lox pins and uses the corrected local
Blood 0.0.25 launcher. The [expanded guide](../../GUIDE.md#four-lessons-in-vs-code)
shows the installed lessons and the [review exercise](../../GUIDE.md#look-at-both-versions).

Reassembling builds 2 through 9 from the saved adapter sources and native
programs reproduced their exact bytes. The SHA-256 of the ninth package is
`2e44bfc382615487834ed7ee58856659f307ceb26cacffb4112b891c02434654`.
In build 9, a second clean profile also passed the conditional Blood
checks. The separate Blood review and Vox coexistence tests passed.
The direct Box bridge test passed in a fresh profile after the
restart on 29 December. Build 9 kept standalone C++ verification
on hold and limited the bridge to the reviewed `FK::under` example.
The [postage project](../../rox/tests/unirox/vox) also passed in a fresh
profile with external Rat `c800fa4` and Vox `31b8f1a`. Changing `< 5000`
to `< 5001` without saving invalidated replay. VS Code and CLI replay
agreed on the model counterexample, a fee of 499 at 5000. The repaired
proof replayed when the project reopened.

The installation tests do not publish an extension or install it into
the developer's normal profile.

For an installed client test, run this from the repository root with
the editor dependencies installed. The test uses the installed Rox and
an external test double for Rat.

```sh
ROX_TEST_VSIX=/absolute/path/to/rox.vsix ROX_TEST_EDITOR=1 \
  cargo test --manifest-path rox/Cargo.toml --locked --test unirox
```

For a live test use the same Rat and tools as the
[headless joint test](../../rox/tests/unirox/README.md#live-joint-test).
Leave `ROX_TEST_RAT` and `ROX_TEST_CASE` unset. Supply `ROX_LIVE_RAT` only
when testing an external Rat. Set `LOX_TARGET=x86_64-linux` on Intel macOS
with the Linux FTLC runner. Use the same `RAT_ENGINES` as the CLI.
For quoted headers use the [Intel project launcher](../../rox/tests/unirox/README.md#headers-on-intel-macos).

```sh
ROX_TEST_PROJECT="$PWD/box-antt/examples" ROX_LIVE_RAT=/absolute/path/to/rat \
  node editors/vscode/test/installed/try.ts /absolute/path/to/rox.vsix
```

The mixed test installs into a fresh profile, copies the project, selects two
claims, selects by file and returns to all four. It approves the equality, exports the decision,
edits C++ without saving, checks the counterexample and repairs it. The
CLI reads the export and replays both snapshots. In the current driver,
a second editor session compares an incomplete, unsaved theorem to the
file at approval. It renames a bound variable in `proof_pair`, proves the
edited version and follows **Compare bridge/Proof.antt** from the approved
statement. It then restores the original, replays and removes the decision.

The client test runs three more projects in separate profiles. To test Rust and OxCaml
live, repeat the Node command with `ROX_TEST_PROJECT` set first to
`$PWD/rox/tests/unirox/rust` and then to `$PWD/rox/tests/unirox/vox`.
The editor must distinguish a possible panic from a safety failure and
identify the Vox model as the source of the postage counterexample.

For the conditional Blood example use a matching CLI and adapter plus
the [separate engine configuration](../../rox/tests/unirox/README.md#conditional-blood-claims).
Set `ROX_TEST_PROJECT="$PWD/rox/tests/unirox/conditional"`. The editor
adds `requires n < 100` without changing `ensures`. Both statement
comparisons must show the new assumption, and CLI replay with
`--require-reviewed` must reject the old approval. Then the test
restores the original inputs and weakens `r > n` to `r >= n`.
It reads both panes of the local and exported statement diffs and
verifies that the Working File pane is the open document.
At `n = 9` the diagnostic for the refuted clause must
attribute the computed result to Box. The second session replays the
repair and removes the restored approval. To reproduce the original
three-project test with the older private builds, use the driver and
client tests at `c3e9032`.

## Native tools

The shared preview uses [Rats `bead6216`](https://github.com/querygraph/rats/commit/bead62163c22005f31724050fd0a373268ab8383) from Cargo Git. Box and Lox use `rats-layout` for shift decisions and `rats-script` for complete proof counts. Lox also uses `rats-flow`. Both consumers match theorem names and check both kernel summaries. The [Box replay test](../../box-antt/tests/rats.rs) uses the locked Git sources in a temporary Rat project. Maintain the shared Rust, proof library and checker in Rats.

Lox requires clang++, libclang, [FTLC 0.4.24](https://github.com/rysana-os/ftlc/releases/tag/0.4.24) and the same portable Vox AnTT image used by Box. Use the machine settings `lox.clang` and `lox.libclang` for the absolute paths to the compiler and library directory. `lox.executable` and `lox.ftlc` override the installed tools. Box also honors `box.blood`. No workspace needs to specify an executable.

| Platform | FTLC in this preview | Limits |
| --- | --- | --- |
| Apple silicon | `ftlc-a64-macos` | Upstream calls this experimental. The Intel Vox executable requires Rosetta 2. |
| Intel macOS | [Local Docker runner](ftlc-intel.sh) with `ftlc-x64-linux` | One translation unit with quoted includes below its folder. No system headers or project linking. |
| Linux x86-64 | `ftlc-x64-linux` | Lox needs glibc and a loadable libclang. |

The Intel runner passes a copy of the source to FTLC. It verifies the compiler digest and checker layer and uses no host mounts. The Linux compiler emits an ELF object with a `.ftlc.tu` section. The Apple silicon compiler emits a framed unit. Both readers check the source bytes and compiler settings.

## Reproduce the integration checks

[prepare-lox.sh](prepare-lox.sh) reads Lox `52a95961464d77c8dc7439a918c7dda8d1e00376` from an existing checkout and verifies all three dependency locks. It writes a **new** directory and applies only the required platform changes. The installed build looks for FTLC next to Lox. Package Lox’s Apache-2.0 license and editor notice with the native CLI. Include the separate FTLC and Rats notices. Use a matching host or cross toolchain when compiling the result.

```sh
work=$(mktemp -d)
bash editors/continuous/prepare-lox.sh "$LOX_REPOSITORY" "$PLATFORM" "$work/lox"
RUSTFLAGS="--remap-path-prefix=$HOME=/home/build --remap-path-prefix=$work=/build" \
  cargo +stable build --locked --release --target-dir "$work/target" --manifest-path "$work/lox/Cargo.toml" --bin lox
```

Use `darwin-arm64`, `darwin-x64` or `linux-x64` for `PLATFORM`. The shared editor build uses one Grotto core with multi-suffix file matching and whole-file requests. Its exact local commits, program hashes, FTLC assets and packaging recipe travel with the private test build. Upstream publication and public asset pins remain release work.

## Rebuild the Intel VSIX

The standalone `editors/vscode/build.ts` packages Rox for Rust. Grotto assembles the combined extension. Set `PREVIEW` to the private 0.3.0-preview.5 directory containing `recipe/`, the reference VSIX and `SHA256SUMS`. These inputs include the other tools and their adapter snapshots. They stay outside Git.

For the Intel build above, use `PLATFORM=darwin-x64` on an Intel Mac. The reference build used the rustup toolchain `stable-x86_64-apple-darwin` at Rust 1.100.1 with `rust-src` installed. Check `rustc +stable --version` and `rustup component list --toolchain stable --installed`. The named 1.100.1 toolchain without `rust-src` embedded different standard library paths and produced a different binary.

Run these commands in the same shell as the Lox build. The recipe checks its inputs and reconstructs the reference package in a temporary directory. The second assembly uses the newly compiled Lox. Both comparisons must pass.

```sh
TMPDIR="$work" bash "$PREVIEW/recipe/rebuild.sh"
cd "$work"/rox-rebuild.*
cmp "$work/target/release/lox" target/x86_64-apple-darwin/release/lox
cp "$work/target/release/lox" target/x86_64-apple-darwin/release/lox
mv packages reference
node --no-warnings trial.ts darwin-x64
VSIX="$PWD/packages/rox-0.3.0-preview.5-darwin-x64.vsix"
cmp "$VSIX" "$PREVIEW/$(basename "$VSIX")"
```

With Docker running and LLVM available, verify the packaged tools against Lox’s live edit and repair test. Set `CLANGXX` and `LIBCLANG_PATH` first if needed.

```sh
unzip -q "$VSIX" -d "$work/installed"
tools="$work/installed/extension"
LOX_ANTT_IMAGE="$tools/vox/tool/vox-antt-linux-amd64.tar.gz" \
  make -C "$work/lox" lox-interop FTLC="$tools/lox/tool/bin/ftlc" ROX="$tools/rox/tool/bin/rox"
```

The test uses a relative `--out` directory. The Intel compiler runner requires an absolute object path. Both `lox-assessment-1` and `verdicts-1` must show a lost verdict and rule after the bad edit, then no losses after repair. The two kernels check the selected C++ model against its rule. Other functions in the translation unit may remain unchecked.

## Test the installed extension

From the repository root, with the matching combined VSIX, Node, TypeScript, a local Docker engine and a trusted Blood executable, run the two installed tests separately. They use disposable profiles. The joint run needs the real compilers and both kernels.

```sh
(cd editors && npm ci)
export BOX_BLOOD=/absolute/path/to/blood
# Set these if LLVM is outside the default search paths.
export CLANGXX=/absolute/path/to/clang++
export LIBCLANG_PATH=/absolute/path/to/llvm/lib
BOX_LIVE_BLOOD="$BOX_BLOOD" node editors/vscode/test/installed/try.ts "$VSIX"
ROX_TEST_CPP_HOLD=1 ROX_TEST_JOINT=1 node editors/vscode/test/installed/try.ts "$VSIX"
```

Set `ROX_TEST_CPP_HOLD=1` for private builds 7 through 9. The test expects
an unknown result without an approval digest for standalone C++. The
reviewed `FK::under` example still runs through Box. Omit the variable
for earlier builds that predate the C++ restriction.

[host.ts](host.ts) exercises live C++ and Blood actions, including the out-of-range count in `words.one_hot` and replay after restoring its guard. [proofs.ts](../box/test/proofs.ts) runs the same edit and repair cycle directly with Box and Rox. See [the release checklist](../../box/RELEASE.md) for CLI tests and release gates.
