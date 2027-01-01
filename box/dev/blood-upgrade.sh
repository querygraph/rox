#!/bin/bash
# The steps of taking a new Blood into Box, so that the same is done each time. Blood has a new version almost daily.
#
#   bash dev/blood-upgrade.sh fetch 0.0.29 [linux-x86_64|linux-arm64|macos-arm64] [FOLDER]
#   bash dev/blood-upgrade.sh answers 0.0.29          with BOX_BLOOD set to a Blood of that version
#   bash dev/blood-upgrade.sh library OLD-BLOOD NEW-BLOOD [FOLDER]
#   bash dev/blood-upgrade.sh places 0.0.28
#
# In this order:
#  1. `fetch` downloads the official archive with `gh` and checks it against the release's SHA256SUMS.txt. It is the only
#     step that uses a network. Read the release notes and UPGRADE.md that come with it.
#  2. Where Blood runs in Docker (an Intel Mac): add the checksum that `fetch` prints to dev/linux-blood.sh, then
#     `bash dev/linux-blood.sh prepare ARCHIVE` and set BOX_BLOOD to the launcher it names. Elsewhere install the archive
#     as Blood's own notes say, and set BOX_BLOOD to that `blood`.
#  3. `answers` records what this Blood says about the samples in tests/samples that have answers of earlier versions,
#     and says where an answer differs in form from the one of the version before. It cuts Blood's own library out of
#     `map.json` and notes in `map-VERSION.txt` what it cut. Then the registry's own checker has to write
#     `report-VERSION.txt` for each sample from these answers: another program than Box, so ask who runs the registry.
#  4. `library` compares the text of every function of Blood's library between two versions, and lists the changed ones
#     among those that Box knows by hand. Read each of these in both versions: Box relies on where they can trap.
#  5. Name the version in `TRIED` (src/verdicts.rs) and in `checked` (../box-antt/src/package.rs). Two more programs read
#     a whole report of a proof and want the version by its number: ../rox/src/companion.rs and ../editors/box/antt.ts.
#     Their tests read a whole report that Box wrote with the new Blood, so keep one:
#       box-antt build ../box-antt/examples/search --out DIR --only mid       then copy DIR/report.json to
#                                                                         ../box-antt/tests/reports/mid-VERSION.json
#     Run, with BOX_BLOOD set:
#       cargo test --locked                                              here: the kept answers
#       cargo test --locked --test all -- --ignored live_blood           here: the real compiler on the samples
#       cargo test --locked --lib                                        in ../box-antt
#       cargo test --locked --release --test live -- --ignored --test-threads=1     in ../box-antt: both kernels
#       cargo test --locked                                              in ../rox: its reader of Box's reports
#       node --test --test-concurrency=1 editors/box/test/*.test.ts      in ..: the editor's, with BOX_PROGRAM as RELEASE.md says
#     A version stays in these lists only as long as the tests pass with it.
#  6. `places` lists where the documents, the code and the tests name the version before, also inside a pattern such as
#     `0\.0\.2[56]`, to be read and changed by hand.
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
samples=$here/tests/samples
usage() { sed -n '2,7p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 64; }
sum() { if command -v shasum >/dev/null; then shasum -a 256 "$@"; else sha256sum "$@"; fi; }
number() { [[ "$1" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "Expected a version such as 0.0.29, found $1." >&2; exit 64; }; }
# What a Blood answers in the folder it is run in, with the store that Box's own questions use.
blood() { "${BOX_BLOOD:?Set BOX_BLOOD to the Blood to ask.}" "$@"; }

case "${1:-}" in
fetch)
  [[ $# -ge 2 && $# -le 4 ]] || usage
  number "$2"
  version=$2; kind=${3:-linux-x86_64}; to=${4:-$HOME/.cache/unirox/blood-$version}
  case "$kind" in linux-x86_64|linux-arm64|macos-arm64) ;; *) usage ;; esac
  archive=blood-$version-$kind.tar.gz
  mkdir -p "$to"
  [[ ! -e "$to/$archive" ]] || { echo "$to/$archive is there already. Move it away to fetch it again." >&2; exit 1; }
  gh release download "v$version" -R anomalyco/blood -p "$archive" -p SHA256SUMS.txt -p UPGRADE.md -p api-diff.txt -D "$to"
  wanted=$(awk -v name="$archive" '$2 == name { print $1 }' "$to/SHA256SUMS.txt")
  found=$(sum "$to/$archive" | cut -d ' ' -f 1)
  [[ -n "$wanted" && "$wanted" == "$found" ]] || { echo "$archive has the checksum $found, and the release says ${wanted:-nothing}." >&2; exit 1; }
  echo "$to/$archive is the release's file. For dev/linux-blood.sh:"
  echo "    \"$found  -\") version=$version ;;"
  ;;

answers)
  [[ $# == 2 ]] || usage
  number "$2"
  version=$2
  command -v jq >/dev/null || { echo "This step needs jq." >&2; exit 1; }
  line=$(blood --version)
  [[ "$line" == "blood $version "* ]] || { echo "BOX_BLOOD is $line, and not $version." >&2; exit 1; }
  echo "$line" > "$samples/blood-$version.txt"
  note=$samples/map-$version.txt
  : > "$note.rows"
  cut="" count=""
  for folder in "$samples"/*/; do
    sample=$(basename "$folder")
    # Only samples with more than the first kept version are recorded anew.
    before=$(ls "$folder/answers" | grep -v "^$version\$" | sort -t . -k 1,1n -k 2,2n -k 3,3n | tail -1)
    [[ $(ls "$folder/answers" | grep -vc "^$version\$") -gt 1 ]] || continue
    work=$(mktemp -d)
    cp "$folder"/*.blood "$work/"
    to=$folder/answers/$version
    rm -rf "$to"; mkdir -p "$to"
    for pair in "check:check --json" "map:map . --sig --json" "profile:profile --prove . --json" "test-native:test --engine native --json" "test-vm:test --engine vm --json"; do
      name=${pair%%:*}; words=${pair#*:}
      status=0
      # shellcheck disable=SC2086
      (cd "$work" && blood $words) > "$to/$name.json" 2> "$work/$name.err" || status=$?
      echo "$name $status" >> "$to/exit.txt"
    done
    own=$(cd "$work" && ls ./*.blood | sed 's|^\./||' | jq -R . | jq -sc .)
    rm -rf "$work"
    # The package's entries stay, and the first two of the library, so that the answer still shows that Blood lists it.
    whole=$to/map.json
    theirs=$(jq -c --argjson own "$own" '[.sigs[] | select(.file as $f | $own | index($f) | not)]' "$whole")
    printf '    %-8s %s %s\n' "$sample" "$(sum < "$whole" | cut -d ' ' -f 1)" "$(wc -c < "$whole" | tr -d ' ')" >> "$note.rows"
    count=$(jq length <<< "$theirs"); cut=$(sum <<< "$theirs" | cut -d ' ' -f 1)
    jq -c --argjson own "$own" '.sigs |= (map(select(.file as $f | $own | index($f))) + (map(select(.file as $f | $own | index($f) | not))[0:2]))' "$whole" > "$whole.cut"
    mv "$whole.cut" "$whole"
    # How this differs from the version before: statuses, and the names of the fields.
    shape() { jq -r '[paths(scalars) | map(if type == "number" then "[]" else . end) | join(".")] | unique | .[]' "$1"; }
    said="$sample: $(tr '\n' ' ' < "$to/exit.txt")"
    cmp -s "$to/exit.txt" "$folder/answers/$before/exit.txt" || said="$said| statuses differ from $before"
    for name in check map profile test-native test-vm; do
      fields=$(diff <(shape "$folder/answers/$before/$name.json") <(shape "$to/$name.json") | grep '^[<>]' | tr '\n' ' ' || true)
      [[ -z "$fields" ]] || said="$said| $name has other fields than in $before: $fields"
    done
    echo "$said"
  done
  {
    echo "Blood $version lists its own library in \`map . --sig --json\`: $count signatures in files that are not the package's."
    echo "The kept \`map.json\` of each sample has those of the package and the first two of the library. dev/blood-upgrade.sh cut out the others."
    echo "SHA-256 of the library's signatures as \`jq -c\` writes them in one array, from the last sample below:"
    echo "    $cut"
    echo "SHA-256 and bytes of each whole answer as Blood wrote it:"
    cat "$note.rows"
  } > "$note"
  rm -f "$note.rows"
  echo "Wrote $samples/blood-$version.txt and $note. The registry's checker has yet to write report-$version.txt for each sample."
  ;;

library)
  [[ $# == 3 || $# == 4 ]] || usage
  command -v jq >/dev/null || { echo "This step needs jq." >&2; exit 1; }
  to=${4:-$(mktemp -d)}
  mkdir -p "$to"
  project=$(mktemp -d)
  printf 'Package {\n    name: "upgrade"\n    version: "0.0.1"\n    caps: []\n}\n' > "$project/package.blood"
  printf 'namespace upgrade\n\npub fn same(n: u64) -> u64 {\n    n\n}\n' > "$project/upgrade.blood"
  # Every function with its text, 64 names at a time. A launcher of dev/linux-blood.sh starts a container for each call.
  # That is slow for two hundred calls, so one container of its image answers them all, without a network.
  texts() {
    local program=$1 out=$2 box="" store
    store=$(mktemp -d)
    ask() { (cd "$project" && "$program" --db "$store" --json "$@"); }
    if [[ -f "$program.image" ]]; then
      box=box-upgrade-$$-$RANDOM
      docker run -d --init --name "$box" --platform linux/amd64 --pull=never --network=none --cap-drop=ALL --cpus=1 --memory=3g \
        -e HOME=/tmp/box -e BLOOD_NO_VERDICT_CACHE=1 -e BLOOD_CALLS=off "$(cat "$program.image")" sleep 7200 > /dev/null
      (cd "$project" && COPYFILE_DISABLE=1 tar -cf - package.blood upgrade.blood) | docker exec -i "$box" sh -ec '
        mkdir -p /tmp/box/.blood/toolchains /tmp/box/.blood/bin /tmp/box/project
        ln -s /opt/blood "/tmp/box/.blood/toolchains/v$(/opt/blood/blood --version | cut -d " " -f 2)"
        ln -s /opt/blood/blood /tmp/box/.blood/bin/blood
        cd /tmp/box/project && tar -xf - --no-same-owner'
      ask() { docker exec -w /tmp/box/project -e PATH=/opt/blood:/usr/bin:/bin "$box" /opt/blood/blood --db /tmp/box/store --json "$@"; }
    fi
    ask check . > /dev/null
    ask map . --kind=fn --names --all | jq -r '.[] | select(.file | startswith("upgrade.") | not) | .name' |
      grep -E '^[a-zA-Z0-9_]+(\.[a-zA-Z0-9_]+)*$' | sort -u > "$out.names"
    : > "$out"
    rm -rf "$out.parts"; mkdir -p "$out.parts"
    split -l 64 "$out.names" "$out.parts/n-"
    for part in "$out.parts"/n-*; do
      # shellcheck disable=SC2046
      ask show $(cat "$part") | jq -r '.items[] | [.name, (.text | @base64)] | @tsv' >> "$out"
    done
    rm -rf "$out.parts" "$store"
    [[ -z "$box" ]] || docker rm -f "$box" > /dev/null
    sort -o "$out" "$out"
  }
  texts "$2" "$to/old.tsv"
  texts "$3" "$to/new.tsv"
  rm -rf "$project"
  join -t "$(printf '\t')" "$to/old.tsv" "$to/new.tsv" | awk -F '\t' '$2 != $3 { print $1 }' > "$to/changed.txt"
  join -t "$(printf '\t')" -v 1 <(cut -f 1 "$to/old.tsv") <(cut -f 1 "$to/new.tsv") > "$to/gone.txt"
  join -t "$(printf '\t')" -v 2 <(cut -f 1 "$to/old.tsv") <(cut -f 1 "$to/new.tsv") > "$to/new.txt"
  all=$(wc -l < "$to/old.tsv" | tr -d ' '); changed=$(wc -l < "$to/changed.txt" | tr -d ' ')
  gone=$(wc -l < "$to/gone.txt" | tr -d ' '); new=$(wc -l < "$to/new.txt" | tr -d ' ')
  echo "Of $all functions of the library, $((all - changed - gone)) have the same text, $changed another, and $gone are gone. $new are new."
  # What the reader in ../box-antt/src takes without its code: sequences, maps, sorting, text, large numbers, SIMD.
  # Also whatever lies under a path that the reader spells out, and every function whose last name it has as a word in
  # quotes: it knows methods by their names. That lists a few too many, and each is one diff to read.
  known='^std\.(Vec|slice|Map|NonEmptyVec|buf|bytes|text|bigint|simd|mem|sync\.Atomic[A-Za-z0-9]*)\.|^std\.(sort|merge|map|reindex|apply_perm|copy_u)[a-z0-9_]*( |$)'
  reader=$here/../box-antt/src
  grep -ohE '"std\.[A-Za-z0-9_.]*"' "$reader"/*.rs | tr -d '"' | sed 's/\.$//' | sort -u > "$to/paths.txt"
  grep -ohE '"[a-z_][a-z_0-9]*"' "$reader/blood.rs" "$reader/model.rs" | tr -d '"' | sort -u > "$to/words.txt"
  both() { cat "$to/changed.txt"; sed 's/$/ (gone)/' "$to/gone.txt"; }
  {
    both | grep -E "$known" || true
    both | awk 'FILENAME == ARGV[1] { paths[$0]; next } FILENAME == ARGV[2] { words[$0]; next }
      { n = split($1, part, "."); hit = (part[n] in words); for (p in paths) if (index($1, p ".") == 1) hit = 1; if (hit) print }' \
      "$to/paths.txt" "$to/words.txt" /dev/stdin
  } | sort -u | sed 's/^/    /' > "$to/read.txt"
  echo "Changed or gone among those that Box knows by hand; read each in both versions:"
  if [[ -s "$to/read.txt" ]]; then cat "$to/read.txt"; else echo "    none"; fi
  echo "The lists and both texts are in $to. One function in both versions:"
  echo "    name=std.Map.put; diff <(awk -F '\\t' -v n=\$name '\$1 == n { print \$2 }' $to/old.tsv | base64 -d) <(awk -F '\\t' -v n=\$name '\$1 == n { print \$2 }' $to/new.tsv | base64 -d)"
  ;;

places)
  [[ $# == 2 ]] || usage
  number "$2"
  cd "$here/.."
  # The number as it is, and every pattern over versions: a line with `0\.0\.` in it.
  pattern=$(sed 's/\./\\./g' <<< "${2%.*}.")
  grep -rnF -e "$2" -e "$pattern" --include='*.rs' --include='*.sh' --include='*.md' --include='*.ts' --include='*.toml' \
    box box-antt editors rox ./*.md 2>/dev/null |
    grep -v '/target/\|/tests/samples/\|/node_modules/\|^box/dev/blood-upgrade\.sh:' | cut -c 1-160 || echo "Nothing names $2."
  ;;

*) usage ;;
esac
