#!/usr/bin/env bash
# Regenerates tests/oracle/expected.txt and tests/oracle/style.css from the
# official Typst compiler.
#
# Each line of tests/oracle/cases.txt is one equation, with its dollar signs.
# With --prune, equations that Typst rejects are moved to
# tests/oracle/rejected.txt, where the tests check that they are rejected
# here too. Without it, the first rejected equation is an error.
set -euo pipefail
cd "$(dirname "$0")/.."
TYPST="${TYPST:-typst}"
prune=false
[ "${1:-}" = "--prune" ] && prune=true

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

compile() {
  # One paragraph per case, so that inline equations stay inline.
  awk '{ print "case " $0; print "" }' tests/oracle/cases.txt > "$work/cases.typ"
  "$TYPST" compile --features html --format html "$work/cases.typ" "$work/cases.html" 2> "$work/log"
}

until compile; do
  line=$(grep -m1 -oE '^ *[0-9]+ │ case' "$work/log" | grep -oE '[0-9]+' || true)
  if ! $prune || [ -z "$line" ]; then
    cat "$work/log" >&2
    exit 1
  fi
  index=$(( (line + 1) / 2 ))
  sed -n "${index}p" tests/oracle/cases.txt >> tests/oracle/rejected.txt
  echo "rejected: $(sed -n "${index}p" tests/oracle/cases.txt) ($(grep -m1 '^error' "$work/log"))"
  sed "${index}d" tests/oracle/cases.txt > "$work/pruned.txt"
  cp "$work/pruned.txt" tests/oracle/cases.txt
done

perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/cases.html" > tests/oracle/expected.txt
perl -0777 -ne 'print "$1\n" if /<style>(.*?)<\/style>/s' "$work/cases.html" > tests/oracle/style.css
"$TYPST" --version > tests/oracle/VERSION

want=$(grep -c '' tests/oracle/cases.txt)
got=$(grep -c '' tests/oracle/expected.txt)
if [ "$want" != "$got" ]; then
  echo "expected $want equations, found $got" >&2
  exit 1
fi
echo "wrote $got cases ($(cat tests/oracle/VERSION))"
