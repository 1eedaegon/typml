#!/usr/bin/env bash
# Regenerates tests/oracle/expected.txt from the official Typst compiler.
# Each line of tests/oracle/cases.txt is one equation, with its dollar signs.
set -euo pipefail
cd "$(dirname "$0")/.."
TYPST="${TYPST:-typst}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# One paragraph per case, so inline equations stay inline.
awk '{ print "case " $0; print "" }' tests/oracle/cases.txt > "$work/cases.typ"
"$TYPST" compile --features html --format html "$work/cases.typ" "$work/cases.html" 2> "$work/log" \
  || { cat "$work/log" >&2; exit 1; }

perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/cases.html" > tests/oracle/expected.txt
"$TYPST" --version > tests/oracle/VERSION

want=$(grep -c '' tests/oracle/cases.txt)
got=$(grep -c '' tests/oracle/expected.txt)
if [ "$want" != "$got" ]; then
  echo "expected $want equations, found $got" >&2
  exit 1
fi
echo "wrote $got cases ($(cat tests/oracle/VERSION))"
