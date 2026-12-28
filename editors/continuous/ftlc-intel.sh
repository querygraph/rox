#!/bin/bash
# FTLC 0.4.24 has no Intel macOS executable. Lox checks a single x64 Linux
# translation unit here. The real FTLC writes its usual dependency records
# with the original absolute paths. No project directory is mounted.
set -euo pipefail
umask 077
fail() { printf '%s\n' "Lox FTLC: $*" >&2; exit 2; }
bin=$(cd -P "$(dirname "$0")" && pwd)
compiler=$bin/ftlc-x64-linux
expected=7244508f1d3121e284c6c90a952976ba20c1e3168bf7337dc977af154bb9aa7c
archive=$bin/../../../vox/tool/vox-antt-linux-amd64.tar.gz
layer=sha256:3dd03629a8f8903a0cfb1ab12579dc3ad9ed61d02e6adc1a16690d1c9fa6e80f
image=vox-antt:3dd03629a8f8903a0cfb
socket=${DOCKER_HOST:-$(docker context inspect --format '{{.Endpoints.docker.Host}}')}
[[ "$socket" = unix:///* ]] || fail 'select a local Docker socket.'
unset DOCKER_CONTEXT
docker_local() { docker --host "$socket" "$@"; }
if ! docker_local image inspect "$image" >/dev/null 2>&1; then
  tags=$(docker_local image ls --quiet --no-trunc "$image")
  [[ -z "$tags" ]] || fail 'cannot confirm the local Vox checker.'
  [[ -f "$archive" ]] || fail 'load the portable Vox AnTT image first.'
  [[ "$(shasum -a 256 < "$archive")" == '9eed10cb494f9a5b7b0c7551765ea4f341ee1efc4f582ee9faee5582cc852dc3  -' ]] || fail 'wrong Vox archive.'
  docker_local image load --quiet --input "$archive" >&2
fi
id=$(docker_local image inspect --format '{{.Id}}' "$image")
[[ "$id" =~ ^sha256:[0-9a-f]{64}$ ]] || fail 'invalid checker image ID.'
[[ "$(docker_local image inspect --format '{{.Os}} {{.Architecture}} {{join .RootFS.Layers ","}}' "$id")" == "linux amd64 $layer" ]] || fail 'unexpected checker image.'
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/tree/tmp"
cp "$compiler" "$work/tree/tmp/ftlc"
chmod 755 "$work/tree/tmp/ftlc"
[[ "$(shasum -a 256 < "$work/tree/tmp/ftlc")" == "$expected  -" ]] || fail 'unexpected FTLC digest.'
out=
input=
count=0
copy_input() {
  local file=$1 header name
  [[ -f "$file" && ! -L "$file" ]] || fail "expected a regular C++ input at $file"
  [[ "$file" == "$base/"* ]] || fail 'keep quoted includes within the translation unit folder.'
  [[ ! -e "$work/tree$file" ]] || return 0
  count=$((count+1))
  (( count <= 1024 )) || fail 'too many local headers.'
  mkdir -p "$(dirname "$work/tree$file")"
  cp "$file" "$work/tree$file"
  if grep -E '^[[:space:]]*#[[:space:]]*(include|include_next|import)[[:space:]]*[^"[:space:]]' "$work/tree$file" >/dev/null; then
    fail 'Intel preview supports local quoted includes only. Use a native FTLC build for system headers.'
  fi
  while IFS= read -r header; do
    [[ -n "$header" && "$header" != /* && "$header" != *$'\n'* ]] || fail 'unsupported header path.'
    name="$(dirname "$file")/$header"
    [[ -f "$name" ]] || continue
    name="$(cd -P "$(dirname "$name")" && pwd)/$(basename "$name")"
    copy_input "$name"
  done < <(sed -nE 's/^[[:space:]]*#[[:space:]]*include[[:space:]]*"([^"]+)".*/\1/p' "$work/tree$file")
}
usage() { fail 'Intel preview supports Lox single-file assessment and model extraction only.'; }
if [[ $# == 1 && "$1" == --version ]]; then
  args=(--version)
else
  [[ $# -ge 4 && "$1" == -std=c++23 && "$2" == -O3 ]] || usage
  mode=$3
  shift 3
  case "$mode" in -c|-E|-fsyntax-only) ;; *) usage ;; esac
  args=(-std=c++23 -O3 "$mode")
  if [[ "$1" == -x ]]; then
    [[ $# -ge 3 && "$2" == c++ ]] || usage
    args+=(-x c++)
    shift 2
  fi
  input=$1
  shift
  case "$input" in
    -) cat > "$work/tree/tmp/input" ;;
    /private/*|/Users/*|/Volumes/*|/tmp/*)
      base=$(cd -P "$(dirname "$input")" && pwd)
      [[ "$base/$(basename "$input")" == "$input" ]] || fail 'expected a canonical input path.'
      copy_input "$input" ;;
    *) usage ;;
  esac
  args+=("$input")
  if [[ "$mode" == -c ]]; then
    [[ $# == 2 && "$1" == -o && "$2" == /* && ! -e "$2" && ! -L "$2" ]] || usage
    out=$2
    args+=(-o /tmp/unit.o)
    shift 2
  fi
  [[ $# == 0 ]] || usage
fi
# The checker image already distributed for the two AnTT kernels has the
# shell and tar we need. Run the compiler in its own empty container.
(cd "$work/tree" && find . -type f -print0 | COPYFILE_DISABLE=1 tar -cf - --null -T -) |
  docker_local run --rm -i --init --platform linux/amd64 --pull=never --network none --cap-drop ALL \
    --read-only --security-opt=no-new-privileges --user 10001:10001 --cpus=1 --memory=2g --pids-limit=64 \
    --tmpfs /tmp:rw,exec,nosuid,nodev,mode=1777,size=384m --tmpfs /Users:rw,nosuid,nodev,mode=1777,size=128m \
    --tmpfs /private:rw,nosuid,nodev,mode=1777,size=128m --tmpfs /Volumes:rw,nosuid,nodev,mode=1777,size=128m \
    --workdir / --entrypoint /bin/sh "$id" -ec '
      tar xf -
      if [ -f /tmp/input ]; then /tmp/ftlc "$@" </tmp/input
      else /tmp/ftlc "$@"; fi
      if [ -f /tmp/unit.o ]; then cat /tmp/unit.o; fi
    ' sh "${args[@]}" > "$work/result"
if [[ -n "$out" ]]; then
  [[ -s "$work/result" ]] || fail 'FTLC produced no unit.'
  (set -C; cat "$work/result" > "$out")
else
  cat "$work/result"
fi
