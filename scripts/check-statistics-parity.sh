#!/usr/bin/env bash
# Compare the built library on both targets. No browser, timing or model call.
set -euo pipefail
cd "$(dirname "$0")/.."
probe=$(mktemp -d)
trap 'rm -rf -- "$probe"' EXIT
target=$(cargo metadata --no-deps --locked --format-version 1 | node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).target_directory')
native="$target/release"
wasm="$target/wasm32-unknown-unknown/release"

cargo build --locked --lib -p pitgun-core --release
cargo build --locked --lib -p pitgun-core --release --target wasm32-unknown-unknown

# This symbol belongs only to the temporary test module.
cat > "$probe/check.rs" <<'RS'
use pitgun_core::OnlineStats;

#[unsafe(no_mangle)]
pub extern "C" fn statistic(window: u32, metric: u32) -> u64 {
    let mut stats = OnlineStats::default();
    for i in window * 704..(window + 1) * 704 {
        stats.push(f64::from((i * 17) % 997) / 10.0);
    }
    match metric {
        0 => stats.count(),
        1 => stats.min().unwrap().to_bits(),
        2 => stats.max().unwrap().to_bits(),
        3 => stats.mean().unwrap().to_bits(),
        4 => stats.sum().to_bits(),
        5 => stats.population_stddev().unwrap().to_bits(),
        _ => unreachable!(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    for window in 0..53 {
        for metric in 0..6 {
            println!("{}", statistic(window, metric));
        }
    }
}
RS

rustc --edition=2024 -O "$probe/check.rs" -o "$probe/native" \
    --extern pitgun_core="$native/libpitgun_core.rlib" -L dependency="$native/deps"
"$probe/native" > "$probe/bits"
# Host dependencies include procedural macros even for a WASM target.
rustc --edition=2024 -O "$probe/check.rs" -o "$probe/check.wasm" \
    --target wasm32-unknown-unknown --crate-type=cdylib \
    --extern pitgun_core="$wasm/libpitgun_core.rlib" \
    -L dependency="$wasm/deps" -L dependency="$native/deps"

node - "$probe" <<'JS'
const fs = require("node:fs");
const assert = require("node:assert/strict");
const dir = process.argv[2];
const moduleBytes = fs.readFileSync(dir + "/check.wasm");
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
