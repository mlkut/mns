# mns

Generate and render offline MNS names and avatars.

Three-word names are the default. The library hashes arbitrary input with
BLAKE3, mines a HashWX proof whose domain-separated BLAKE3 digest has `K=24`
leading zero bits, and derives a deterministic 72-bit three-word name from the
winning proof. `generate_name_with_proof` also returns the `NameProof` (counter,
HashWX result, and digest) so anyone can verify the name is bound to the input
document with `verify_name_proof`, which needs one HashWX call instead of
mining. Bare names can be encoded directly; proof-bound names make targeted
grinding expensive, but replay of a valid proof is possible, so ordering needs
an external timestamp such as OpenTimestamps or a registry.

Two-word names are an optional extension behind the non-default `pair-names`
Cargo feature: `PairName` maps an allocator-assigned ordinal in `0..2^40` to a
48-bit name. The CLI crate enables that feature. Offchain callers must assign
unique ordinals themselves; see [Names](../design/names.md) for the collision
and coordination caveats.

## Build

The HashWX implementation is pure safe Rust (`#![forbid(unsafe_code)]`): the
`mns` crate has no build script and does not compile the vendored C HashWX
code, and HashWX uses no JIT or executable-memory allocation. `wasm32` builds
and verifies proofs; mining also works there single-threaded, but progress
timing is unavailable on `wasm32-unknown-unknown` (reported elapsed time and
hash rate are zero). On native targets, mining uses available CPU cores
(capped at 16). Use `--release` for practical mining speed. Debug builds are
many times slower and make a K=24 search take far longer. Proof verification
performs a single HashWX call.

Run the CLI from the repository:

```sh
cargo run --release -p mns-cli -- "hello"
printf 'hello' | cargo run --release -p mns-cli
cargo run --release -p mns-cli -- --help
```

This crate contains only the library. The separate unpublished `mns-cli`
crate builds the `mns-namegen` binary.

The CLI writes the generated name to standard output. When stdout is a
terminal, it shows the name beside the terminal avatar (avatar on the left, the
words stacked on the right). Progress is shown on stderr only while stderr is a
terminal. When stdout is redirected, it receives the plain one-line name; pass
`-a`/`--avatar` to render the avatar card to stderr as well. With no `TEXT` and
an interactive stdin, the CLI prints usage with an error and exits without
waiting for input.

With the CLI, two-word names are selected explicitly:

```sh
cargo run --release -p mns-cli -- --words 2 --ordinal 42
# wubizuko-mabakasa
```

`--words 3` is the default, so plain `TEXT` or stdin always generates a
three-word name.

```rust
let name = mns::generate_name(b"hello")?;
```

Control mining parallelism explicitly when embedding the library (defaults to
available parallelism capped at 16; `wasm32` is always sequential):

```rust
use mns::{GenerateOptions, generate_name_with_options};

let sequential =
    generate_name_with_options(b"hello", GenerateOptions::sequential())?;
let two_workers = generate_name_with_options(
    b"hello",
    GenerateOptions::default().with_max_workers(2),
)?;
```

Proof-bound workflow (the document can contain public signing keys):

```rust
let document = b"...canonical public-key document...";
let (name, proof) = mns::generate_name_with_proof(document)?;
assert_eq!(mns::verify_name_proof(document, &proof)?, name);
```

Anyone can replay the proof: it proves the name is the protocol output for
that document and nonce, not who published it first. Ordering needs an
external timestamp such as OpenTimestamps or a registry; sign with the private
keys from the document and never include secret keys in the document.

Avatars are derived from the name's 72-bit value as a 13×12 mirrored disc (see
[`design/avatars.md`](../design/avatars.md)). Before drawing, the
name value `W` is passed through a public invertible 72×72 mixing matrix, so
one-character name typos change many avatar cells:

```rust
// SVG using currentColor by default:
let svg = mns::render_avatar_svg(&name)?;
// Or bake in a specific colour:
let colored_svg = mns::render_avatar_svg_with_color(&name, "#4b6cff")?;
// Compact terminal rendering:
let terminal_avatar = mns::render_avatar_terminal(&name)?;
// Raw name value (for name codec purposes) and mixed avatar input:
let raw_value = mns::name_value(&name)?;
let avatar_input = mns::avatar_value(&name)?;
```

`render_avatar_svg` uses `currentColor` so it inherits CSS colour;
`render_avatar_svg_with_color` fills with the given trusted CSS colour.

Two-word names and pair avatars (enable the `pair-names` feature in your
`mns` dependency):

```toml
mns = { version = "0.1", features = ["pair-names"] }
```

```rust
use mns::PairName;

let name = PairName::from_ordinal(42)?;
println!("{name}"); // wubizuko-mabakasa
let svg = name.render_avatar_svg();
let terminal_avatar = name.render_avatar_terminal();
```

For progress reporting in a library UI:

```rust
use mns::generate_name_with_progress;

let name = generate_name_with_progress(b"hello", |progress| {
    // progress.attempts, progress.elapsed, progress.hashes_per_sec
})?;
```

## Protocol

- Default name: three MNS words, 72 bits.
- Avatar: 13×12 mirrored disc from the mixed 72-bit value `V = A·W`.
- Mining: HashWX functions rotate every 463 counters. Each attempt computes
  `digest = BLAKE3("mns-namegen/pow/hashwx-result/v1" || challenge || counter || hashwx_result)`;
  success is 24 leading zero bits in `digest` (expected `2^24` HashWX calls).
- Proof: the 128-bit `counter` is the nonce; `NameProof { counter, hashwx_hash,
  digest }` can be verified with `verify_name_proof(input, &proof)`, which
  recomputes one HashWX call and checks the derived name.
- Name derivation: the 72-bit name is the first 72 bits of a domain-separated
  BLAKE3 hash of the winning proof digest.
- A full 128-bit counter and a 256-bit BLAKE3 digest are used.
- Optional two-word extension: ordinal in `0..2^40` → permuted 48-bit value →
  two MNS words; pair avatar drawn from the raw 48-bit value.

The `mns-namegen/...` domain-separation strings are frozen protocol constants
kept for compatibility with existing test vectors.

No proof-of-work is guaranteed to remain ASIC-resistant. The PoW is a
practical rate limit for proof-bound names, not a mathematical guarantee:
bare names can be constructed directly, and a valid proof can be replayed by
anyone. Use signatures for key control and a timestamp (for example
OpenTimestamps) or registry for first-publication order.

## License

The crate's own code is MIT licensed. The safe Rust HashWX implementation in
`src/hashwx/mod.rs` and `src/hashwx/tables.rs` is translated from HashWX
(https://github.com/tevador/hashwx) at upstream commit
`74b567a31276a4c5d7cb232a5b7639467f49f961` and remains LGPL-3.0-or-later;
the combined package is therefore `MIT AND LGPL-3.0-or-later`. Because the
HashWX-derived Rust code is compiled into binaries, distributors should still
satisfy the LGPL source/relinking obligations for that portion. The crate
ships the upstream LGPL and GPL license texts as
`LICENSE-LGPL-3.0-or-later` and `LICENSE-GPL-3.0`; see `LICENSE` for the MIT
text. The repository's oracle script fetches the upstream C source on demand
rather than vendoring it.
