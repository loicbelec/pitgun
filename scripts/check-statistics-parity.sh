#!/usr/bin/env bash
# Compare the built library on both targets. No browser, timing or model call.
set -euo pipefail
cd "$(dirname "$0")/.."
probe=$(mktemp -d)
trap 'rm -rf -- "$probe"' EXIT
target=$(cargo metadata --no-deps --locked --format-version 1 | node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).target_directory')
# Let Cargo resolve the exact transitive dependencies and host proc macros on
# both targets, including when the runner has several feature sets cached.
cargo run --locked --release -p pitgun-statistics-parity > "$probe/bits"
cargo build --locked --release --lib -p pitgun-statistics-parity --target wasm32-unknown-unknown
wasm="$target/wasm32-unknown-unknown/release/pitgun_statistics_parity.wasm"

node - "$probe" "$wasm" <<'JS'
const fs = require("node:fs");
const assert = require("node:assert/strict");
const dir = process.argv[2];
const moduleBytes = fs.readFileSync(process.argv[3]);
const { statistic } = new WebAssembly.Instance(new WebAssembly.Module(moduleBytes)).exports;
const expected = fs.readFileSync(dir + "/bits", "utf8").trim().split("\n");
assert.equal(expected.length, 53 * 6);
expected.forEach((bits, i) => {
  const window = Math.floor(i / 6), metric = i % 6;
  const actual = BigInt.asUintN(64, statistic(window, metric));
  assert.equal(actual, BigInt(bits), `window ${window}, metric ${metric}`);
});
console.log("PASS · 53 windows × 6 bitwise matches");
JS
