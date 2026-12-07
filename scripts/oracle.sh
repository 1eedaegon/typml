#!/usr/bin/env bash
# Regenerates tests/oracle/expected.txt, tests/oracle/style.css,
# and the expected.txt of tests/oracle/import, packages, regex and lorem from
# the official Typst compiler.
#
# Each line of tests/oracle/cases.txt is one equation, with its dollar signs.
# Equations listed in tests/oracle/gaps.txt are taken out of the cases
# first: they are valid in Typst but not implemented here.
#
# With --prune, equations that Typst rejects are moved to
# tests/oracle/rejected.txt, and equations whose output contains HTML that is
# not MathML to tests/oracle/unsupported.txt. The tests check that both kinds
# are errors here. Without --prune, either kind is an error of this script.
set -euo pipefail
cd "$(dirname "$0")/.."
TYPST="${TYPST:-typst}"
prune=false
[ "${1:-}" = "--prune" ] && prune=true

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# An equation is listed once, and in one list only.
for list in cases rejected unsupported gaps; do
  awk '!seen[$0]++' "tests/oracle/$list.txt" > "$work/$list.txt"
  cp "$work/$list.txt" "tests/oracle/$list.txt"
done
for list in rejected unsupported; do
  grep -vxFf "tests/oracle/$list.txt" tests/oracle/cases.txt > "$work/known.txt" || true
  cp "$work/known.txt" tests/oracle/cases.txt
done

if [ -s tests/oracle/gaps.txt ]; then
  grep -vxFf tests/oracle/gaps.txt tests/oracle/cases.txt > "$work/known.txt" || true
  cp "$work/known.txt" tests/oracle/cases.txt
fi

compile() {
  # One paragraph per case, so that every equation is alone in its context,
  # and one content block per case, so that definitions do not leak into the
  # next.
  awk '{ print "#[" $0 "]"; print "" }' tests/oracle/cases.txt > "$work/cases.typ"
  "$TYPST" compile --features html --format html "$work/cases.typ" "$work/cases.html" 2> "$work/log"
}

until compile; do
  line=$(grep -m1 -oE '^ *[0-9]+ │ #\[\$' "$work/log" | grep -oE '[0-9]+' || true)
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

# Output with elements other than those of MathML Core is HTML, which this
# library does not write.
mathml='math|mi|mo|mn|ms|mtext|mspace|mrow|mfrac|msqrt|mroot|msub|msup|msubsup|munder|mover|munderover|mmultiscripts|mprescripts|none|mtable|mtr|mtd|mpadded|mphantom|mstyle|merror|maction|semantics|annotation'
foreign=$(perl -ne "
  # A span that keeps whitespace is allowed inside a token element.
  s{<span style=\"white-space: pre-wrap\">[^<]*</span>}{}g;
  my \$html = m{<(?!/?(?:$mathml)[ />])};
  # Text has to be inside a token element.
  (my \$rest = \$_) =~ s{<(mi|mo|mn|mtext)\b[^>]*>.*?</\1>}{}g;
  \$rest =~ s{<[^>]*>}{}g;
  print \"\$.\n\" if \$html || \$rest =~ /\S/;
" tests/oracle/expected.txt)
if [ -n "$foreign" ]; then
  if ! $prune; then
    echo "output that is not MathML on lines: $foreign" >&2
    exit 1
  fi
  keep='1'
  for line in $foreign; do
    sed -n "${line}p" tests/oracle/cases.txt >> tests/oracle/unsupported.txt
    echo "unsupported: $(sed -n "${line}p" tests/oracle/cases.txt)"
    keep="$keep && NR != $line"
  done
  for file in cases expected; do
    awk "$keep" "tests/oracle/$file.txt" > "$work/$file.txt"
    cp "$work/$file.txt" "tests/oracle/$file.txt"
  done
fi

# Equations that read files, compiled with tests/oracle/import as the root.
# The document has to be inside its root.
awk '{ print "#[" $0 "]"; print "" }' tests/oracle/import/cases.txt > tests/oracle/import/cases.typ
trap 'rm -rf "$work" tests/oracle/import/cases.typ' EXIT
"$TYPST" compile --features html --format html --root tests/oracle/import \
  tests/oracle/import/cases.typ "$work/import.html" 2> "$work/log" || { cat "$work/log" >&2; exit 1; }
perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/import.html" > tests/oracle/import/expected.txt
if [ "$(grep -c '' tests/oracle/import/cases.txt)" != "$(grep -c '' tests/oracle/import/expected.txt)" ]; then
  echo "the equations that read files do not each give one equation" >&2
  exit 1
fi

# Equations of one document that update and read states, after a preamble.
{ cat tests/oracle/state/preamble.typ; echo; awk '{ print "#[" $0 "]"; print "" }' tests/oracle/state/cases.txt; } > "$work/state.typ"
"$TYPST" compile --features html --format html "$work/state.typ" "$work/state.html" 2> "$work/log" || { cat "$work/log" >&2; exit 1; }
perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/state.html" > tests/oracle/state/expected.txt
if [ "$(grep -c '' tests/oracle/state/cases.txt)" != "$(grep -c '' tests/oracle/state/expected.txt)" ]; then
  echo "the equations of tests/oracle/state do not each give one equation" >&2
  exit 1
fi

# Equations that import packages from tests/oracle/packages, which Typst finds
# there first. Its cache is empty, so nothing comes from the network.
mkdir -p "$work/cache"
awk '{ print "#[" $0 "]"; print "" }' tests/oracle/packages/cases.txt > "$work/packages.typ"
"$TYPST" compile --features html --format html --package-path tests/oracle/packages \
  --package-cache-path "$work/cache" "$work/packages.typ" "$work/packages.html" 2> "$work/log" || { cat "$work/log" >&2; exit 1; }
perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/packages.html" > tests/oracle/packages/expected.txt
if [ "$(grep -c '' tests/oracle/packages/cases.txt)" != "$(grep -c '' tests/oracle/packages/expected.txt)" ]; then
  echo "the equations that import packages do not each give one equation" >&2
  exit 1
fi
while IFS= read -r line; do
  printf '#[%s]\n' "$line" > "$work/rejected.typ"
  if "$TYPST" compile --features html --format html --package-path tests/oracle/packages \
    --package-cache-path "$work/cache" "$work/rejected.typ" "$work/rejected.html" 2>/dev/null; then
    echo "Typst accepts a case of tests/oracle/packages/rejected.txt: $line" >&2
    exit 1
  fi
done < tests/oracle/packages/rejected.txt

# Equations that need a feature of typml: tests/oracle/regex for `regex` and
# tests/oracle/lorem for `lorem`.
for feature in regex lorem; do
  dir="tests/oracle/$feature"
  awk '{ print "#[" $0 "]"; print "" }' "$dir/cases.txt" > "$work/$feature.typ"
  "$TYPST" compile --features html --format html "$work/$feature.typ" "$work/$feature.html" 2> "$work/log" || { cat "$work/log" >&2; exit 1; }
  perl -0777 -ne 'print "$1\n" while /(<math.*?<\/math>)/gs' "$work/$feature.html" > "$dir/expected.txt"
  if [ "$(grep -c '' "$dir/cases.txt")" != "$(grep -c '' "$dir/expected.txt")" ]; then
    echo "the equations of $dir do not each give one equation" >&2
    exit 1
  fi
  while IFS= read -r line; do
    printf '#[%s]\n' "$line" > "$work/rejected.typ"
    if "$TYPST" compile --features html --format html "$work/rejected.typ" "$work/rejected.html" 2>/dev/null; then
      echo "Typst accepts a case of $dir/rejected.txt: $line" >&2
      exit 1
    fi
  done < "$dir/rejected.txt"
done

want=$(grep -c '' tests/oracle/cases.txt)
got=$(grep -c '' tests/oracle/expected.txt)
if [ "$want" != "$got" ]; then
  echo "expected $want equations, found $got" >&2
  exit 1
fi
echo "wrote $got cases ($(cat tests/oracle/VERSION))"
