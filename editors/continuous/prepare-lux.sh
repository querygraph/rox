#!/bin/bash
# Prepare a private native build from a specific Lux checkout. Leave the checkout untouched.
set -euo pipefail
if [ "$#" -ne 3 ]; then
  echo "Usage: bash prepare-lux.sh LUX_REPOSITORY PLATFORM NEW_FOLDER" >&2
  exit 2
fi
source_repo=$1
platform=$2
dest=$3
here=$(cd "$(dirname "$0")" && pwd -P)
root=$(cd "$here/../.." && pwd -P)
lux=412b30cc4ca82787148e7467e58b394a0a59168d
rats=4241c794a7a47012ce1758cffeaae2c4f7714269
patches=("$here/lux-bundled.patch")
case "$platform" in
  darwin-arm64|linux-x64) ;;
  darwin-x64) patches+=("$here/lux-intel.patch");;
  *) echo 'Expected darwin-arm64, darwin-x64 or linux-x64.' >&2; exit 2;;
esac
test "$(git -C "$source_repo" rev-parse --verify "$lux^{commit}")" = "$lux"
check_dependency() {
  local manifest=$1 lib=$2
  grep -Fqx "$lib = { git = \"https://github.com/querygraph/rats\", rev = \"$rats\" }" "$manifest" ||
    { echo "Expected $lib at $rats in $manifest" >&2; exit 1; }
}
check_lock() {
  local lock=$1 count=$2
  test "$(grep -Fc 'git+https://github.com/querygraph/rats?' "$lock")" -eq "$count"
  test "$(grep -Fxc "source = \"git+https://github.com/querygraph/rats?rev=$rats#$rats\"" "$lock")" -eq "$count"
}
check_dependency "$root/box-antt/Cargo.toml" rats-layout
check_dependency "$root/box-antt/Cargo.toml" rats-script
check_lock "$root/box-antt/Cargo.lock" 2
check_lock "$root/box/Cargo.lock" 2
mkdir "$dest"
git -C "$source_repo" archive "$lux" | tar -xf - -C "$dest"
cd "$dest"
# Avoid treating an output directory under the Rox tree as the outer Git checkout.
export GIT_CEILING_DIRECTORIES="$(cd .. && pwd -P)"
git apply --check "${patches[@]}"
git apply "${patches[@]}"
grep -Fq 'env::current_exe()?.with_file_name("ftlc")' src/main.rs
check_dependency Cargo.toml rats-layout
check_dependency Cargo.toml rats-flow
check_dependency Cargo.toml rats-script
check_lock Cargo.lock 3
echo "Prepared Lux $lux with Rats $rats for $platform."
