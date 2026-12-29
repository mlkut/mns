# MNS

MNS is an offline name and avatar scheme built around **three-word names**.

Three-word names are 72-bit, deterministic, and generated locally from
arbitrary input with a small HashWX proof-of-work. They need no server,
account, key, or blockchain.

![three-word names and avatars](assets/screenshot-three-word.png)

## Use it

```sh
cargo run --release -p mns-cli -- "hello world"
```

The [`mns`](mns/README.md) crate is the library. The CLI is a separate
unpublished crate, [`mns-cli`](mns-cli/README.md) (`publish = false`), which
builds the `mns-namegen` binary.

Design details:

- [Names](design/names.md) — three-word names first, with two-word names as an
  optional extension
- [Avatars](design/avatars.md) — the default three-word avatar
- [Pair avatars](design/pair-avatars.md) — the optional two-word extension's avatar

## Two-word names

Two-word names are an optional compatibility extension, gated behind the
non-default `pair-names` Cargo feature (the CLI enables it). They encode an
allocator-assigned ordinal in `0..2^40` into a 48-bit name with a pair avatar.
They are intended to be paired with an allocator that rate-limits registrations
safely; generating them independently offchain does not provide unique names.

![two-word names and pair avatars](assets/screenshot-pair.png)

The Solidity contract in [`contracts/`](contracts/README.md) is kept as
research only. It is not required by the Rust crate.
