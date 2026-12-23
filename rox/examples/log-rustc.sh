#!/bin/sh
# Note each rustc command of a build, for leaves.rs: ROX_LOG=FOLDER RUSTC_WRAPPER=./log-rustc.sh cargo build --target x86_64-unknown-linux-gnu
case " $* " in *" --crate-name ___ "*|*" -vV "*) exec "$@";; esac
f="$ROX_LOG/$(printf '%s' "$*$CARGO_MANIFEST_DIR" | shasum | cut -c1-20).args"
{ env | grep -E '^(CARGO|OUT_DIR)' | grep -v '^CARGO_REGISTR' ; echo "--"; shift; for a in "$@"; do printf '%s\n' "$a"; done; } > "$f"
exec rustc "$@"
