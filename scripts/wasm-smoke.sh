#!/usr/bin/env bash
# Build a tiny wasm32-unknown-unknown consumer and verify a known proof in Node.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_dir="$(cd "$script_dir/.." && pwd)"
mns_dir="$repo_dir/mns"
tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/mns-wasm-smoke.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT

mkdir -p "$tmp_dir/src"
cat > "$tmp_dir/Cargo.toml" <<EOF
[package]
name = "wasm-smoke"
version = "0.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
mns = { path = "$mns_dir" }
EOF

cat > "$tmp_dir/src/lib.rs" <<'RS_EOF'
#[unsafe(no_mangle)]
pub extern "C" fn smoke() -> u32 {
    let proof = mns::NameProof {
        counter: 17_940_375,
        hashwx_hash: 0x0af7_56d2_82dd_87bd,
        digest: [
            0x00, 0x00, 0x00, 0x53, 0x86, 0xed, 0x80, 0xec,
            0x04, 0x4f, 0x8e, 0xd3, 0x22, 0xdd, 0xf8, 0xec,
            0x34, 0x1b, 0x13, 0x6c, 0x6b, 0xc5, 0x14, 0x63,
            0x04, 0xfd, 0x86, 0xdf, 0xb4, 0x14, 0x33, 0xe2,
        ],
    };
    match mns::verify_name_proof(b"hello", &proof) {
        Ok(name) if name == "makihiky-gotugiwa-vetajiho" => 1,
        Ok(_) => 2,
        Err(_) => 3,
    }
}
RS_EOF

cargo build --quiet --release --manifest-path "$tmp_dir/Cargo.toml" \
    --target wasm32-unknown-unknown
wasm="$tmp_dir/target/wasm32-unknown-unknown/release/wasm_smoke.wasm"

node - "$wasm" <<'NODE_EOF'
const fs = require("fs");
const bytes = fs.readFileSync(process.argv[2]);
WebAssembly.instantiate(bytes, {}).then(({ instance }) => {
    const result = instance.exports.smoke();
    if (result !== 1) {
        console.error(`wasm smoke failed with result ${result}`);
        process.exit(1);
    }
    console.log("wasm smoke passed");
}).catch((error) => {
    console.error(error);
    process.exit(1);
});
NODE_EOF
