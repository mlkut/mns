# mns-cli

Command-line frontend for the [`mns`](../mns/README.md) library. This crate is
unpublished (`publish = false`) and builds the `mns-namegen` binary; only the
`mns` library crate is published.

```sh
cargo run --release -p mns-cli -- "hello"
cargo run --release -p mns-cli -- --words 2 --ordinal 42
```

Run `cargo run --release -p mns-cli -- --help` for all options.
