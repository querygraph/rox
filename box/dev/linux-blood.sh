#!/bin/bash
# A local Blood for Box on an x86-64 Docker host. Build it once from the official archive.
# bash dev/linux-blood.sh prepare blood-0.0.29-linux-x86_64.tar.gz [OUTPUT_DIRECTORY]
# Without a directory it goes to ~/.local/share/rox/blood-VERSION. A second run keeps or repairs what the first one made.
set -euo pipefail

if [[ "${1:-}" == prepare ]]; then
  [[ $# == 2 || $# == 3 ]] || { echo "Expected an archive, and perhaps an output directory." >&2; exit 64; }
  archive=$2
  [[ -f "$archive" ]] || { echo "There is no file $archive." >&2; exit 1; }
  if command -v shasum >/dev/null; then actual=$(shasum -a 256 < "$archive")
  else actual=$(sha256sum < "$archive")
  fi
  case "$actual" in
    "0c5e90877eda2a174500dbe02f37b35b0c5e771a7e60919b3eb42cb517fd7e84  -") version=0.0.25 ;;
    "48d8559540831112ae35d5699db990eec5176566eee8e3ac29505fd34e62c1e6  -") version=0.0.26 ;;
    "6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b  -") version=0.0.28 ;;
    "9b79537d6096747979ea1d63d92a14aacd4a041ab8e1b4c6e8e74329ab421083  -") version=0.0.29 ;;
    *) echo "Expected the official Linux x86-64 archive of Blood 0.0.25, 0.0.26, 0.0.28 or 0.0.29." >&2; exit 1 ;;
  esac
  docker info >/dev/null 2>&1 || { echo "Docker does not answer. Start it, then run this again." >&2; exit 1; }
  dir=${3:-$HOME/.local/share/rox/blood-$version}
  mkdir -p "$dir"
  out=$(cd "$dir" && pwd)
  if [[ -e "$out/box-blood" || -e "$out/box-blood.image" ]]; then
    # Replace only what this script wrote.
    if ! head -2 "$out/box-blood" 2>/dev/null | grep -qF "# A local Blood for Box" ||
       ! grep -qxE "sha256:[0-9a-f]{64}" "$out/box-blood.image" 2>/dev/null; then
      echo "$out has other files named box-blood. Move them away or name another directory." >&2; exit 1
    fi
    if docker image inspect "$(cat "$out/box-blood.image")" >/dev/null 2>&1; then
      found=$("$out/box-blood" --version || true)
      if [[ "$found" != "blood $version "* ]]; then
        echo "$out has another version: ${found:-none that answers}. Name another directory for $version." >&2; exit 1
      fi
      # The launcher may come from an older Box.
      if ! cmp -s "$0" "$out/box-blood"; then
        cp "$0" "$out/box-blood.new" && chmod +x "$out/box-blood.new" && mv "$out/box-blood.new" "$out/box-blood"
        echo "Renewed the launcher."
      fi
      echo "$found is ready at $out/box-blood"
      exit 0
    fi
    echo "The image of $out/box-blood is gone from Docker. Building it again."
  fi
  # Only this prerequisite build needs a network. It receives no archive or project files.
  if [[ -z "${BOX_CLANG_IMAGE:-}" ]]; then
    echo "Building a local Linux image for Blood $version. Unless Docker has them already, this downloads Debian 13.8 from"
    echo "Docker Hub and Clang 19 from Debian. The finished image takes about 1.3 GB in Docker. Later calls use no network."
    BOX_CLANG_IMAGE=$(docker build --platform linux/amd64 -q - <<'DOCKER'
FROM debian:13.8
RUN apt-get -q update && DEBIAN_FRONTEND=noninteractive apt-get install -qy --no-install-recommends clang-19 libc6-dev git ca-certificates \
 && ln -s /usr/bin/clang-19 /usr/local/bin/clang && ln -s /usr/bin/clang++-19 /usr/local/bin/clang++ && rm -rf /var/lib/apt/lists/*
DOCKER
    )
  fi
  temp=$(mktemp -d)
  cleanup() {
    if [[ -s "$temp/container" ]]; then docker rm "$(cat "$temp/container")" >/dev/null || true; fi
    rm -rf "$temp"
  }
  trap cleanup EXIT
  docker run --platform linux/amd64 --pull=never --network=none --cidfile="$temp/container" -i "$BOX_CLANG_IMAGE" \
    sh -ec 'mkdir -p /opt/blood && tar -xzf - --no-same-owner -C /opt/blood && chmod +x /opt/blood/blood /opt/blood/blood-dev' < "$archive"
  id=$(docker commit "$(cat "$temp/container")")
  tag=rox-local-blood:$version-$(echo "$id" | cut -c8-19)
  docker image tag "$id" "$tag"
  cat "$0" > "$temp/box-blood"
  chmod +x "$temp/box-blood"
  echo "$id" > "$temp/box-blood.image"
  "$temp/box-blood" --version | grep -F "blood $version "
  mv -f "$temp/box-blood.image" "$temp/box-blood" "$out/"
  echo "Local image $tag"
  echo "Set BOX_BLOOD or box.blood to $out/box-blood"
  exit 0
fi

# Pass only the operations Box asks for. The compiler receives a copy of the package's visible Blood files.
usage() { echo "Use this program as BOX_BLOOD for a self-contained package." >&2; exit 64; }
if [[ $# -ge 4 && "$1" == --db && "$3" == --json ]]; then
  # Box AnTT requests an isolated store. Never mount or forward a host database.
  shift 3
  limit=115
  case "$1" in
    check) [[ $# == 2 && "$2" == . ]] || usage ;;
    map) [[ "$*" == "map . --kind=fn --names --all" ]] || usage ;;
    show)
      # Box asks who calls a function before it relies on its clause.
      names=("${@:2}")
      [[ "${2:-} ${3:-}" != "--callers --kind=all" ]] || { [[ $# == 4 ]] || usage; names=("$4"); }
      [[ $# -ge 2 && $# -le 65 ]] || usage
      for name in "${names[@]}"; do [[ "$name" =~ ^[a-zA-Z0-9_]+(\.[a-zA-Z0-9_]+)*$ ]] || usage; done ;;
    profile) [[ $# == 3 && "$2" == --prove && "$3" == . ]] || usage ;;
    test) [[ $# == 5 && "$2" == --engine && "$3" == vm && "$4" == -k && "$5" != -* ]] || usage ;;
    *) usage ;;
  esac
  set -- --db /tmp/box/store --json "$@"
else
  case "$*" in
    "--version") ;;
    "test --engine native --json"|"test --engine vm --json") limit=55 ;;
    "check --json"|"map . --sig --json"|"profile --prove . --json") limit=280 ;;
    *) usage ;;
  esac
fi
image=$(cat "$0.image")
[[ "$image" =~ ^sha256:[0-9a-f]{64}$ ]] || exit 1
run=(docker run --platform linux/amd64 --pull=never --rm --init --network=none --read-only --cap-drop=ALL
  --security-opt=no-new-privileges --user=10001:10001 --cpus=1 --memory=3g --pids-limit=160
  --tmpfs /tmp:rw,exec,size=2600m,nosuid,nodev,mode=1777 -e HOME=/tmp/box -e BLOOD_NO_VERDICT_CACHE=1 -e BLOOD_CALLS=off)
if [[ "$1" == --version ]]; then exec "${run[@]}" "$image" /opt/blood/blood --version; fi
[[ -f package.blood && ! -L package.blood ]] || { echo "Expected a saved package.blood." >&2; exit 1; }
project=$(mktemp)
trap 'rm -f "$project"' EXIT
find . ! -name . -name '.*' -prune -o -type f -name '*.blood' -print0 |
  COPYFILE_DISABLE=1 tar -cf "$project" --null -T -
"${run[@]}" -i "$image" timeout --kill-after=2 "$limit" sh -ec '
  export PATH=/opt/blood:$PATH
  mkdir -p "$HOME/.blood/toolchains" "$HOME/.blood/bin" "$HOME/project"
  ln -s /opt/blood "$HOME/.blood/toolchains/v$(/opt/blood/blood --version | cut -d " " -f 2)"
  ln -s /opt/blood/blood "$HOME/.blood/bin/blood"
  cd "$HOME/project"
  tar -xf -
  if [ "$1" = --db ]; then
    mkdir -p "$2"
    # Each call starts fresh. Populate this store from the same files before asking for a definition.
    if [ "$4" = show ]; then blood --db "$2" --json check . > /dev/null; fi
  fi
  exec blood "$@"
' sh "$@" < "$project"
