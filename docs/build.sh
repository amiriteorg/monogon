#!/bin/sh
# Build docs/index.html: the article with its stylesheet, its script and the kernel itself (as WebAssembly) inside it.
# The page fetches nothing, so it works from a file as well as from a server.
set -e
cd "$(dirname "$0")/.."
cargo build -p nanogon-cli --lib --target wasm32-unknown-unknown --profile wasm
wasm=target/wasm32-unknown-unknown/wasm/nanogon_cli.wasm
commas() { sed -E 's/([0-9])([0-9]{3})$/\1,\2/'; }
lines=$(cat src/*.rs | grep -c -v -E '^[[:space:]]*(//|$)' | commas)
total=$(cat src/*.rs | wc -l | tr -d ' ' | commas)
kb=$(($(wc -c < "$wasm") / 1024))
awk -v wasm="$wasm" '
  /^<!-- The source of docs\/index.html/ { skip = 1 }
  skip { if (/-->/) skip = 0; next }
  /<link rel="stylesheet" href="post.css">/ { print "<style>"; fflush(); system("cat docs/src/post.css"); print "</style>"; next }
  /<script src="post.js"><\/script>/       { print "<script>"; fflush(); system("cat docs/src/post.js"); print "</script>"; next }
  /<!--kernel-->/ { sub(/<!--kernel-->.*/, ""); printf "%s", $0; fflush(); system("base64 < " wasm " | tr -d \"\\n\""); print "</script>"; next }
  { print }
' docs/src/post.html | sed -e "s/{{LINES}}/$lines/g" -e "s/{{TOTAL}}/$total/g" -e "s/{{WASM}}/$kb/g" > docs/index.html
echo "docs/index.html: $(($(wc -c < docs/index.html) / 1024)) KB, kernel $lines lines"
