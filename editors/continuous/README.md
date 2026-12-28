# One local Rox extension

The shared preview uses `querygraph.rox`. It brings together Rox for Rust, Vox for OxCaml, Box for Blood, Lux for C++ and Rat’s Packages view. Install the VSIX for your platform in a clean profile. An existing standalone adapter can take precedence. Run **Rox → Continuous Proving…** from a trusted folder. The actions follow the active file.

## Follow a claim

1. In a C++ file choose **Lux → Open Example** and verify `limit`. Inspect the proposed rule, approve it and replay the proof. Change `return 100u;` to `return 99u;`. Verify without saving. The counterexample uses `101`. The file on disk should be unchanged.
2. Restore the example. Change the rule as well as the body. A fresh proof can succeed and still require review. Open the generated AnTT before making a new decision.
3. With Blood 0.0.25 available, run **Box → Try the Blood and C++ Proof**. The two AnTT kernels check the safety of the Blood expression, its postcondition and the equality with the C++ model. [The Box walkthrough](../box/README.md) explains how to edit, inspect and replay it.
4. Use **Rox → Review Open Claims from a Report** or `rox work FILE`. Compare two reports of the same kind with `rox compare BASE NOW`. A report describes one check. A reviewer decides whether to accept the rule. A replay checks the evidence again.

Rat’s archived function views currently cover Rust and OxCaml. For Blood and C++, save local reports. Checking a Rattle package or a Rats library does not certify the application that uses it.

## Native tools

The shared preview uses [Rats `4241c794`](https://github.com/querygraph/rats/commit/4241c794a7a47012ce1758cffeaae2c4f7714269) from Cargo Git. Box and Lux use `rats-layout` for shift decisions and `rats-script` for complete proof counts. Lux also uses `rats-flow`. Both consumers match theorem names and check both kernel summaries. The [Box replay test](../../box-antt/tests/rats.rs) uses the locked Git sources in a temporary Rat project. Maintain the shared Rust, proof library and checker in Rats.

Lux requires clang++, libclang, [FTLC 0.4.24](https://github.com/rysana-os/ftlc/releases/tag/0.4.24) and the same portable Vox AnTT image used by Box. Use the machine settings `lux.clang` and `lux.libclang` for the absolute paths to the compiler and library directory. `lux.executable` and `lux.ftlc` override the installed tools. Box also honors `box.blood`. No workspace needs to specify an executable.

| Platform | FTLC in this preview | Limits |
| --- | --- | --- |
| Apple silicon | `ftlc-a64-macos` | Upstream calls this experimental. The Intel Vox executable requires Rosetta 2. |
| Intel macOS | [Local Docker runner](ftlc-intel.sh) with `ftlc-x64-linux` | One translation unit with quoted includes below its folder. No system headers or project linking. |
| Linux x86-64 | `ftlc-x64-linux` | Lux needs glibc and a loadable libclang. |

The Intel runner passes a copy of the source to FTLC. It verifies the compiler digest and checker layer and uses no host mounts. The Linux compiler emits an ELF object with a `.ftlc.tu` section. The Apple silicon compiler emits a framed unit. Both readers check the source bytes and compiler settings.

## Reproduce the integration checks

[prepare-lux.sh](prepare-lux.sh) reads Lux `412b30cc4ca82787148e7467e58b394a0a59168d` from an existing checkout and verifies all three dependency locks. It writes a **new** directory and applies only the required platform changes. The installed build looks for FTLC next to Lux. Package Lux’s Apache-2.0 license and editor notice with the native CLI. Include the separate FTLC and Rats notices. Use a matching host or cross toolchain when compiling the result.

```sh
work=$(mktemp -d)
bash editors/continuous/prepare-lux.sh "$LUX_REPOSITORY" "$PLATFORM" "$work/lux"
cargo build --locked --release --manifest-path "$work/lux/Cargo.toml" --bin lux
```

Use `darwin-arm64`, `darwin-x64` or `linux-x64` for `PLATFORM`. The shared editor build uses one Grotto core with multi-suffix file matching and whole-file requests. Its exact local commits, program hashes, FTLC assets and packaging recipe travel with the private test build. Upstream publication and public asset pins remain release work.

From the repository root, with the matching combined VSIX, Node, TypeScript, a local Docker engine and a trusted Blood executable, run the two installed tests separately. They use disposable profiles. The joint run needs the real compilers and both kernels.

```sh
(cd editors && npm ci)
export BOX_BLOOD=/absolute/path/to/blood
# Set these if LLVM is outside the default search paths.
export CLANGXX=/absolute/path/to/clang++
export LIBCLANG_PATH=/absolute/path/to/llvm/lib
BOX_LIVE_BLOOD="$BOX_BLOOD" node editors/vscode/test/installed/try.ts "$VSIX"
ROX_TEST_JOINT=1 node editors/vscode/test/installed/try.ts "$VSIX"
```

[host.ts](host.ts) exercises live C++ and Blood actions, including the out-of-range count in `words.one_hot` and replay after restoring its guard. [proofs.ts](../box/test/proofs.ts) runs the same edit and repair cycle directly with Box and Rox. See [the release checklist](../../box/RELEASE.md) for CLI tests and release gates.
