#!/usr/bin/env bash
# Builds the WebAssembly bindings: bindings/js/dist is the npm package and
# bindings/typst/dist the Typst package, both with the version of the crate.
# Needs the wasm32-unknown-unknown target (`rustup target add`).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }

build() {
  # Not --locked: the lock file names the version of typml, which each release raises.
  (cd "bindings/$1" && cargo build --release --target wasm32-unknown-unknown)
  rm -rf "bindings/$1/dist"
  mkdir -p "bindings/$1/dist"
  cp "bindings/$1/target/wasm32-unknown-unknown/release/typml_$1.wasm" "bindings/$1/dist/typml.wasm"
}

build js
cp bindings/js/typml.js bindings/js/typml.d.ts LICENSE bindings/js/dist/
sed "s/\"version\": \"0.0.0\"/\"version\": \"$version\"/" bindings/js/package.json > bindings/js/dist/package.json

build typst
cp bindings/typst/typml.typ LICENSE bindings/typst/dist/
sed "s/^version = \"0.0.0\"/version = \"$version\"/" bindings/typst/typst.toml > bindings/typst/dist/typst.toml

for file in bindings/js/dist/typml.wasm bindings/typst/dist/typml.wasm; do
  echo "$file: $(wc -c < "$file") bytes, $(gzip -9 -c "$file" | wc -c) gzipped"
done
