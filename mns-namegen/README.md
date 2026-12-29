# mns-namegen

Generate a 3-word MNS name offline from arbitrary input.

The library hashes the input with BLAKE3, mines a real HashWX proof with `K=20`
leading zero bits, and derives a deterministic 3-word name.

```sh
cargo run --release -p mns-namegen -- "hello"
printf 'hello' | cargo run --release -p mns-namegen
```

The CLI prints only the generated name. On an interactive terminal it shows a
live progress bar, measured HashWX rate, elapsed time, and estimated mean time
while mining. With no argument and an interactive terminal it prints usage
instead of silently waiting for standard input.

```rust
let name = mns_namegen::generate_name(b"hello")?;
```

For progress reporting in a library UI:

```rust
use mns_namegen::generate_name_with_progress;

let name = generate_name_with_progress(b"hello", |progress| {
    // progress.attempts, progress.elapsed, progress.hashes_per_sec
})?;
```

Two-word aliases are not handled here; they remain on the existing
rate-limited MNS blockchain path.

## Protocol

- Name: 3 MNS words, 72 bits.
- Work: `K=20` leading zero bits, expected `2^20` HashWX calls.
- HashWX function generation is rotated every 463 attempts.
- A full 128-bit counter and a 256-bit BLAKE3 digest are used.

No proof-of-work is guaranteed to remain ASIC-resistant. HashWX is vendored at
upstream commit `74b567a31276a4c5d7cb232a5b7639467f49f961` under
`vendor/hashwx/` (LGPL-3.0-or-later). Crate code is MIT licensed; see
`LICENSE`.
