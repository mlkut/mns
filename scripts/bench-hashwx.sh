#!/usr/bin/env bash
# Persistent microbenchmarks for the safe Rust HashWX port and mining path.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_dir="$(cd "$script_dir/.." && pwd)"
mns_dir="$repo_dir/mns"
rust_dir="$mns_dir/src/hashwx"

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/mns-hashwx-bench.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT

bench_dir="$tmp_dir/bench"
mkdir -p "$bench_dir/src/hashwx"
cp "$rust_dir/mod.rs" "$rust_dir/tables.rs" "$bench_dir/src/hashwx/"

cat > "$bench_dir/Cargo.toml" <<EOF
[package]
name = "hashwx-bench"
version = "0.0.0"
edition = "2024"

[dependencies]
mns = { path = "$mns_dir" }
EOF

cat > "$bench_dir/src/main.rs" <<'RS_EOF'
#![forbid(unsafe_code)]

#[allow(dead_code)]
mod hashwx;

use hashwx::{HashWxFunction, HashWxScratch};
use mns::{GenerateOptions, generate_name_with_proof_and_options};
use std::time::Instant;

fn bench_raw_hash(hashes: u64) {
    let function = HashWxFunction::new(&[0x42u8; 32]);
    let mut scratch = HashWxScratch::new();
    let warmup = 1_000u64;
    let mut acc = 0u64;
    for input in 0..warmup {
        acc ^= function.hash(input, &mut scratch);
    }

    let start = Instant::now();
    for input in 0..hashes {
        acc ^= function.hash(input, &mut scratch);
    }
    let elapsed = start.elapsed();
    std::hint::black_box(acc);
    println!(
        "raw HashWx single-thread: {:.1} ns/hash, {:.0} hashes/s ({} hashes)",
        elapsed.as_nanos() as f64 / hashes as f64,
        hashes as f64 / elapsed.as_secs_f64(),
        hashes
    );
}

fn bench_seed_generation(seeds: u64) {
    let mut scratch = HashWxScratch::new();
    let start = Instant::now();
    let mut acc = 0u64;
    for index in 0..seeds {
        let mut seed = [0u8; 32];
        seed[..8].copy_from_slice(&index.to_le_bytes());
        let function = HashWxFunction::new(&seed);
        acc ^= function.hash(0, &mut scratch);
    }
    let elapsed = start.elapsed();
    std::hint::black_box(acc);
    println!(
        "HashWx setup+first hash: {:.1} ns, {:.0} seeds/s ({} seeds)",
        elapsed.as_nanos() as f64 / seeds as f64,
        seeds as f64 / elapsed.as_secs_f64(),
        seeds
    );
}

fn bench_mining() {
    let input = b"hello";
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    println!("available parallelism: {threads}");

    let configs = [
        ("1 worker", GenerateOptions::sequential()),
        ("2 workers", GenerateOptions::default().with_max_workers(2)),
        ("4 workers", GenerateOptions::default().with_max_workers(4)),
        ("auto workers", GenerateOptions::default()),
    ];
    for (label, options) in configs {
        let start = Instant::now();
        let (name, proof) =
            generate_name_with_proof_and_options(input, options).expect("mining failed");
        let elapsed = start.elapsed();
        assert_eq!(name, "makihiky-gotugiwa-vetajiho");
        let attempts = proof.counter + 1;
        println!(
            "mining {label}: {:.3} s, {} attempts, {:.0} attempts/s",
            elapsed.as_secs_f64(),
            attempts,
            attempts as f64 / elapsed.as_secs_f64()
        );
    }
}

fn main() {
    let hashes = std::env::var("HASHWX_BENCH_HASHES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(100_000u64);
    let seeds = std::env::var("HASHWX_BENCH_SEEDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5_000u64);

    bench_raw_hash(hashes);
    bench_seed_generation(seeds);
    bench_mining();
}
RS_EOF

echo "== Native benchmarks =="
cargo run --quiet --release --manifest-path "$bench_dir/Cargo.toml"

if [[ "${1:-}" == "--no-wasm" ]]; then
    exit 0
fi

if ! command -v node >/dev/null 2>&1; then
    echo "== wasm benchmark skipped (node unavailable) =="
    exit 0
fi
if ! rustup target list --installed 2>/dev/null | grep -qx "wasm32-unknown-unknown"; then
    echo "== wasm benchmark skipped (wasm32-unknown-unknown target unavailable) =="
    exit 0
fi

wasm_dir="$tmp_dir/wasm-bench"
mkdir -p "$wasm_dir/src"
cat > "$wasm_dir/Cargo.toml" <<EOF
[package]
name = "wasm-bench"
version = "0.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
mns = { path = "$mns_dir" }
EOF

cat > "$wasm_dir/src/lib.rs" <<'RS_EOF'
#[unsafe(no_mangle)]
pub extern "C" fn bench_wasm() -> u64 {
    match mns::generate_name_with_proof(b"hello") {
        Ok((name, proof)) if name == "makihiky-gotugiwa-vetajiho" => proof.counter as u64 + 1,
        _ => 0,
    }
}
RS_EOF

cargo build --quiet --release --manifest-path "$wasm_dir/Cargo.toml" \
    --target wasm32-unknown-unknown
wasm="$wasm_dir/target/wasm32-unknown-unknown/release/wasm_bench.wasm"

echo "== wasm sequential benchmark =="
node - "$wasm" <<'NODE_EOF'
const fs = require("fs");
const bytes = fs.readFileSync(process.argv[2]);
WebAssembly.instantiate(bytes, {}).then(({ instance }) => {
    const start = performance.now();
    const attempts = instance.exports.bench_wasm();
    const elapsed = performance.now() - start;
    if (attempts <= 0n) {
        console.error("wasm benchmark failed");
        process.exit(1);
    }
    console.log(
        `wasm sequential mining: ${(elapsed / 1000).toFixed(3)} s, ` +
        `${attempts} attempts, ${(Number(attempts) / (elapsed / 1000)).toFixed(0)} attempts/s`
    );
}).catch((error) => {
    console.error(error);
    process.exit(1);
});
NODE_EOF
