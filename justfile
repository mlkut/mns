# Run the name, avatar, and generator tests
test:
    cargo test -p mns
    cargo test -p mns --features pair-names
    cargo test -p mns-cli

# Run the CLI
run text:
    cargo run --release -p mns-cli -- {{ text }}

# Re-check the safe Rust HashWX port against the vendored C oracle
oracle:
    scripts/verify-hashwx-oracle.sh

# Build and mine a known name in wasm32 under Node
wasm-smoke:
    scripts/wasm-smoke.sh

# Run the HashWX and mining benchmarks
bench:
    scripts/bench-hashwx.sh
