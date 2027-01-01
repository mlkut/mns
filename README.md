# MNS

MNS is an offline name and avatar scheme built around **three-word names**.

Three-word names are 72-bit, deterministic, and generated locally from
arbitrary input with a small HashWX proof-of-work. They need no server,
account, key, or blockchain.

A name can be used **bare** (any valid 72-bit value; fast to construct, with
no ownership claim) or **proof-bound**: mine it from a document containing your
public signing keys, then publish the document and proof/nonce so anyone can
verify the name belongs to those keys and check your signatures. Proof-bound
names make targeted grinding expensive; ordering/ownership still needs an
external timestamp such as OpenTimestamps or a registry.

![three-word names and avatars](assets/screenshot-three-word.png)

## Use it

```sh
cargo run --release -p mns-cli -- "hello world"
```

Always run the miner with `--release`. Debug builds are many times slower, so a
K=24 search that takes seconds in release mode can take minutes in debug mode.

The [`mns`](mns/README.md) crate is the library. The CLI is a separate
unpublished crate, [`mns-cli`](mns-cli/README.md) (`publish = false`), which
builds the `mns-namegen` binary.

## Development checks

- `scripts/verify-hashwx-oracle.sh` fetches upstream HashWX on demand into a
  temporary directory and differentially checks the Rust port against the C
  interpreter and JIT. It defaults to pinned commit
  `74b567a31276a4c5d7cb232a5b7639467f49f961`; pass another commit, branch, or
  tag as the first argument (or set `HASHWX_UPSTREAM_REF`) to test a different
  upstream revision, or set `HASHWX_SOURCE_DIR` to use a local checkout.
- `scripts/wasm-smoke.sh` builds and verifies a known proof under Node's
  WebAssembly runtime.
- `scripts/bench-hashwx.sh` measures single-thread HashWX, end-to-end mining,
  parallel worker scaling, and wasm sequential mining throughput (pass
  `--no-wasm` to skip the wasm build).
- `just test`, `just oracle`, `just wasm-smoke`, and `just bench` wrap these
  checks.

Design details:

- [Names](design/names.md) — three-word names first (bare or proof-bound),
  with two-word names as an optional extension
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
