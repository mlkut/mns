# Run the name, avatar, and generator tests
test:
    cargo test -p mns
    cargo test -p mns --features pair-names
    cargo test -p mns-cli

# Run the CLI
run text:
    cargo run --release -p mns-cli -- {{ text }}
