# mns-namegen

Generate a three-word MNS name offline from arbitrary input.

The library hashes the input with BLAKE3, mines a HashWX proof whose
domain-separated BLAKE3 digest has `K=20` leading zero bits, and derives a
deterministic three-word name from the winning proof.

## Build

A C11 compiler is required because `build.rs` compiles the vendored HashWX C
code with `cc` (Xcode Command Line Tools or Clang/GCC on Unix, MSVC 2019 16.7+
on Windows). `wasm32` is not supported: name generation returns
`GenerateError::HashWx` there. Use `--release` for practical mining speed.

The vendored HashWX library prefers its native JIT and falls back to the
interpreter when no compiled backend is available. Some hardened runtimes
that deny executable memory (for example a hardened macOS runtime without the
JIT entitlement) are not detected by that fallback; run with executable memory
allowed if compiled mode is selected.

```sh
cargo run --release -p mns-namegen -- "hello"
printf 'hello' | cargo run --release -p mns-namegen
cargo run --release -p mns-namegen -- --help
```

The CLI writes the generated name to standard output. When stdout is a
terminal, it shows the name beside the terminal avatar (avatar on the left, the
three words stacked on the right). Progress is shown on stderr only while
stderr is a terminal. When stdout is redirected, it receives the plain
one-line name; pass `-a`/`--avatar` to render the avatar card to stderr as
well. With no `TEXT` and an interactive stdin, the CLI prints usage with an
error and exits without waiting for input.

```rust
let name = mns_namegen::generate_name(b"hello")?;
```

Avatars are derived from the name's 72-bit value as a 13×12 mirrored disc (see
[`design/trio-avatars.md`](../design/trio-avatars.md)). Before drawing, the
name value `W` is passed through a public invertible 72×72 mixing matrix, so
one-character name typos change many avatar cells:

```rust
// SVG using currentColor by default:
let svg = mns_namegen::render_avatar_svg(&name)?;
// Or bake in a specific colour:
let colored_svg = mns_namegen::render_avatar_svg_with_color(&name, "#4b6cff")?;
// Compact terminal rendering:
let terminal_avatar = mns_namegen::render_avatar_terminal(&name)?;
// Raw name value (for name codec purposes) and mixed avatar input:
let raw_value = mns_namegen::name_value(&name)?;
let avatar_input = mns_namegen::avatar_value(&name)?;
```

`render_avatar_svg` uses `currentColor` so it inherits CSS colour;
`render_avatar_svg_with_color` fills with the given trusted CSS colour.

For progress reporting in a library UI:

```rust
use mns_namegen::generate_name_with_progress;

let name = generate_name_with_progress(b"hello", |progress| {
    // progress.attempts, progress.elapsed, progress.hashes_per_sec
})?;
```

Two-word names are not handled here; they remain on the existing rate-limited
MNS blockchain path.

## Protocol

- Name: three MNS words, 72 bits.
- Avatar: 13×12 mirrored disc from the mixed 72-bit value `V = A·W`.
- Mining: HashWX functions rotate every 463 counters. Each attempt computes
  `digest = BLAKE3("mns-namegen/pow/hashwx-result/v1" || challenge || counter || hashwx_result)`;
  success is 20 leading zero bits in `digest` (expected `2^20` HashWX calls).
- Name derivation: the 72-bit name is the first 72 bits of a domain-separated
  BLAKE3 hash of the winning proof digest.
- A full 128-bit counter and a 256-bit BLAKE3 digest are used.

No proof-of-work is guaranteed to remain ASIC-resistant.

## License

The crate's own code is MIT licensed. HashWX is vendored at upstream commit
`74b567a31276a4c5d7cb232a5b7639467f49f961` under `vendor/hashwx/` and is
LGPL-3.0-or-later; the combined package is therefore
`MIT AND LGPL-3.0-or-later`. The vendored `COPYING`, `LICENSE`, and `UPSTREAM`
files are in `vendor/hashwx/`. Because HashWX is linked into the binary,
distributors must also satisfy the LGPL relinking/source-offer requirements for
that component. See the crate's `LICENSE` file for the MIT text.
