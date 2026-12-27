#!/bin/sh
# Answers as Blood once did about a package, from the files in the folder that KEPT names. KEPT_VERSION names the file with
# what `blood --version` said. Box's tests run this in place of `blood`, so they need neither Blood nor a network.
case "$*" in
  "--version") exec cat "$KEPT_VERSION" ;;
  "check --json") name=check ;;
  "map . --sig --json") name=map ;;
  "profile --prove . --json") name=profile ;;
  "test --engine native --json") name=test-native ;;
  "test --engine vm --json") name=test-vm ;;
  *) echo "Nothing is kept for: blood $*" >&2; exit 64 ;;
esac
cat "$KEPT/$name.json" || exit 66
while read -r of status; do
  if [ "$of" = "$name" ]; then exit "$status"; fi
done < "$KEPT/exit.txt"
echo "exit.txt has no status for $name." >&2
exit 65
