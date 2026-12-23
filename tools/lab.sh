#!/usr/bin/env bash
# The private container that proves the functions.
#   tools/lab.sh start      create it, with Rattle mounted read-only
#   tools/lab.sh run CMD    copy this folder in, then run CMD there
# The folder is copied because Colima shares only some folders of the Mac.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
case ${1:-} in
start)
  docker run -d --init --name rox-lab --platform linux/amd64 --cpus 12 --memory 32g \
    -v "$(dirname "$here")/rattle":/src/rattle:ro -v rox-lab-cache:/root/.cache debian:13.8 sleep infinity
  docker exec rox-lab bash -c 'mkdir -p /src/rox && apt-get update -qq &&
    apt-get install -yqq curl ca-certificates gcc g++ libc6-dev python3 git xz-utils >/dev/null 2>&1 &&
    curl -fsSL -o /usr/local/bin/bazel https://github.com/bazelbuild/bazelisk/releases/latest/download/bazelisk-linux-amd64 &&
    chmod +x /usr/local/bin/bazel' ;;
run)
  shift
  tar -C "$here" --exclude .git --exclude results --exclude target --exclude _build --no-xattrs -cf - . | docker exec -i rox-lab tar -C /src/rox -xf - --no-same-owner
  docker exec -w /src/rox rox-lab "$@" ;;
*) sed -n 2,5p "$0"; exit 2 ;;
esac
