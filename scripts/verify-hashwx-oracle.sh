#!/usr/bin/env bash
# Differential-check the safe Rust HashWX port against the upstream C oracle.
# The upstream source is fetched on demand into a temporary directory, or
# supplied with HASHWX_SOURCE_DIR. Pass a commit/branch/tag as the first
# argument (or set HASHWX_UPSTREAM_REF) to test another upstream revision.
set -euo pipefail

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo_dir="$(cd "$script_dir/.." && pwd)"
mns_dir="$repo_dir/mns"
rust_dir="$mns_dir/src/hashwx"
seeds="${HASHWX_ORACLE_SEEDS:-256}"
upstream_url="${HASHWX_UPSTREAM_URL:-https://github.com/tevador/hashwx.git}"
upstream_ref="${1:-${HASHWX_UPSTREAM_REF:-74b567a31276a4c5d7cb232a5b7639467f49f961}}"

tmp_dir="$(mktemp -d "${TMPDIR:-/tmp}/mns-hashwx-oracle.XXXXXX")"
trap 'rm -rf "$tmp_dir"' EXIT

if [[ -n "${HASHWX_SOURCE_DIR:-}" ]]; then
    vendor_dir="$HASHWX_SOURCE_DIR"
else
    vendor_dir="$tmp_dir/hashwx-upstream"
    git clone --quiet "$upstream_url" "$vendor_dir"
    git -C "$vendor_dir" checkout --quiet "$upstream_ref"
fi
if [[ ! -f "$vendor_dir/include/hashwx.h" || ! -f "$vendor_dir/src/program.c" ]]; then
    echo "error: $vendor_dir is not a HashWX source tree" >&2
    exit 1
fi

cc="${CC:-cc}"
c_dir="$tmp_dir/c"
rust_tmp="$tmp_dir/rust"
mkdir -p "$c_dir" "$rust_tmp/src/hashwx"
cp "$rust_dir/mod.rs" "$rust_dir/tables.rs" "$rust_tmp/src/hashwx/"

objects=()
for source in \
    compiler \
    compiler_a64 \
    compiler_wasm \
    compiler_x86 \
    context \
    hashwx \
    program \
    program_exec \
    siphash_rng \
    virtual_memory
do
    obj="$c_dir/$source.o"
    "$cc" -std=c11 -O2 -DNDEBUG -DHASHWX_STATIC \
        -I"$vendor_dir/include" \
        -c "$vendor_dir/src/$source.c" -o "$obj"
    objects+=("$obj")
done
ar rcs "$c_dir/libhashwx.a" "${objects[@]}"

cat > "$rust_tmp/Cargo.toml" <<'EOF'
[package]
name = "hashwx-oracle-check"
version = "0.0.0"
edition = "2024"
EOF

cat > "$rust_tmp/src/main.rs" <<'EOF'
mod hashwx;

use hashwx::{HashWx, HashWxFunction, HashWxScratch};
use std::ffi::c_void;

#[link(name = "hashwx", kind = "static")]
unsafe extern "C" {
    fn hashwx_alloc(mode: i32) -> *mut c_void;
    fn hashwx_make(context: *mut c_void, seed: *const u8);
    fn hashwx_exec(context: *const c_void, input: u64) -> u64;
    fn hashwx_free(context: *mut c_void);
}

struct Oracle {
    context: *mut c_void,
}

impl Oracle {
    fn new(mode: i32) -> Option<Self> {
        let context = unsafe { hashwx_alloc(mode) };
        if context.is_null() || context as usize == usize::MAX {
            None
        } else {
            Some(Self { context })
        }
    }

    fn set_seed(&mut self, seed: &[u8; 32]) {
        unsafe { hashwx_make(self.context, seed.as_ptr()) };
    }

    fn hash(&self, input: u64) -> u64 {
        unsafe { hashwx_exec(self.context, input) }
    }
}

impl Drop for Oracle {
    fn drop(&mut self) {
        unsafe { hashwx_free(self.context) };
    }
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

fn main() {
    let seeds: usize = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(256);
    let mut rng = SplitMix64(0x1234_5678_9abc_def0);
    let mut c_interp = Oracle::new(0).expect("vendor interpreter unavailable");
    let mut c_jit = Oracle::new(1);
    let mut rust_ctx = HashWx::new();
    let mut rust_scratch = HashWxScratch::new();

    let fixed_inputs = [
        0,
        1,
        2,
        3,
        462,
        463,
        464,
        123_456,
        987_654_321_123_456_789,
        u64::MAX,
        u64::MAX - 1,
        0x8000_0000_0000_0000,
        0xffff_ffff_0000_0000,
    ];
    let mut comparisons = 0u64;

    for _ in 0..seeds {
        let mut seed = [0u8; 32];
        for chunk in seed.chunks_exact_mut(8) {
            chunk.copy_from_slice(&rng.next().to_le_bytes());
        }
        c_interp.set_seed(&seed);
        if let Some(c_jit) = &mut c_jit {
            c_jit.set_seed(&seed);
        }
        rust_ctx.set_seed(&seed);
        let rust_function = HashWxFunction::new(&seed);

        let random_inputs: [u64; 18] = std::array::from_fn(|_| rng.next());
        for input in fixed_inputs.into_iter().chain(random_inputs) {
            let expected = c_interp.hash(input);
            let from_ctx = rust_ctx.hash(input);
            let from_function = rust_function.hash(input, &mut rust_scratch);
            assert_eq!(
                from_ctx, expected,
                "context mismatch for input {input:#018x}"
            );
            assert_eq!(
                from_function, expected,
                "shared-function mismatch for input {input:#018x}"
            );
            if let Some(c_jit) = &c_jit {
                let jit = c_jit.hash(input);
                assert_eq!(jit, expected, "vendor JIT mismatch for input {input:#018x}");
                comparisons += 1;
            }
            comparisons += 2;
        }
    }

    println!("HashWX oracle check passed: {seeds} seeds, {comparisons} comparisons");
}
EOF

RUSTFLAGS="-L native=$c_dir" cargo run --quiet --release \
    --manifest-path "$rust_tmp/Cargo.toml" -- "$seeds"
