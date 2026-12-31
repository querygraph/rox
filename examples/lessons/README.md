# Four projects for Rox 0.3.0

Choose one [toolchain](https://github.com/querygraph/rox/blob/v0.3.0/INSTALL.md). The examples ZIP also includes the instructions in `INSTALL.md`. In a new, empty folder that you trust, run **Rox: Check Lesson Setup** in VS Code. Select your language. If the tools are ready, open the walkthrough and try the six steps. You can switch lessons with **Rox: Open Lessons…**.

Each walkthrough opens a disposable copy from the extension. The ZIP contains the same source for use in your own editor or terminal. The walkthrough marks one step complete when it finds a failure. The last step replays the original proof. Neither action approves the claim.

| Project | Claim | Change only this part | What to inspect |
| --- | --- | --- | --- |
| [Split a bill](rust/src/lib.rs) | `share_safe` | Change `guests == 0` to `guests == 1` | The proof leaves a panic open. The lesson runs the changed example under `rustc` with no guests. |
| [Price a delivery](oxcaml/postage/rate.ml) | `quote_standard` | Change `subtotal < 5000` to `subtotal < 5001` | The rule promises free delivery at 5000 cents. The code charges 499. |
| [Wrap a ring index](blood/ring/ring.blood) | `next_in_bounds` | Change `i + 1 < size` to `i + 1 <= size` | In a ring with one slot, index 0 advances to 1. |
| [Pack the same key](cpp/bridge/under.cpp) | `pair_is_under` | Change `<< 32` to `<< 31` | For 1 and 0, Blood returns 4,294,967,296 and C++ returns 2,147,483,648 in the models. |

**C++ target.** The installed walkthrough selects the target. The downloaded project uses `x86_64-linux` for Linux x86-64 and Intel Mac. For a separate project on Apple silicon, change the `target` in `cpp/rox.toml` to `"aarch64-macos"`. The ZIP includes `cpp-apple-silicon.toml` which you can copy over `cpp/rox.toml` before the first check. Leave the Rust target alone.

## Run the postage experiment in a terminal

Start in the directory containing this README. Use **Developer: Open Extensions Folder** in VS Code and locate the installed Rox 0.3.0 folder with the `rox`, `rat` and `vox` subfolders. Set `TOOLS` to its absolute path. These commands use the default OxCaml switch from the installation chapter and keep the configuration and proof files in a new temporary directory.

```sh
work=$(mktemp -d)
cp -R oxcaml "$work/project"
cd "$work"
export PATH="$TOOLS/rox/tool/bin:$TOOLS/rat/tool/bin:$PATH"
export ROX_RAT="$TOOLS/rat/tool/bin/rat"
export RAT_ENGINES="$work/engines.toml"
cat > "$RAT_ENGINES" <<EOF
[vox]
program = "$TOOLS/vox/tool/bin/vox"
[vox.env]
PATH = "$HOME/.opam/5.4.0+ox/bin:$PATH"
VOX_ANTT_IMAGE = "$TOOLS/vox/tool/vox-antt-linux-amd64.tar.gz"
EOF
rox list-claims project
rox prove project --out original --json > before.json
rox replay project --out original
```

Expect a proof of `quote_standard` and a successful replay. In `project/postage/rate.ml` change `subtotal < 5000` to `subtotal < 5001` inside `quote`. Keep `standard` as written. Save the file. Run these commands one at a time so you can inspect each exit status with `echo $?`.

```sh
rox replay project --out original
rox check project --out edited --json > after.json
rox work after.json
rox compare before.json after.json
```

Replay should report stale evidence and exit 2. The new check should exit 1. Look for the order of 5000 cents in the report. The comparison should identify the lost proof. Change `5001` back to `5000`, save and run `rox replay project --out original` again. It should exit 0.

## What the answers cover

* **Rust.** Rattle checks safety and panics in its own build and has known soundness gaps. The check says nothing about rounding the bill. Only the exact lesson edit can be run by the example button.
* **OxCaml.** The subtotal must be nonnegative. Vox translates the function to a model. Both AnTT kernels check a successful proof about that model.
* **Blood.** The function assumes `i < size`. Try `reserved` after replay to see a question Box cannot translate. The ring example comes from Box at `48e33f2` under Apache-2.0.
* **C++.** This exercise covers one reviewed pair of models, [words.pair](cpp/words/words.blood) and `FK::under`. The kernels check the proofs against the models. You rely on both translations.

For a separate exercise on weakening a statement and reviewing the difference, read [Who approved that rule?](https://github.com/querygraph/rox/blob/v0.3.0/GUIDE.md#who-approved-that-rule).
