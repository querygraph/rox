#!/bin/bash
# Build Box from a checkout or an unpacked source archive without changing either.
set -euo pipefail
if [ "$#" -lt 2 ]; then
  echo "Usage: bash box/build-release.sh NEW_DIRECTORY TARGET [TARGET ...]" >&2
  exit 2
fi
root=$(cd "$(dirname "$0")/.." && pwd -P)
out=$1
shift
for target in "$@"; do
  case "$target" in
    x86_64-apple-darwin|aarch64-apple-darwin|x86_64-unknown-linux-musl) ;;
    *) echo "No Box release target $target" >&2; exit 2 ;;
  esac
done
mkdir "$out"
out=$(cd "$out" && pwd -P)
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
cd "$work"

# A path dependency outside the workspace can change Cargo's crate identity
# when a checkout moves. Keep both crates in one disposable workspace instead.
cp "$root/rust-toolchain.toml" .
for crate in box box-antt; do
  mkdir "$crate"
  cp -R "$root/$crate"/{Cargo.toml,src} "$crate/"
done
cp "$root/box/Cargo.lock" Cargo.lock
cat > Cargo.toml <<'TOML'
[workspace]
members = ["box", "box-antt"]
resolver = "3"

[profile.release]
overflow-checks = true
TOML

# Keep each compiler flag intact even in a folder with spaces.
printf -v CARGO_ENCODED_RUSTFLAGS '%s\x1f%s\x1f%s' \
  "--remap-path-prefix=$HOME=/home" "--remap-path-prefix=$work=/source" -Cstrip=symbols
export CARGO_ENCODED_RUSTFLAGS
export CARGO_TARGET_DIR="$work/target"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
if command -v shasum >/dev/null; then digest=(shasum -a 256); else digest=(sha256sum); fi
for target in "$@"; do
  cargo build --locked --release --bin box --target "$target" -j1
  mkdir "$out/$target"
  cp "$CARGO_TARGET_DIR/$target/release/box" "$out/$target/"
  "${digest[@]}" "$out/$target/box"
done
