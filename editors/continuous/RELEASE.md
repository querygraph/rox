# Build and test the four-language extension

For installation as a user, read [Install the four toolchains](../../INSTALL.md).
This page covers assembling a VSIX and testing it in a disposable VS Code profile.
The assembly step uses local files only. It never runs a prover or downloads a tool.
The check of a lesson does run the tools.

## Inputs

Use the exact revisions and SHA-256 sums recorded with the candidate.
To reproduce an existing VSIX, follow the README at the root of the
source archive. It builds from the included `editor` directory. The
`editor` field in `sources.json` identifies the editor code. The
installation chapter and the guide can have a later revision, recorded
in `installation.commit`. The local setup command opens the copy of
`INSTALL.md` inside the VSIX.

For a new build start from a clean Rox checkout. Install the development
dependencies from `editors/package-lock.json` with `npm ci` in `editors`.
Run the commands below from the root of the checkout with Node.js 24
or later.

* `PARTS` contains `grotto/editors/core` and `grotto/editors/rat` from the
  Grotto editor revision, and `vox/editors/vscode` and `vox/aurox` from
  the Vox **editor** revision. Preserve the files referenced by links inside
  the Vox tree. Rox's own editor, the Box adapter, the walkthroughs,
  the examples and the two grammars come from this checkout.
* Use one `INPUTS` directory per target. It contains `revisions.json`,
  `SHA256SUMS` and `assets/`. The sums cover **every file** below `assets/`.
  Each line has a lower-case SHA-256 digest, two spaces and a path relative
  to `assets/`, with no leading `./`. Check them against the independently
  saved input records before building. Generating a list of checksums from
  an unknown directory does not establish where it came from.
* In `revisions.json`, record the full Git commits of `rox`, `rat`, `box`,
  `lox` and `vox` for the programs, `bloodLauncher` for the Intel installer,
  `loxNotice` for the C++ licence notice,
  `rats` for the shared Rust code, `core` and `voxEditor` for the two editor
  sources, `grottoProver` for the Grotto revision used by Rox and Rat,
  and `boxVerdicts` for the separate Grotto revision used by Box.
* Each program lives at `assets/NAME/tool/bin/NAME`. Put its licence and
  notices at `assets/NAME/LICENSE.txt` and `assets/NAME/NOTICE.txt`. Include
  the top-level licence and notice, Rust dependency notices for the target,
  both Rats notices, FTLC's two licences, Grotto's licence, Rat's font
  licence and Vox's third-party notices. The `required` array in
  [build-release.ts](build-release.ts) defines the complete list of paths.
  The Lox executable and the reports use `74461b2`. Take only
  `editors/NOTICE` from Lox `a792472` for the additional FTLC credits.
* Supply the same Vox AnTT archive on all platforms. Use the Linux x86-64
  FTLC 0.4.24 executable on Linux and Intel Mac. The Mac needs the two
  launchers as well. On Apple silicon use native FTLC and the
  `aarch64-macos` target in the C++ project. The Linux target in the
  Rust project is independent of this setting.
* For Rox 0.3.0 use Vox 0.8.0 at
  `2764bf1184feff8009baf157c495fb19fb859515` and its notices.
  Check this revision against the source archive. Earlier builds can
  prove a statement about the wrong value when a library selects
  functions with `[@@@vox.only]` and defines a name twice. Repeat any
  affected checks. The example in `tools/vox/vox/command/test/shadowed.t`
  in the source archive should refuse `Shop.limit` and `Shop.Inner.limit`
  and accept `Shop.fresh`.
* A standalone Vox build can report the same version but lack
  `vox claims`. The builder checks the commit stamp and the three
  protocol strings in the OCaml executable. On each target,
  setup runs `vox claims --help=plain` and `rat claims --help` and checks
  that each describes the requested command. Neither check runs a prover.

Build Rust executables with `cargo build --release --locked` for the
selected target and remap source paths. For Intel Mac include
`--example ftlc-project --bin rox` on the Rox build. Keep a real Git
checkout for Lox. Its build script reads the commit and checks the inputs
for changes. The compiler search in Lox also captures the build directory.
For the packaged binary, make its first fallback the current directory
instead. Run the following from the Rox checkout, with `BUILD` set to a
new absolute directory and `LOX` to the clean Lox checkout.

```sh
mkdir -p "$BUILD"
rustc --edition=2021 editors/continuous/compiler-default.rs -o "$BUILD/compiler-default"
RUSTC_WORKSPACE_WRAPPER="$BUILD/compiler-default" \
  cargo build --manifest-path "$LOX/Cargo.toml" --release --locked --bin lox
```

The wrapper sets `CARGO_MANIFEST_DIR` only for the Rust compiler invocation
for the Lox executable. The build script and its Git check keep the original
directory. The C++ lesson supplies FTLC explicitly. Verify the full Lox
commit in an actual assessment.

## Assemble

Set `PLATFORM` to `darwin-x64`, `darwin-arm64` or `linux-x64`. Use a fresh
output directory for each run. For a documentation update, keep the
editor revision only after checking that all editor sources, tools and
examples match. Compare both VSIXs file by file. Only
`extension/INSTALL.md` should differ for a change to this chapter.

```sh
node editors/continuous/build-release.ts "$PLATFORM" "$PARTS" "$INPUTS" \
  "${EDITOR_COMMIT:-$(git rev-parse HEAD)}" "$OUTPUT"
(cd "$OUTPUT" && shasum -a 256 -c *.vsix.sha256 && unzip -tqq *.vsix)
```

The builder compiles a single host with the shared editor core, checks
relative imports, CPU types, input digests and the installation chapter,
then writes the VSIX, its SHA-256 sum and a per-file inventory. Inside
the VSIX, `contents.json` lists the tools and `rox/sources.json` records
the program and editor revisions and the staged TypeScript source hashes.
Build again from the same inputs in a second directory and compare the two
VSIX files byte for byte.

## Package the four example projects

Run the following from the same checkout. The ZIP contains the editor’s
source files, installation chapter, instructions, licence and notice.
The default C++ project targets Linux x86-64. The ZIP includes the
Apple silicon manifest next to the projects. On that platform, copy
`cpp-apple-silicon.toml` over `cpp/rox.toml` before using the project.

```sh
node editors/continuous/build-examples.ts "$OUTPUT"
(cd "$OUTPUT" && shasum -a 256 -c *-examples.zip.sha256 && unzip -tqq *-examples.zip)
```

Compare all four extracted projects with `extension/lessons/examples`
from each VSIX after choosing the matching C++ manifest. Try the terminal
exercise from the extracted README in a separate folder.

## Test the installed editor

On the target computer, complete the [installation steps](../../INSTALL.md).
Set `VSIX` to the absolute path of the file just built. Close any unrelated
test instance first. These commands install the VSIX in a new profile and
open an empty temporary project. They leave the normal profile alone.

```sh
ROX_TEST_LESSONS=setup node editors/vscode/test/installed/try.ts "$VSIX"
ROX_TEST_LESSONS=1 node editors/vscode/test/installed/try.ts "$VSIX"
```

The first invocation checks activation, the platform, CLI and editor
versions, the installation headings, the C++ target and the presence of
the tools for all four lessons. The second also runs each original proof,
unsaved edit, counterexample, repair and replay. It checks that the disk
copy stays intact, the diagnostic clears and the Blood example `reserved`
stays open. Save the receipt printed at the end. A setup pass by itself
does not qualify a platform.

For a machine without TypeScript, compile the driver once on the build
host. Copy `try.ts`, `lessons.js` and `test/installed-lessons.js` preserving
their directory layout.

```sh
editors/node_modules/.bin/tsc -p editors/continuous --outDir "$DRIVER"
cp editors/vscode/test/installed/try.ts "$DRIVER/"
```

On the test host, use the copied files with the target VSIX.

```sh
ROX_TEST_LESSONS=setup node "$DRIVER/try.ts" "$VSIX" "$DRIVER/test/installed-lessons.js"
ROX_TEST_LESSONS=1 node "$DRIVER/try.ts" "$VSIX" "$DRIVER/test/installed-lessons.js"
```

Manually confirm that each missing prerequisite takes you to its section
of the included guide and that a walkthrough tick for a counterexample
reports the failure. Check a project approval diff separately. A completed
lesson never approves the claim.
