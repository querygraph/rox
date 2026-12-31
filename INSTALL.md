# Install the four toolchains

Pick one lesson. You can complete it without installing the other three toolchains. Start with [the extension](#install-rox-in-vs-code) and [Docker](#set-up-docker), then follow the link for your language.

| Lesson | Install on this computer | What the edit shows |
| --- | --- | --- |
| [Rust](#rust-and-rattle) | Rust 1.85 or newer and the Rattle prover | An actual division by zero |
| [OxCaml](#oxcaml-and-vox) | opam and OxCaml `5.4.0+ox` | Postage of 499 cents on a $50 order |
| [Blood](#blood-and-box) | Blood `0.0.25` | A position outside a ring with one slot |
| [C++](#c-and-lox) | Blood `0.0.25`, Clang and libclang | Two functions pack the same words into different keys |

The C++ exercise compares a C++ model with a Blood model. It needs both tools. The extension includes FTLC 0.4.24 for this example. OxCaml, Blood and C++ share an archive of two AnTT kernels. The first proof loads it into Docker and uses about 200 MB there. You do not need a separate Lean installation.

## Install Rox in VS Code

1. Use [VS Code](https://code.visualstudio.com/download) 1.93 or later on the computer that will run the tools. Match the VSIX to the architecture of VS Code. On Apple silicon run the native version of VS Code. Choose a fresh profile to avoid loading a standalone Vox or Box extension alongside Rox.
2. Open the [Rox 0.3.0 release](https://github.com/querygraph/rox/releases/tag/v0.3.0). Download `SHA256SUMS` and the VSIX for your machine. The suffixes are `darwin-x64` for an Intel Mac, `darwin-arm64` for Apple silicon and `linux-x64` for Linux x86-64. Use only a platform listed with a VSIX on that release.
3. Compare the file’s SHA-256 with the corresponding line in `SHA256SUMS`. On a Mac use `shasum -a 256` followed by the VSIX filename. On Linux use `sha256sum`.
4. In the Extensions view, choose **… → Install from VSIX…**. Select that file and reload the window. Open a new, empty local folder that you trust. The extension runs compilers in trusted windows.
5. From the Command Palette, run **Rox: Check Lesson Setup**. Pick a language. **Setup needed** takes you to the missing tool’s instructions. When several tools are missing, choose one to read about first. If the row says **Local tools found**, select it to open the walkthrough. You can always return to this page with **Rox: Install the Four Toolchains**.

The check inspects local tools. It asks Rat and Vox for help on their `claims` commands. On Intel Macs, asking Blood for its version starts a short-lived local container. The check never installs a compiler or pulls an image. **Rox: Check Setup** is a different command. It prepares the Rust prover and may download it.

If the check says the bundled Rat or Vox cannot run `claims`, confirm you have the Rox VSIX for your platform and reinstall it in a fresh profile. Use the bundled Vox for these lessons. It includes the same library fix as standalone Vox 0.8.1, plus the `vox claims` command that Rat needs. If a running proof reaches its time limit, Rox leaves the claim unanswered. Try again when the computer is less busy.

## Set up Docker

All four lessons use a local Docker engine that can run Linux x86-64 images. Start the engine before starting a proof. A remote Docker context cannot be used for the lessons.

**Mac.** Install [Docker Desktop for your chip](https://docs.docker.com/desktop/setup/install/mac-install/) if its terms suit you. The download is about 640 MB for Intel or 580 MB for Apple silicon. Start Docker Desktop. On Apple silicon leave x86-64 emulation enabled. An existing local Colima installation also works on Intel. Start it with `colima start`. On Apple silicon, [Colima](https://github.com/abiosoft/colima) with Rosetta is another option. Homebrew installs Lima with Colima. The tools occupy about 119 MB unpacked. Starting Colima makes it the current Docker context.

```sh
brew install colima docker
colima start --cpu 4 --memory 8 --vm-type vz --vz-rosetta
```

**Linux x86-64.** Use [Docker Engine](https://docs.docker.com/engine/install/). For example, on Debian or Ubuntu 24.04 you can use the distribution’s packages.

```sh
sudo apt-get update
sudo apt-get install docker.io
```

**Check the connection** from the account that runs VS Code.

```sh
docker context inspect --format '{{.Endpoints.docker.Host}}'
docker info --format '{{.ServerVersion}} {{.OSType}}'
```

The first command should show a local socket beginning with `unix:///`. The second should give a version and `linux`. If you get a permission error, see [Docker’s Linux instructions](https://docs.docker.com/engine/install/linux-postinstall/). Membership in the `docker` group grants root-level access. If the terminal works but the editor fails, check that both use the same local context and restart VS Code. A remote `DOCKER_HOST` or `DOCKER_CONTEXT` can override the context you expected.

## Rust and Rattle

The extension includes the Rox command. The lesson uses Rattle to prove the original and `rustc` to run the edited example. The proof concerns Rattle’s reading of the program. Rattle has known soundness gaps.

If `rustc --version` reports Rust 1.85 or newer, keep your toolchain. The panic example uses Rust 2024. The default `rustc` package on Ubuntu 24.04 provides Rust 1.75, which is too old for this lesson. Use rustup to install a newer compiler.

The lesson also needs a linker for the small executable that demonstrates the panic. On a Mac install [Apple’s command line tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools) with `xcode-select --install` if they are missing. On Debian 13 or Ubuntu 24.04, use `sudo apt-get update` and `sudo apt-get install build-essential curl ca-certificates`.

For a new installation, follow [rustup’s instructions](https://rustup.rs/) for your system. Open a new terminal. These commands install the minimal toolchain for Rust 1.100.1, the version used to build the Rox command. On the Intel Mac, `rustc`, Cargo and the standard library for that machine took 547 MB together.

```sh
rustup toolchain install 1.100.1 --profile minimal
rustup run 1.100.1 rustc --version
rustc --version
```

Check the last line. If rustup has no default or selects a compiler older than 1.85, `rustup default 1.100.1` makes the new compiler the default for your account. If `rustc --version` still shows the older system compiler, put `~/.cargo/bin` first on your `PATH` and check again. Restart VS Code and run **Rox: Check Lesson Setup** to verify that it sees the new version.

With Docker running, choose **Rox: Check Setup**. Rox downloads a 158 MB archive, checks the digest, loads the prover and tries a small proof. Allow about 1.5 GB of disk space for the prover. If the image is missing after a Docker cleanup, repeat that command. You can also use the [prover files and checksums](https://querygraph.github.io/rox/#by-hand) to transfer the archive by hand.

Run **Rox: Check Lesson Setup** again and choose **Rust**. If you have Rox 0.2.0, recheck any safety or panic answers you relied on with the current version.

## OxCaml and Vox

Vox reads type information from [OxCaml](https://oxcaml.org/). Use opam 2.1 or later and the switch `5.4.0+ox` with `oxcaml-compiler.5.4.0-ox9`. A switch keeps a compiler and its libraries separate from your other OCaml installations. Stock OCaml 5.4.0 cannot read the same programs.

**Already have OxCaml?** Run `~/.opam/5.4.0+ox/bin/ocamlopt -version`. If it prints `5.4.0+ox`, try **Rox: Check Lesson Setup** and choose **OxCaml**. You can skip the build if the check finds the compiler.

**Before you build**, allow 16 GB of RAM and 20 GB of free disk space on the machine running opam. On Ubuntu 24.04 with ten processors, the build took 24 minutes. The machine used up to 13,154 MB of RAM and `~/.opam` grew to 14,584 MB. The installed switch took 4.2 GB. In earlier attempts, 8 GB of RAM and 12 GB of free disk space each proved insufficient.

Rox looks for the switch in `~/.opam`. If you normally use a different opam root, open a new terminal and run `export OPAMROOT="$HOME/.opam"` there before following the steps below.

**Mac.** Install [Apple’s command line tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools) and [Homebrew](https://brew.sh/). Use `xcode-select --install` if the tools are missing. On Apple silicon use a native terminal where `uname -m` prints `arm64`.

On Apple silicon run the following command.

```sh
brew install opam autoconf automake
```

On Intel, use [opam 2.6.1](https://github.com/ocaml/opam/releases/tag/2.6.1), a 9 MB download. Check the digest before installing the executable.

```sh
curl -fLO https://github.com/ocaml/opam/releases/download/2.6.1/opam-2.6.1-x86_64-macos
shasum -a 256 opam-2.6.1-x86_64-macos
```

If the result is `c5bb19c813ae9a4317b5ff2845ba52a51c96648c08faa0ecc14900fb61b198c7`, continue.

```sh
sudo install -d /usr/local/bin
sudo install -m 755 opam-2.6.1-x86_64-macos /usr/local/bin/opam
brew install autoconf automake
```

On either Mac, download and inspect the Vox switch installer.

```sh
curl -fLO https://querygraph.github.io/vox/0.8.0/mac-oxcaml.sh
shasum -a 256 mac-oxcaml.sh
less mac-oxcaml.sh
```

Press `q` to leave the reader. Check the digest against `8f57a016a0a6f0a14599fd05f32aa598062b685e3ef7f28eee7347b9ae01a18e` before running the installer. It uses a fixed revision of the [OxCaml opam repository](https://github.com/oxcaml/opam-repository). On Intel, the installer adjusts one piece of runtime assembly for Apple’s assembler and checks its contents before and after the change.

```sh
sh mac-oxcaml.sh
```

**Linux x86-64 with glibc.** On Debian 12 or Ubuntu 24.04 install these packages. On other distributions follow [opam’s instructions](https://opam.ocaml.org/doc/Install.html).

```sh
sudo apt-get update
sudo apt-get install opam git make autoconf rsync gcc g++ libc6-dev curl unzip bubblewrap
```

If this is your first use of opam, run `opam init --bare --no-setup`. Then create the switch.

```sh
repo=git+https://github.com/oxcaml/opam-repository.git
rev=5ff118a6d20fc726ca45ec51f8b2d72428c096dd
opam switch create 5.4.0+ox \
  --repositories="vox-ox=$repo#$rev,default" \
  --packages=ocaml-variants.5.4.0+ox,oxcaml-compiler.5.4.0-ox9
```

**Check it** with `~/.opam/5.4.0+ox/bin/ocamlopt -version`. It must print `5.4.0+ox`. If the command fails or the version is wrong, use `opam switch list` to check the name and location. Then choose **OxCaml** in **Rox: Check Lesson Setup**.

## Blood and Box

Use [Blood 0.0.25](https://github.com/anomalyco/blood/releases/tag/v0.0.25) for both the Blood and C++ lessons. Box also reads AnTT results from 0.0.26, but these exercises specify the compiler version. Blood is early pre-alpha software.

**Intel Mac.** There is no native Intel Mac compiler in this release. The Linux x86-64 archive is about 140 MB. Its Docker image takes about 1.3 GB. Start [Docker](#set-up-docker), then download the archive.

```sh
cd "$HOME/Downloads"
curl -fLO https://github.com/anomalyco/blood/releases/download/v0.0.25/blood-0.0.25-linux-x86_64.tar.gz
shasum -a 256 blood-0.0.25-linux-x86_64.tar.gz
```

The digest must be `0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84`. In VS Code use **Rox: Show Blood Install Command** and select **Copy Command**. Paste it into Terminal and run it. The command gives the full path to `linux-blood.sh` inside your installed extension and the archive in your Downloads folder. It checks the archive again. Docker may download Debian 13.8 and Clang 19. The launcher then runs without a network.

```sh
~/.local/share/rox/blood-0.0.25/box-blood --version
```

The launcher handles the operations Box needs. It cannot replace a complete Blood installation. If the image disappears, run the copied install command again. An existing installation is reused. If the directory belongs to another program, append a new, empty output directory to that command and set `box.blood` to the full path of the resulting `box-blood` file.

**Linux x86-64 or Apple silicon.** On Linux the archive is about 140 MB and unpacks to about 258 MB. On Apple silicon it is about 136 MB. Use macOS 15 or newer and Apple’s command line tools. On Linux use Clang 16 or newer. For example, on Debian 13 run `sudo apt-get install clang curl ca-certificates`.

Download and read the [Blood installer](https://blood-lang.org/install.sh), then choose one of the two options below.

```sh
curl -fLO https://blood-lang.org/install.sh
less install.sh
```

**For a new installation**, make 0.0.25 the default Blood compiler for your account.

```sh
sh install.sh --version 0.0.25
export PATH="$HOME/.blood/bin:$PATH"
blood --version
```

**To keep your current default**, install 0.0.25 alongside it. These commands assume the standard Blood directory.

```sh
sh install.sh --version 0.0.25 --no-default
"$HOME/.blood/toolchains/v0.0.25/blood" --version
echo "$HOME/.blood/toolchains/v0.0.25/blood"
```

In VS Code Settings, search for `box.blood` and paste the path from the last line. Your shell keeps using the previous default.

**Check it.** The compiler you selected for Rox should print a version starting with `blood 0.0.25`. Run **Rox: Check Lesson Setup** and choose **Blood**. If VS Code finds a different compiler, set `box.blood` to the full, absolute path of the program. The setting takes precedence over the prepared launcher, then a native installation. Write out your home directory in a VS Code setting. A literal `~` will not expand.

## C++ and Lox

Start with [Blood and Box](#blood-and-box). This exercise checks the supplied `FK::under` against `words.pair`. It uses a trusted translation of each function. General C++ verification is outside its scope.

The extension contains [FTLC 0.4.24](https://github.com/rysana-os/ftlc/releases/tag/0.4.24). You can skip the FTLC installer. The bundled Linux x86-64 executable is 27 MB. It runs directly on Linux and in Docker on an Intel Mac. Apple silicon uses a native build. Clang reads the source and needs a matching libclang.

**Mac.** Use `xcode-select --install` to get Apple’s Command Line Tools if you do not have them. They take about 2.4 GB on Intel. Rox looks there first. Homebrew’s LLVM is optional and can take hours to compile on Intel. If `xcrun` reports an invalid active developer path, install the tools and repeat the checks below. The Intel Mac reader check used Apple Clang 17. On Apple silicon the extension includes the native 21.8 MB FTLC executable.

```sh
/Library/Developer/CommandLineTools/usr/bin/clang++ --version
ls /Library/Developer/CommandLineTools/usr/lib/libclang.dylib
echo '#include <array>' | /Library/Developer/CommandLineTools/usr/bin/clang++ \
  -isysroot "$(xcrun --show-sdk-path)" -std=c++23 -fsyntax-only -x c++ -
```

The last command prints nothing on success. **Rox: Check Lesson Setup** tries the same header with the Command Line Tools, the Xcode toolchain under `xcode-select -p`, then Homebrew LLVM. The lesson uses the first working pair of compiler and library. If you set either Clang path, Rox checks your configuration without switching to a different toolchain.

| What you see | Likely cause | What to do |
| --- | --- | --- |
| `'array' file not found` | An older Apple header folder can hide the current SDK headers. | Install [Xcode](https://apps.apple.com/app/xcode/id497799835), reinstall the Command Line Tools or, on Apple silicon, use `brew install llvm`. Repeat the setup check. |
| Missing `libclang.dylib` | The compiler and library may come from different installations. | Set `lox.clang` and `lox.libclang` together or clear both to restore automatic selection. |

For Xcode in Applications, use `/Applications/Xcode.app/Contents/Developer/Toolchains/XcodeDefault.xctoolchain/usr/bin/clang++` and the `lib` directory next to `bin`. For Homebrew LLVM on Apple silicon use `/opt/homebrew/opt/llvm/bin/clang++` and `/opt/homebrew/opt/llvm/lib`.

**Linux x86-64.** Install both the compiler and the development library. These commands work on Ubuntu 24.04 with Clang 19.1.1 and on Debian 13 with Clang 19.1.7. On Debian the two packages require about 60 MB of downloads, plus dependencies.

```sh
sudo apt-get update
sudo apt-get install clang-19 libclang-19-dev
/usr/lib/llvm-19/bin/clang++ --version
ls /usr/lib/llvm-19/lib/libclang.so
```

**Check it.** If your tools live elsewhere, set `lox.clang` to the absolute path of `clang++` and `lox.libclang` to the matching library file or its directory. Run **Rox: Check Lesson Setup** and choose **C++**. A failure to read a header or load libclang leaves the comparison open. After a successful proof, change the shift from 32 to 31. For inputs 1 and 0 the correct key is 4294967296. The edit produces 2147483648.
