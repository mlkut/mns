# mns-namegen

Generate a three-word MNS name offline from arbitrary input.

The library hashes the input with BLAKE3, mines a real HashWX proof with `K=20`
leading zero bits, and derives a deterministic three-word name.

```sh
cargo run --release -p mns-namegen -- "hello"
printf 'hello' | cargo run --release -p mns-namegen
```

The CLI writes the generated name to standard output. When stdout is a terminal,
it shows the name beside the terminal avatar (avatar on the left, the three
words stacked on the right), with a live progress bar on stderr while mining.
When stdout is redirected it receives the plain one-line name; pass
`-a`/`--avatar` to render the avatar card to stderr as well. With no argument on
an interactive terminal it prints usage instead of silently waiting for
standard input.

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
- Work: `K=20` leading zero bits, expected `2^20` HashWX calls.
- HashWX function generation is rotated every 463 attempts.
- A full 128-bit counter and a 256-bit BLAKE3 digest are used.

No proof-of-work is guaranteed to remain ASIC-resistant. HashWX is vendored at
upstream commit `74b567a31276a4c5d7cb232a5b7639467f49f961` under
`vendor/hashwx/` (LGPL-3.0-or-later). Crate code is MIT licensed; see
`LICENSE`.
