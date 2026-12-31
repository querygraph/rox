# Which line can panic?

Here are three small functions. They compile without a warning, and each looks fine at a glance.

```rust
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn swap_ends(items: &mut [u32]) {
    if items.len() > 1 {
        let last = items.len() - 1;
        items.swap(0, last);
    }
}

pub fn average(items: &[u32]) -> u32 {
    let mut sum: u32 = 0;
    for item in items {
        sum += *item;
    }
    sum / items.len() as u32
}
```

One of them can never panic. The other two can, in three places. Try to find them before you read on.

Rox finds them in 13 seconds, without a test, an annotation or a change to the file:

```text
$ rox check first.rs
first.rs
  ! midpoint   safe, may panic
      line 2: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
  ! average    safe, may panic
      line 15: the addition may overflow
        sum += *item;
      line 17: may divide by zero
        sum / items.len() as u32
3 functions: 3 safe, 1 never panics. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`swap_ends` subtracts, indexes and swaps, and yet it is marked with a tick. That tick isn't the result of trying many slices. It stands for a proof about every slice there can be.

## What Rox is

Rox checks ordinary Rust. You keep your `.rs` files, your editor and `rustc`. Rox makes a private copy of your code, and hands it to [Rattle](https://github.com/anthropics/rattle), a Rust compiler that proves things about what it compiles. Then it tells you in plain words what was proved, and about which line there is still a question.

It is for you if you write Rust and would like to know which functions can bring your program down. You don't need to know anything about proofs.

[Vox](https://github.com/querygraph/vox) does the same for OxCaml, and has [a guide of its own](https://firstpair.org/read/vox/). The two share their editor and most of their ideas.

## Two ways through this book

For a first proof in Rust, start with the three functions above, learn to say what a function promises and try [proving a loop](#prove-a-loop). You can follow that path with the Rust tools alone.

For a guided experiment, [install the tools for one language](#install-the-four-toolchains) and jump to [Four lessons in VS Code](#four-lessons-in-vs-code). Split a bill in Rust, charge postage in OxCaml, move a cursor in Blood or pack a key in C++. Change one line, watch what breaks and replay the proof after you repair it. See [Which tools can I use?](#which-tools-can-i-use) for the limits of each check.

If you work with an agent, read [Who approved that rule?](#who-approved-that-rule) and [What Rat keeps](#what-rat-keeps). You can ask an agent for a proof and still choose the promise yourself.

## What Rox isn't

Read this part before you rely on a tick.

- **The proof is about Rattle's build of your code, not `rustc`'s.** If the two compilers understand a line differently, the proof is about Rattle's reading.
- **Rattle is a research preview with known holes.** Take a proof as strong evidence, not as a guarantee.
- **Cargo's usual builds aren't the build that was proved.** The chapter on [what a tick covers](#what-a-tick-covers) shows the three settings that matter.
- **Rox can't read all of Rust.** When it can't, it says so and claims nothing. In a project with many dependencies, that can be most of the functions.
- **A tick doesn't mean that the answer is right.** A function that never panics can still return the wrong number. For that, you need [a rule](#say-what-it-returns).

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

# Install Rox from source

Skip this chapter if you are following a lesson in VS Code. The editor packages the Rox and Rat commands with the language tools.

For a terminal-only Rust project, start Docker and use the [Rust toolchain](#rust-and-rattle). Install the command from the release tag. The `--locked` option uses the dependency versions in that tag.

```sh
cargo install --git https://github.com/querygraph/rox --tag v0.3.0 --locked rox
rox --version
rox setup
```

Expect `rox 0.3.0`. The last command downloads the prover once, checks its digest and asks Docker to unpack it. Rox proves a small function to see whether the installation works. From then on, checking a self-contained Rust file needs no network.

For a project with several languages, see [Prove a project again](#prove-a-project-again) for a terminal session using the same tools as the editor.

# Start with VS Code

1. Open the Command Palette and run **Rox: Check Setup**. The first time, this downloads the prover.
2. Run **Rox: Open an Example**. You get a file with three functions about a tank of water. It is a copy, so do with it what you like.
3. Click **Rox: Verify** above `percent`.

`percent` multiplies the level by 100 before it divides. With a large tank, that overflows. Rox puts the reason at that line.

Now click **Verify** above `fill`. It gets a tick. It uses `saturating_add` and `min`, and neither can panic.

**Rox: Verify Every Function in This File** lists all the functions, each with its verdict. Click one to go there.

## What the editor reads

Rox reads what is on your screen, saved or not. It never changes your file. When you edit a function, its verdict goes away, because it was about the old text. If you undo the edit, it can come back at once, since Rox remembers what it proved about that text.

# Read a verdict

| Rox says | It means |
|---|---|
| safe | Proved: no undefined behavior, for callers that keep to the function's types |
| never panics | Proved: it can't panic, and neither can anything that it calls |
| may panic | Rox couldn't prove that it doesn't. The line may still be fine. |
| not confirmed | No proof passed, so Rox claims nothing |
| safe if those set aside are | Rattle couldn't read or prove some other function. Rox took that one to be safe, and checked the rest. |

"May panic" is a question, not an accusation. In `average`, the addition overflows only if the sum passes four billion. You may know that yours never does. Rox doesn't, and says what it is missing.

## See it panic

Ask for an input that shows the panic:

```text
$ rox check --examples first.rs
first.rs
  ! midpoint   safe, panics on `midpoint(1, 0)`
      ran it: attempt to subtract with overflow (line 2)
      line 2: the subtraction may go below zero, when `high < low`
        low + (high - low) / 2
  ✓ swap_ends  safe, never panics
  ! average    safe, panics on `average(&[])`
      ran it: attempt to divide by zero (line 17)
      line 15: the addition may overflow
        sum += *item;
      line 17: may divide by zero
        sum / items.len() as u32
3 functions: 3 safe, 1 never panics. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

This **runs your code**, on small, extreme and random values, so Rox does it only if you ask. It also refuses if the crate isn't proved safe, or if it names files, the network or other programs. In VS Code, turn on the setting `rox.examples`.

If Rox finds no input, that proves nothing. It tries a few values, and not all of them.

The same switch tests an `ensures` that isn't proved, on random calls. Rox then shows a call after which the rule is wrong. If it finds none, it says "tested, not proved": the rule may be right, and Rox couldn't prove it.

# Repair it

There are two ways to answer "may panic". You can change the code so that it can't happen, or you can say when it happens. Start with the first.

```rust
pub fn midpoint(low: usize, high: usize) -> usize {
    if high < low {
        return high + (low - high) / 2;
    }
    low + (high - low) / 2
}

pub fn average(items: &[u32]) -> Option<u32> {
    let mut sum: u64 = 0;
    for item in items {
        sum = sum.saturating_add(*item as u64);
    }
    let average = sum.checked_div(items.len() as u64)?;
    u32::try_from(average).ok()
}
```

```text
$ rox check repaired.rs
repaired.rs
  ✓ midpoint  safe, never panics
  ✓ average   safe, never panics
2 functions: 2 safe, 2 never panic. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Look at what the `if` does in `midpoint`. After it, `high` can't be below `low`, and the prover knows that. You don't have to explain it. An `if`, a `match` or an early `return` that you would write anyway is often all the proof that a line needs.

`average` now returns an `Option`. An empty slice has no average, and the type says so.

In a build script or in CI, use the exit status. It is 0 if every function is proved safe and never panics, beyond what its rules say. It is 1 if something isn't proved, and 2 if the check couldn't run.

# Say when it panics

Sometimes a panic is right. `midpoint` with its ends swapped is a mistake by the caller, and you may prefer to hear about it. Then say so, in a comment that starts with `//@`:

```rust
//@ panics only when high < low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

pub fn middle(items: &[u8]) -> Option<u8> {
    if items.is_empty() {
        return None;
    }
    let at = midpoint(0, items.len() - 1);
    items.get(at).copied()
}

pub fn between(a: usize, b: usize) -> usize {
    midpoint(a, b)
}
```

`rustc` sees a comment. Rox sees a promise, and holds both sides to it:

```text
$ rox check rule.rs
rule.rs
  ✓ midpoint  safe, panics only when high < low
  ✓ middle    safe, never panics
  ! between   safe, may panic
      line 15: calls `midpoint`, which panics only when high < low
        midpoint(a, b)
3 functions: 3 safe, 1 never panics, 1 of 1 rules proved. 14 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`midpoint` keeps its promise. `middle` passes 0 as the lower end, so it can never meet the condition, and gets its tick. `between` hands on whatever it is given, so the question is now its own.

That is what the rule buys. The reason moves from inside `midpoint` to the callers who can do something about it.

# When a rule is wrong

```rust
//@ panics only when high <= low
pub fn midpoint(low: usize, high: usize) -> usize {
    low + (high - low) / 2
}

//@ panics only when limit > 100
pub fn left(limit: u8, used: u8) -> u8 {
    limit - used
}
```

Both rules are wrong. Which of them does Rox catch?

```text
$ rox check wrong.rs
wrong.rs
  ✓ midpoint  safe, panics only when high <= low
  ✗ left      safe, but a rule isn't proved
      line 8: the subtraction may go below zero, when `limit < used`
        limit - used
2 functions: 2 safe, 0 never panic, 1 of 2 rules proved. 13 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Only one. The rule on `left` is false, since `left(1, 2)` panics while the limit is far below 100.

The rule on `midpoint` is **true, but too wide**. It says that a panic happens only when `high <= low`, and that is so. But it also lets `midpoint(3, 3)` panic, which never does, and a caller with two equal ends is now warned for nothing.

A proof tells you that the code keeps the rule. It can't tell you that the rule is the one you meant. That part stays with you.

## Approve what you have read

Since the rule is what you have to judge, Rox makes sure that you see it when it changes.

In VS Code, verify the function, read its rule, and choose **Approve this rule**. If somebody later changes `<` to `<=`, the proof still passes, as you just saw. But Rox tells you that this isn't the rule you approved, and shows both. The same happens if the function's signature changes, or a type that the rule is about.

**Export Approved Rules…** writes your approvals to a file that you can commit. A build can then insist on them:

```sh
rox check src/lib.rs --approved rox-approvals.json
```

This fails if a rule is missing or isn't the approved one. The editor never takes an approval from that file, so nobody can approve a rule for you by sending you a change.

# Say what it returns

"Never panics" says nothing about the answer. An `ensures` does:

```rust
pub struct Account {
    pub balance: u64,
}

//@ panics only when account.balance + amount > u64::MAX
//@ ensures new(account).balance == old(account).balance + amount
pub fn deposit(account: &mut Account, amount: u64) {
    account.balance += amount;
}

//@ ensures result ==> new(account).balance + amount == old(account).balance
//@ ensures !result ==> new(account).balance == old(account).balance
pub fn withdraw(account: &mut Account, amount: u64) -> bool {
    if account.balance < amount {
        return false;
    }
    account.balance -= amount;
    true
}
```

- `result` is what the function returns.
- `old(account)` is the account before the call, and `new(account)` is the account after it.
- `==>` means "if the left side holds, so does the right".

Read the two rules of `withdraw` aloud. If it says yes, exactly that amount is gone. If it says no, nothing has changed. Together they leave no third case.

```text
$ rox check account.rs
account.rs
  ✓ deposit   safe, panics only when account.balance + amount > u64::MAX
      proved: ensures new(account).balance == old(account).balance + amount
  ✓ withdraw  safe, never panics
      proved: ensures result ==> new(account).balance + amount == old(account).balance
      proved: ensures !result ==> new(account).balance == old(account).balance
An `ensures` of a function that may panic holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
2 functions: 2 safe, 1 never panics, 4 of 4 rules proved. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Numbers in a rule are exact. `account.balance + amount` is the true sum, even where a `u64` can't hold it. That is why the first rule can compare the sum with `u64::MAX` at all.

For the same reason, Rox doesn't let you subtract unsigned numbers in a rule, where the result could be below zero. Write `new + amount == old` in place of `new == old - amount`.

# Prove a loop

A loop can turn any number of times, so the prover needs to hear what stays true from one turn to the next. That is an **invariant**.

```rust
//@ panics only when items.len() == 0
//@ ensures forall|i| i < items.len() ==> items[i] <= result
pub fn largest(items: &[u32]) -> u32 {
    let mut best = items[0];
    let mut at = 1;
    //@ invariant 1 <= at && at <= items.len()
    //@ invariant forall|i| i < at ==> items[i] <= best
    while at < items.len() {
        if best < items[at] {
            best = items[at];
        }
        at += 1;
    }
    best
}
```

The `ensures` says that no element is larger than the result. `forall|i|` stands for every whole number from 0.

How do you find the second invariant? Ask what is true halfway through. After looking at the first `at` elements, `best` is the largest *of those*. That is the `ensures`, with `at` in place of `items.len()`. When the loop ends, `at` has reached the length, and the one becomes the other. This works for many loops: take what you want at the end, and say it about the part that is done.

```text
$ rox check largest.rs
largest.rs
  ✓ largest  safe, panics only when items.len() == 0
      proved: ensures forall|i| i < items.len() ==> items[i] <= result
      proved: invariant 1 <= at && at <= items.len()
      proved: invariant forall|i| i < at ==> items[i] <= best
An `ensures` of a function that may panic holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
1 function: 1 safe, 0 never panic, 4 of 4 rules proved. 7 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

If an invariant is wrong, Rox says which one, and keeps those that hold.

Is the rule complete? Not quite. A function that always returns `u32::MAX` would keep it too. To rule that out, say that the result is one of the elements: `exists|i| i < items.len() && items[i] == result`. Try it, with an invariant to match.

## Does it end?

A function that loops forever never panics and never returns a wrong answer. With `--ends`, Rox asks about that too:

```rust
pub fn digits(mut n: u32) -> u32 {
    let mut count = 1;
    while n >= 10 {
        n /= 10;
        count += 1;
    }
    count
}

pub fn wait(ready: &[bool]) {
    while !ready.first().copied().unwrap_or(false) {}
}
```

```text
$ rox check --ends ends.rs
ends.rs
  ! digits  safe, may panic
      line 5: the addition may overflow, when `count + 1` doesn't fit in `u32`
        count += 1;
  ! wait    safe, never panics, may not end
      line 11: may not end: say what falls on each turn of this loop, as in `//@ decreases high - low`
        while !ready.first().copied().unwrap_or(false) {}
2 functions: 2 safe, 1 never panics. 10 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`wait` spins forever if the first flag is false. With `--ends`, the exclamation mark flags the open termination question. Without that option the tick covers safety and freedom from panics.

`digits` does end, and Rox saw that without help, since `n` falls each time. But it doesn't know that a `u32` has at most ten digits, so it can't rule out that `count` overflows. This is a "may panic" where the line is fine. If you want the tick, `count.saturating_add(1)` gets it.

# Unsafe code

In an `unsafe fn`, you promise the compiler something that it can't check. Most people write that promise in a comment under the word "Safety". With Rox, it can be a rule:

```rust
//@ requires at < items.len()
pub unsafe fn read(items: &[u8], at: usize) -> u8 {
    unsafe { *items.get_unchecked(at) }
}

pub fn first(items: &[u8]) -> u8 {
    if items.is_empty() {
        return 0;
    }
    unsafe { read(items, 0) }
}

pub fn last(items: &[u8]) -> u8 {
    unsafe { read(items, items.len()) }
}
```

`last` has a very common mistake: it reads one past the end. The compiler accepts it, and a test may well pass, since that byte often belongs to something else.

```text
$ rox check unchecked.rs
unchecked.rs
  ! read   safe for callers that meet its `requires` if those set aside are, never panics
      callers: requires at < items.len()
  ! first  safe if those set aside are, never panics
  ✗ last   not proved safe
      line 14: calls `read`, which requires at < items.len(), and that isn't proved here
        unsafe { read(items, items.len()) }
This assumes that `last` is safe, which Rox couldn't confirm.
There is unsafe code in this crate. "Safe" holds only for a build with `overflow-checks = true`, `debug-assertions = true` and `panic = "abort"`, which Cargo's profiles don't set by themselves.
3 functions: 0 safe, 2 safe if those set aside are, 2 never panic. 15 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

Why do `read` and `first` lose their ticks, when nothing is wrong with them? Because undefined behavior doesn't stay where it happens. Once `last` reads outside the slice, nothing in the program can be relied on. So Rox says what is true: those two are safe *if `last` is*. Change `items.len()` to a checked position, and all three get their ticks.

`requires` is only for an `unsafe fn`. Safe code may call any other function with any value, so say there when it panics.

# A project with other crates

Point Rox at a folder with a `Cargo.toml`. Here, the crate `shop` uses `till`, from the folder next to it. `till` has one function:

```rust
//@ panics only when price * count > u32::MAX
pub fn total(price: u32, count: u32) -> u32 {
    price * count
}
```

And `shop` calls it twice:

```rust
pub fn dozen(price: u32) -> u32 {
    till::total(price, 12)
}

pub fn stamps(count: u8) -> u32 {
    till::total(120, count as u32)
}
```

```text
$ rox check .
lib.rs
  ! dozen   safe, may panic
      line 2: calls `total`, which panics only when price * count > u32::MAX
        till::total(price, 12)
  ✓ stamps  safe, never panics
Checked together with till 0.1.0.
2 functions: 2 safe, 1 never panics. 14 seconds.
This covers Rattle's build of the code, and not rustc's. Running out of stack or memory isn't covered.
```

`stamps` is fine, because a `u8` is at most 255, and 120 times 255 is far from the limit. Rox worked that out from the type.

For crates from crates.io, Rox uses the versions and features in your lock file. It downloads nothing, so run `cargo fetch` first. It checks each crate that you use before yours. The first time, that can take minutes, and then it is remembered.

## When Rox can't read a crate

Rattle can't read every crate, and it has no procedural macros. `serde`, for one, is out of reach. Rox then leaves out what needs that crate, and checks the rest.

It also leaves out anything that *could* mean something else without that crate, even if that is unlikely. So a verdict that you do get is about your code as you wrote it. The price is that some functions have no verdict at all. Each says which name it is missing.

If a crate's source is open, there is another way:

```sh
rox roxify slab
```

This makes a copy of the exact version that you use, changed so that Rattle can check more of it. An unchecked read becomes a checked one, for example. Rox shows the lines for your `Cargo.toml`, and doesn't edit that file itself. `ROXIFIED.md` in the copy lists every change. Read it, and run your tests, before you rely on the copy.

## Build scripts

Some crates choose their code in a build script. Rox doesn't run those by itself, and says when there is one. With `--build-scripts`, it has Cargo run them, as `cargo build` would, and checks the code that they choose.

# What a tick covers

A proof is about one kind of build:

- An overflow panics.
- `debug_assert!` runs.
- A panic ends the program.

Cargo's `dev` and `release` builds aren't like that. In `release`, an overflow wraps around and `debug_assert!` is left out. In both, a panic unwinds. To run what was proved, put this in the `Cargo.toml` of your program:

```toml
[profile.release]
overflow-checks = true
debug-assertions = true
panic = "abort"
```

Does it matter? It depends on the verdict.

| Verdict | In another build |
|---|---|
| safe, with no `unsafe` code in the crate | Safe Rust has no undefined behavior in any build |
| safe, with `unsafe` code | Can go wrong, if the unsafe code counts on one of the three |
| `ensures` of a function that may panic | Can be false where an overflow wraps |

Rox prints a line about these settings whenever the second or third row applies.

No verdict covers running out of stack or memory. A generic function's "never panics" assumes the same of the methods that its type parameters bring.

# Rust rules

| Rule | Goes above | Says |
|---|---|---|
| `//@ panics only when C` | a function | If `C` is false, it doesn't panic |
| `//@ ensures C` | a function | `C` holds whenever it returns |
| `//@ requires C` | an `unsafe fn` | Callers have to see to `C` |
| `//@ invariant C` | a loop | `C` holds each time the loop's condition is tested |
| `//@ decreases N` | a loop | `N` falls on each turn. Only `--ends` reads it. |

In a condition, you can use:

- `&&`, `||`, `!`, `==>` and comparisons
- `+`, `-` and `*`, and division of an unsigned number by one that you write out
- fields, `.len()`, `u8::MAX` and its like
- `v[i]` for an element of a slice, an array or a `Vec` of numbers or `bool`s
- `forall|i| C` and `exists|i| C`, which reach as far as they can, so put brackets around them to end them sooner
- `result`, and `old(x)` and `new(x)` for a `&mut` parameter, in `ensures`

A method in `impl Trait for T` can't have a rule yet.

# Rust commands

| Command | Does |
|---|---|
| `rox setup` | Downloads the prover, once, and tries it out |
| `rox check PATH` | Checks an `.rs` file, or a folder with a crate |
| `rox functions PATH` | Lists the functions of a file |
| `rox roxify NAME` | Copies a crate that you use, changed so that Rattle can check more of it |

With `rox check`, you can use these options:

| Option | Does |
|---|---|
| `--examples` | Runs functions that may panic, to find an input that shows it |
| `--ends` | Also says which functions always end |
| `--approved FILE` | Also fails if a rule isn't the approved one |
| `--build-scripts` | Has Cargo run the build scripts first |
| `--json` | Prints a report for other programs |
| `--fresh` | Proves everything again |
| `--minutes N` | Lets each step of a proof take N minutes, and not 5 |

## If something goes wrong

- **"Docker isn't running", or the prover can't start:** start Docker, and then run `rox setup` again.
- **The first check of a project takes long:** Rox is proving the crates that you use. It remembers them.
- **A crate that was fine now has no verdict:** each step of a proof has a time limit. A busy machine can pass it. Close what else is running, and use `--fresh`. A crate with very many `impl`s can need more: try `--minutes 60`. That can also take 30 GB of memory.
- **Anything else:** tell us in [an issue](https://github.com/querygraph/rox/issues), with the output of `rox check --json`. That report names your functions and their lines, so read it before you post it.

# How it works

Rattle checks each function against what the functions it calls promise. So if one breaks its promise, its callers still look fine at first.

Rox therefore starts by assuming that every function is safe and never panics, and asks Rattle for a proof. For each function that fails, it takes the promise back and asks again. It goes on until one build passes with all the promises that are left. Only that build counts, and Rox reports what it proved.

Rattle's proofs are checked by [AnTT](https://github.com/anthropics/rattle), the proof checker that comes with it. Rattle produces the proof, and AnTT decides whether it holds.

The source of Rox is [on GitHub](https://github.com/querygraph/rox), under the Apache 2.0 licence. [ROX.md](https://github.com/querygraph/rox/blob/main/ROX.md) says where the project stands and what comes next.

# Which tools can I use?

Open **Extensions** and check that `querygraph.rox` says **0.3.0**. The [installation chapter](#install-the-four-toolchains) shows which other programs you need. The film follows the same four exercises. Each starts with a different question.

| Language | Tools in Rox | What to look for |
|---|---|---|
| Rust | Rox and the Rattle interface | A proof of safety and a separate check for panics |
| OxCaml | Vox and two AnTT kernels | A price rule at a boundary |
| Blood | Box and two AnTT kernels | The postcondition of one function |
| C++ | Lox, FTLC 0.4.24 and Box | Agreement with one Blood model |

Rat runs the project checks. It keeps the evidence that lets you replay each proof. The file `contents.json` in the extension identifies the bundled programs. Keep it with the records of a run you want to repeat.

**Rust.** AnTT checks the proofs that Rattle makes for its own build of the program. The exercise asks about safety and panic. When we want to see an actual panic, Rox builds a second program with `rustc` and runs it. Keep the two answers separate.

**OxCaml.** Vox reads the typed program compiled with 5.4.0+ox and produces a model. Two AnTT kernels on Linux check a successful proof. Vox can also show an input that fails in the model. You rely on the translation from the typed program.

**Blood.** The lesson uses a self-contained package. Box translates the selected function and its contract for AnTT. Blood can also run contract checks itself. A compiler check and an AnTT proof answer different questions. Box covers a subset of Blood. An unsupported definition can leave a question open even when Blood accepts the file.

**C++.** Stay with `FK::under`. The example and its one-bit edit are the scope of the comparison in this edition. The translator can miss features of C++ and can disagree with the target compiler. In particular, a system header on the Mac can give a different meaning to a name used by the Linux compiler.

## What a newer tool can change

A C++ file may declare a system function even if the function you are verifying never calls it. An earlier Lox stopped at a declaration of `posix_fadvise` and two of its flags on the Mac. Lox `74461b2` can read all three. Four previously blocked checks passed on Intel macOS. A function that actually calls `posix_fadvise` still needs a model of what the call does. Reading a declaration establishes no such result.

The same distinction matters for a saved proof. An old report can tell you which answer was recorded. If it lacks the version that produced its inline C++ rule, Rox asks you to repeat the check. A counterexample in the same report stays visible.

# Four lessons in VS Code

Start in the fresh profile and empty local folder you chose when [installing Rox](#install-rox-in-vs-code). Keep standalone extensions out of this profile. You can return to your regular profile when you finish.

1. In the Command Palette, run **Rox → Check Lesson Setup**. It looks for installed programs and local Docker images. It makes no proof and downloads nothing.
2. Choose a language. You can return to this list of lessons with **Rox → Open Lessons…**. VS Code shows the steps in a walkthrough.
3. Choose **Read the question** and use its link to open the example. The source opens on the left. The lesson on the right gives you one action at a time.
4. Click **Prove the original**. Read the question and the line under **Given**. Expand **Statement and assumptions** to see the record supplied by the engine.
5. Use the next button to make one unsaved edit. Try to predict the failing input before you ask for it. Repair the expression, then click **Replay the original proof**.

![The Rust walkthrough in a clean VS Code profile. Each link asks Rox to perform one step.](docs/book/screens/walkthrough.png)

The six ticks record your progress through an exercise. One of them records that you found a failure. A tick on that step is good news about your investigation.

To see all four starting points at once, run **Rox → Show Four Examples** in a separate window. Look for a division, a price list, an index and a shift. For each one, decide what you would want to know before you trusted it.

![The four example files in VS Code. Rust and Blood are above OxCaml and C++.](docs/book/screens/grid.png)

The examples are disposable copies. The lesson sends the current draft to Rox in a separate folder alongside a copy of the project. It keeps the original evidence apart from the evidence of the edit. A further edit clears the result on the screen. If you type something else, undo it to continue. The lesson won't write over your text.

Each lesson checks one named claim. To experiment with another change, copy the whole project from `examples/lessons` in the matching Rox sources into a new working directory. Use the project commands in the chapter on Rat. Outside these exercises, inspect programs and build scripts before letting tools run them.

## The local tools

The [installation chapter](#install-the-four-toolchains) lists the programs for each lesson. The setup check shows which tools are missing on your computer. Select a missing item to go directly to its instructions.

A missing tool says nothing about the function. The Rust command `rox setup` can download a prover. **Rox: Check Lesson Setup** only inspects the local tools, including the version reported by the Blood launcher.

# Rust · Split a bill

Suppose the last guest cancels a reservation. An empty table should cost each guest zero. The caller supplies a number of cents and a number of guests. Both are unsigned 32-bit integers.

```rust
/// Whole cents per guest. With no guests, nobody pays.
pub fn share(cents: u32, guests: u32) -> u32 {
    if guests == 0 {
        return 0;
    }
    cents / guests
}
```

Open **Rust · Split a bill**. The division is safe because the only path to it excludes zero. Prove the original. Read the claim `share_safe` and its assumptions. The proof covers every input of these types in Rattle's build, with overflow checks and debug assertions enabled and a panic set to abort the program.

Choose **Change the guard to 1**. A table with nobody at it now reaches the division. The file on disk still has a zero. Choose **Check and run the example**.

![Rox shows the failing Rust call and the line that divided by zero. The edited guard is still in the editor.](docs/book/screens/rust.png)

There are two pieces of evidence. First, the proof that `share` never panics remains open. Then Rox runs the exact built-in example with `rustc`. Here the call `share(0, 0)` reached line 6. Even zero cents divided by zero is an error. The lesson will run only this particular edited program.

Choose **Repair the edit** and **Replay the original proof**. Now ask a different question. If you split 100 cents among three people, how many cents are left over? The function returns 33. The safety proof leaves the fate of the last cent up to you.

# OxCaml · Price a delivery

An order below $50 costs $4.99 to deliver. An order of exactly $50 ships free. The program uses cents throughout.

```ocaml
let valid subtotal = 0 <= subtotal

let standard subtotal fee =
  if subtotal >= 5000 then fee = 0 else fee = 499

let quote subtotal =
  if subtotal < 5000 then 499 else 0
  [@@vox.requires valid]
  [@@vox.ensures standard]
```

The customer sees the result of `quote`. The rule `standard` spells out the price list. `valid` admits every nonnegative subtotal that fits in an `int`. On the machine in this example an `int` has 63 bits. Read the rule before reading the implementation. In particular, decide which side of the boundary owns the order of exactly 5000.

Prove the original. Choose **Raise the cutoff to 5001**, leaving `standard` alone. Ask for the counterexample.

![Vox finds the boundary order. The edited quote charges 499 cents while the price list promises free delivery.](docs/book/screens/oxcaml.png)

Vox tries `standard(5000, 499)` in its model. The first branch applies and requires a fee of zero. This counterexample comes from Vox. After you put 5000 back, the replay uses both AnTT kernels to check the proof again.

Try explaining to a colleague why changing both occurrences of 5000 might produce a green proof. Which change would you ask the owner of the price list to approve?

# Blood · Wrap a ring index

A cursor moves through a circular buffer. The last position is followed by the first. Number the positions from zero.

```blood
pub fn next(i: u32, size: u32) -> u32
    requires i < size
    ensures { j => j < size }
{
    if i + 1 < size { i + 1 } else { 0 }
}
```

`requires` limits the calls in the proof. For an empty ring there is no unsigned `i` below `size`. For a nonempty ring the current position is at most `size - 1`. Adding one still fits in `u32`, even when `size` is the largest value of that type.

`ensures` promises that the returned position `j` is in the ring. It says less than you might think. A function that always returns zero would keep this promise. To check that the cursor really advances, you would need a stronger rule.

Prove the original. Choose **Allow equality**. That one extra character lets the new position equal the size. Ask Box for a counterexample.

![With position 0 and size 1 the edited expression leaves the ring. Both kernels check the counterexample.](docs/book/screens/blood.png)

For `i = 0` and `size = 1`, the new test is `1 <= 1`. The function returns 1. The only legal position was 0. Both kernels check this failure in Box's model. We rely on Box to translate Blood faithfully.

Repair the edit and replay the original proof. Choose **Try reserved**. This function asks whether a name begins with `"ring"`. Box cannot translate `starts_with` in this example. Its answer is **unknown**. We still have the proof about `next`. We have learned nothing about the correctness of `reserved`.

![All six steps for next are complete. The separate question about reserved stays open because Box cannot translate starts_with.](docs/book/screens/unknown.png)

Blood's own **Verify** action and **Box → Prove Blood Function with AnTT** are separate tools. The latter works on a saved file. The lesson uses a project snapshot to let you try the unsaved edit.

# C++ · Pack the same key

Suppose one program writes a key and another program reads it. They agree to put two 32-bit words into one 64-bit key, the first word in the upper half. Safe code on both sides can still put the dividing line in different places.

The C++ function `FK::under` first widens `row` and then moves it 32 bits to the left.

```cpp
static unsigned long long under(unsigned row, unsigned sub) {
    return (static_cast<unsigned long long>(row) << 32) | sub;
}
```

Blood's `words.pair` builds its key with the expression `(a.to_u64() << 32) | b.to_u64()`. Lox supplies the C++ model. Box translates the Blood side. The companion specification relates the two representations one bit at a time.

Prove `pair_is_under`. The question is whether both models produce the same key for the same two words. Keep Blood fixed. Choose **Shift by 31** and ask for the counterexample.

![On inputs 1 and 0, Blood returns 4294967296 and C++ returns 2147483648 in the two models.](docs/book/screens/cpp.png)

A single set bit in the high word does all the work. Shifting 1 by 32 gives 4,294,967,296. Shifting it by 31 gives 2,147,483,648. The low word is zero, so it leaves both numbers alone. The two kernels check this disagreement.

Repair the edit and replay. The lesson proves agreement for this reviewed pair of models on the stated target. It leaves the rest of the translation unit, standalone C++ safety, other compilers and any actual network protocol outside its scope.

![With the shift back at 32, Rat replays the original proof through both kernels.](docs/book/screens/cpp-replay.png)

# Who approved that rule?

A shipping clerk and a programmer can look at the same green proof and disagree about the price of delivery. The proof answers a question about the price list in the program. The clerk knows which price list the business agreed to.

An agent can suggest a rule from an implementation, try a proof, and tell you which cases are open. Ask to see the rule before accepting the change. Suppose the original rule says `result > n`. A replacement that says `result >= n` admits one more answer, `n` itself. A proof of the replacement could be perfectly valid.

## Look at both versions

Use a copy of `examples/lessons/oxcaml` in a folder called `project`. For this exercise you need the [project tools](#prove-a-project-again). Open `project/postage/rate.ml` in VS Code. The lessons themselves never approve a statement.

1. Run **Rox → Check Project Claims**. Select **Review Project Claim…**. Read the statement, its assumptions and the target. Open the source and any hand-written specification or proof. Choose **Approve statement** if it expresses the requirement.
2. Use **Export Approved Project Statements…** to save `approvals.json` in the parent of `project`. The export records the path to the project. Keep this copy safe. **Compare with approval file…** can read a trusted export from somebody else. That export contains the statements and their digests. It cannot recreate another person's entire source file.
3. In `postage/rate.ml`, change **both** occurrences of 5000 to 5001. Leave the edit unsaved. Run **Compare File with Project Approval…**. Rox keeps a local copy of each reviewed input. You can compare a draft before it compiles.

![On the left, free shipping begins at 5000. On the right, the proposed price list and implementation both move the threshold to 5001.](docs/book/screens/review.png)

Look at line 4 first. The shop has changed its promise. Now look at line 7. The programmer has kept the new promise. The customer with a $50 order will pay $4.99 more. The annotation on line 9 has stayed exactly the same.

Save the edit and check the project again. The proof passes and the review changes. Choose **Review Project Claim…**, then **Compare approved ↔ current**. This time the two panes compare the statements. Vox has included the definition of `standard`, so you can see the new threshold there too. For another rule, ask which inputs have become ineligible and which outputs have become acceptable.

[Prakalp Choubey](https://x.com/ChoubeyPrakalp) asked whether reviewers would have to read a raw JSON diff to see how a promise had changed. Their question led to the side-by-side view.

## Give the agent a boundary

Keep the export, the check command and the choice of tools under the reviewer's control. Suppose a trusted checkout supplies `approvals.json` and the project under review has its manifest at `project/rox.toml`. From the parent directory, run the full check.

```sh
rox check project --require-reviewed approvals.json --json
```

For this job, leave off `--claim` and `--file`. They select part of the work. `--require-reviewed` needs a matching approval for every selected claim.

Here is what the command returned for the postage project. We kept the same approval file for both checks and saved the edit before running the second.

| Free shipping begins at | Rat (`run.exit`) | Review | Rox (`exit`) |
|---|---|---|---|
| 5000 cents | 0 | approved | 0 |
| 5001 cents | 0 | changed | 1 |

A missing answer or invalid evidence gives 2. Make the job required if the change must wait for both proof and approval.

The baseline is part of the review. Regenerating it from the same proposal would let the author move the goal. There is a further limit. An engine can refer to a type or a definition by name. If the meaning of that name changes while the printed statement stays the same, the approval may survive. Review the definition too.

# What Rat keeps

Rat is a package manager and a runner. A package in the Den has a name, a version and a history. A local project check has a selection of claims, the inputs that were read, the tools that ran and the evidence they produced. You can use Rat for either job independently.

## Ask about a package

These examples follow Rat `ed601a8` on 29 December 2026. Package versions, results and counts change. The published [Rat 0.3.0](https://github.com/querygraph/rat/releases/tag/v0.3.0) predates `claims` and scripts. The Rat bundled with Rox also reports version 0.3.0. Check the commit in `contents.json` before using these commands.

```sh
rat search zlib
rat info zlib
rat info rox:httparse
rat info blood:blean_nat
rat info script:lean_checks
```

Try to answer three questions as you read. Who did the proving? Which version did they check? What is left open?

* **`zlib` 0.1.0.** The publisher proved the Rattle package. The Den proved it again. Rat showed three runs between 26 and 29 December, with the versions used for each run.
* **`rox:httparse`.** Rox read 93 Rust functions. It reported 0 safe without qualifications, 67 safe if the parts set aside are safe, and 32 that never panic. Those categories can overlap. The package as a whole was still marked unproved.
* **`blood:blean_nat`.** Blood discharged all 48 overflow and bounds checks in advance. Two postconditions were checked at run time. Neither had a proof.
* **`script:lean_checks`.** Rat showed the script's digest and its unproved status. `rat script NAME@VERSION` prints the chosen text without executing it. Read a script before you decide to run it.

At the time of writing the Den was repeating the proofs of 26 Rattle packages every night. All 26 had passed. The Den requires every module of a Rattle package to be proved. Rust crates and Blood packages may arrive with unfinished work. They and scripts retain their supplied reports. The nightly Rattle runs do not include them. The Den had no OxCaml or C++ packages and no local `rat claims` results.

The Den's signature identifies the files and results its keeper published. A signature by itself tells you nothing about whether a theorem holds.

## Make a Rattle package

Try this in a fresh parent folder when you are ready for the toolchain download. The first build can fetch a 158 MB prover that takes about 1.4 GB unpacked. Rat runs the build in an x86-64 Linux container.

```sh
rat new hello --bin
cd hello
rat add zlib
rat prove
rat test
rat run
```

While editing, `rat prove --only NAME` can answer a smaller question quickly. Run `rat prove` for the full project before you report that it passed.

## Prove a project again

Try this with the same postage project that you saw in the editor. Use the bundled commands and a writable copy of `examples/lessons/oxcaml`. The folder has a `rox.toml` and a `postage` subfolder. The manifest names the function and the claim.

```toml
format = "rox-project-1"

[[unit]]
name = "quote"
engine = "vox"
source = "postage/rate.ml"
symbol = "quote"

[[claim]]
name = "quote_standard"
owner = "vox"
kind = "contract"
units = ["quote"]
```

The lesson chooses its tools automatically. In a terminal, `ROX_RAT` tells Rox which Rat to use. Rat reads engine paths from the file named by `RAT_ENGINES` or, by default, `~/.config/rat/engines.toml`.

For a first run, set the shell variable `TOOLS` to the absolute path of the installed Rox 0.3.0 extension folder. In VS Code, **Developer: Open Extensions Folder** shows where the extensions live. Look for the three subfolders `rox`, `rat` and `vox` there. The following commands use the OxCaml switch from [the local setup](#the-local-tools) and create a temporary configuration just for this shell. They leave your usual engine file alone.

```sh
export PATH="$TOOLS/rox/tool/bin:$TOOLS/rat/tool/bin:$PATH"
export ROX_RAT="$TOOLS/rat/tool/bin/rat"
export RAT_ENGINES="$(mktemp -d)/engines.toml"
cat > "$RAT_ENGINES" <<EOF
[vox]
program = "$TOOLS/vox/tool/bin/vox"
[vox.env]
PATH = "$HOME/.opam/5.4.0+ox/bin:$PATH"
VOX_ANTT_IMAGE = "$TOOLS/vox/tool/vox-antt-linux-amd64.tar.gz"
EOF
```

For a project opened outside a lesson, VS Code also needs to know where Rat can find Vox. If you already have a Rat engine file, check its `[vox]` and `[vox.env]` sections. Otherwise you can reuse the file above by starting a fresh editor process from this shell.

From the directory that contains `rox.toml`, keep the evidence outside that directory.

```sh
rox list-claims .
rat claims prove . --out ../postage-proof
rat claims replay . --out ../postage-proof
```

The first command lists the claim as JSON. The first lines from the two Rat commands tell you what happened to the evidence.

```text
proved  quote_standard  (fresh)  postage/rate.ml:6
proved  quote_standard  (replayed)  postage/rate.ml:6
```

Now change the implementation to `subtotal < 5001`. Leave the price list at 5000. Run the same replay command.

```text
stale  quote_standard
stale: postage/rate.ml  (quote_standard)
```

The replay returned 2. The old proof no longer applies. You still need to find out whether the new program is wrong.

```sh
rat claims check . --out ../postage-edit
```

This check returned 1. Look for `refuted` and the order of 5000 cents. Restore the implementation and replay `../postage-proof` again. The replay should return 0. The two evidence directories let you keep the working proof while you investigate the failed edit. We compared all eight files in `postage-proof` before and after this exercise. Every byte stayed the same.

| Command | What it asks Rat to do |
|---|---|
| `check` | Keep answers whose files and tools still agree. Redo the others. |
| `prove` | Make fresh evidence for the entire selection. |
| `replay` | Recreate the evidence, compare it with the saved record and leave that record untouched. |

A zero exit means all selected claims were proved. Exit 1 means there is an answer and something remains unproved. Exit 2 means an answer is missing or the evidence fails a check.

## Give an agent the same exercise

Start with the repaired price calculation. Ask the agent to save a report as well as the evidence.

```sh
rox prove . --out ../baseline --json > ../before.json
```

Change just the implementation again. Run these commands one at a time.

```sh
rox check . --out ../edited --json > ../after.json
rox work ../after.json
rox compare ../before.json ../after.json
```

The first command returns 1 and still writes a report. The agent can read the open question with `work`. The comparison returns 1 too. It lists one lost proof, `quote_standard`, and names its old and new verdicts. Comparing reports does not run a prover.

Put 5000 back. Run `rox replay . --out ../baseline` to check the saved evidence against the repaired project. Look for `replayed` and the names of both checkers.

## When a compiler changes

A compiler is one of the inputs to a proof. If its identity changes, the old report still tells you about the old build. Run a fresh proof with the new tools and keep both records. Read the first failed claim before you decide whether to change the program, fix a translation or repair the proof.

How long should you allow? Start by timing `rat claims prove` on the whole selection. To give a sense of scale, here are the times we saw during the December 2026 rehearsal of the VS Code lessons on an Intel Mac with the tools already installed. Each row covers **one claim**. The middle column includes finding the counterexample and, in Rust, running the faulty program.

| Exercise | Original proof | Edited check | Replay after repair |
|---|---|---|---|
| Split a bill | 14 s | 45 s | 14 s |
| Price a delivery | 11 s | 6 s | 11 s |
| Wrap a ring index | 20 s | 17 s | 20 s |
| Pack the same key | 26 s | 23 s | 22 s |

The table measures four edits with the same compilers throughout. A compiler upgrade can invalidate work shared by many claims. Time that run separately and report how many claims were checked, how many answers were reused and which tools changed.

Does a failed proof stop the build? A required proof job blocks the change. A reporting job can leave compilation green while showing an open proof. Choose which policy the project needs, and protect the statement you intended to check. A smaller selection may be useful for diagnosis. The full check is the one to time and report after an upgrade.
