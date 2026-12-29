# Avatars

Three-word avatars are the symmetric pixel grid that sits next to each
**three-word** name, e.g. `negunihu-powanajo-himojajy`. They are derived
deterministically from the name's 72-bit internal value, so the same name
always shows the same avatar, and they double as a quick visual check that
you've got the right name.

The optional two-word extension has a smaller 48-bit **pair avatar** — see
[pair-avatars.md](./pair-avatars.md). Each word carries 24 bits, so a two-word
name draws 48 bits and a default three-word name draws 72 bits.

Three-word names are the default scheme: there is no `2^40` ordinal cap, every
72-bit value is a valid three-word string, and mining a fresh name takes about
`2^20` HashWX calls.

The Rust implementation and SVG/terminal renderers live in
[`mns/src/avatar.rs`](../mns/src/avatar.rs).

## How an avatar is made

Every three-word name has a fixed 72-bit internal value `W` (three 24-bit words
in order). The avatar is drawn from a mixed 72-bit value `V`, not directly from
`W`:

```text
V = A · W   (over GF(2), A is a fixed public invertible 72×72 binary matrix)
```

The mixing step is a fixed error-spreading layer: it keeps names and the
72-bit capacity unchanged while preventing small name edits from being small
avatar edits. Each input bit selects a fixed 72-bit column, and the columns for
all set input bits are XORed together. The matrix is public and invertible
(rank 72), so every one of the `2^72` names still has a unique avatar. The
frozen matrix lives in `AVATAR_MIX_COLUMNS` in
[`mns/src/avatar.rs`](../mns/src/avatar.rs). The rest of this
page describes how `V` is drawn.

1. **72 bits = 12 source rows.** The source half-grid has 12 rows with widths
   `[4, 5, 6, 7, 7, 7, 7, 7, 7, 6, 5, 4]` cells, summing to 72. Each row runs
   from its outer edge to the centre column (column 6): the widest rows use
   columns 0–6, while the top and bottom rows use only columns 3–6.
2. **The 7 source columns mirror to 13.** Each source cell lights its own cell
   and its mirror across the centre (`x` → `12 − x`). The centre column is its
   own mirror, so 7 source columns become 13 drawn columns (7·2−1).
3. **The disc silhouette defines the available cells.** Each `[#]` is a cell
   the silhouette fills, `[ ]` is outside the avatar. The full 13×12 grid has
   rows of 7, 9, 11, then six full rows of 13, then 11, 9, 7:

```
[ ][ ][ ][#][#][#][#][#][#][#][ ][ ][ ]
[ ][ ][#][#][#][#][#][#][#][#][#][ ][ ]
[ ][#][#][#][#][#][#][#][#][#][#][#][ ]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[#][#][#][#][#][#][#][#][#][#][#][#][#]
[ ][#][#][#][#][#][#][#][#][#][#][#][ ]
[ ][ ][#][#][#][#][#][#][#][#][#][ ][ ]
[ ][ ][ ][#][#][#][#][#][#][#][ ][ ][ ]
```

   Bits of `V` are read most-significant first (bit 71 to bit 0), left to right
   across each row's source cells and top to bottom across rows. The top row's
   source cells map to bits 71, 70, 69, 68; the bottom row's to bits 3, 2, 1, 0.

Per bit, that means: a bit on the **centre column** turns on **1 cell**; every
other bit turns on **2 cells** (itself and its mirror). There are 12 centre
source cells (one per row) and 60 off-centre ones, so a fully lit avatar has
`12 + 2·60 = 132` cells. Averaged over bit positions, a bit that is on lights
`132/72 = 11/6 ≈ 1.83` cells. A random avatar therefore lights about half the
silhouette — roughly 66 cells.

Because the 72 source cells map one-to-one onto the 72 bits of `V` and `A` is
invertible, **no two different three-word names ever share an avatar** — every
one of the `2^72` names has a distinct pattern.

### Why 13 wide × 12 tall?

The 13-column width keeps the mirrored centre column: 7 source columns become
13 drawn columns (7·2−1). The 12-row height is forced by parity. A top-to-bottom
symmetric disc with an odd number of rows has a full middle row whose source
half is 7 cells (odd), while paired rows above and below add even amounts — so
an odd-row 13-wide disc has an odd number of source cells and cannot equal 72.
An even number of rows has no centre row and can hold 72. (A full 7×12 source
half-grid has 84 cells; rounding the corners trims 3+2+1 from the top and 3+2+1
from the bottom, leaving 72.)

### Three-word vs pair extension at a glance

| | three-word avatar (default) | pair avatar (optional extension) |
|---|---|---|
| words | 3 | 2 |
| bits | 72 | 48 |
| source cells per row (left-half silhouette) | 4, 5, 6, 7, 7, 7, 7, 7, 7, 6, 5, 4 | 2, 4, 5, 5, 5, 6, 5, 5, 5, 4, 2 |
| source columns → drawn columns | 7 → 13 | 6 → 11 |
| drawn grid | 13×12 | 11×11 |
| silhouette cells | 132 | 85 |
| silhouette cells per bit (all lit) | 132/72 ≈ 1.83 | 85/48 ≈ 1.77 |
| expected lit cells (random avatar) | ~66 | ~42.5 |
| chance a random value matches this avatar | `2^-72` | `2^-48` |

The pair row counts are the left-half source cells of its 11×11 silhouette; see
[pair-avatars.md](./pair-avatars.md) for its construction. Density is
essentially unchanged: about half of the silhouette is lit in both. The 13×12
shape is visibly larger and wider than the 11×11 pair grid, so it also signals
a three-word name at a glance.

The trade-off is cell size. At the same display width, the three-word avatar
SVG's 370×344 viewBox (16 px margins plus a 13×12 grid of 26 px cells) makes
each cell about 14% narrower than the pair SVG's 318×318 viewBox
(318/370 ≈ 0.86). Keep the 13×12 grid shape and check the smallest UI size
used; if that size cannot resolve a single cell, the extra resolution is lost.

## How close avatars can be

Avatar closeness is measured in the avatar input `V`. Two values differing in
`d` source bits of `V` differ in between `d` and `2·d` drawn cells: a differing
centre bit changes 1 cell, and any other differing bit changes 2. If `c` of the
`d` differing bits are on the centre column, changed cells = `2d − c`. On
average `c = d/6`, so typical distance is about `(11/6)·d ≈ 1.83·d` cells.

For random 72-bit names, `V` is uniformly distributed because `A` is a
bijection, so the random-match probabilities depend on the distance between
`V` values. For a fixed target, a random draw differs in each bit with
probability 1/2, so the chance it lands within `d` bits of `V` is the binomial
tail `(C(72,0) + … + C(72,d)) / 2^72`:

| at most `d` bits apart in `V` | typical changed cells | chance per random value | random values per match | ≈ HashWX calls for one proof-bound draw at `K=20` |
|---:|---:|---:|---:|---:|
| 0 | 0 | `2^-72` | `2^72` (4.7×10²¹) | `2^92` (5.0×10²⁷) |
| 1 | ~2 | `2^-65.8` | `2^65.8` | `2^85.8` |
| 3 | ~5.5 | `2^-56.1` | `2^56.1` | `2^76.1` |
| 5 | ~9 | `2^-48.1` | `2^48.1` (~3.1×10¹⁴) | `2^68.1` (~3.3×10²⁰) |
| 8 | ~15 | `2^-38.3` | `2^38.3` (~3.5×10¹¹) | `2^58.3` (~3.6×10¹⁷) |
| 10 | ~18 | `2^-32.8` | `2^32.8` (~7.4×10⁹) | `2^52.8` (~7.8×10¹⁵) |
| 12 | ~22 | `2^-27.9` | `2^27.9` (~2.5×10⁸) | `2^47.9` (~2.6×10¹⁴) |

The last column uses the expected `2^20` HashWX calls per fresh name. In
**proof-bound mode** (see [names.md](./names.md)) this is the attacker cost to
obtain a valid name bound to a document that lands this close in `V`: each
candidate must satisfy the proof before the verifier accepts it. Without proof
enforcement (bare names), valid names can be constructed or sampled at zero
mining cost via `A^-1`, so this column is not an attacker cost in that mode.

The extra 24 bits over pair avatars are the main random-sampling upgrade. A
random 72-bit value is 16.7 million times less likely to match a fixed value
exactly than a random 48-bit value, and roughly two million times less likely
to land within 5 bits. At the same number of uniformly random values, the
nearest three-word value is several bits — roughly a dozen cells — farther
away:

| random values considered | pair avatar nearest | three-word avatar nearest |
|---:|---:|---:|
| `2^24` (~16.8 million) | ~7 bits / 12 cells | ~14 bits / 26 cells |
| `2^32` (~4.3 billion) | ~4 bits / 7 cells | ~11 bits / 20 cells |
| `2^40` (~1.1 trillion) | ~2 bits / 3.5 cells | ~8 bits / 15 cells |

These are the smallest distances at which the cumulative expected match count
reaches at least one from the same binomial calculation; actual distances vary
slightly around these estimates.

## One-character name edits

Exhaustively enumerating every feasible one-character edit across the frozen
word lists yields **5,862 distinct 72-bit edit deltas** (different edits can
share a delta). Every one of those deltas changes between **43 and 97** avatar
cells, averaging **66.1** of 132. A valid name one character away therefore
gets a clearly different picture.

### Example 1 — change one character in the last word

`negunihu-powanajo-himojajy` → `negunihu-powanajo-himojady`: **44 cells** change.

| | Name | Avatar |
|---|---|---|
| Base | `negunihu-powanajo-himojajy` | ![base](assets/avatars/negunihu-powanajo-himojajy.svg) |
| Typo | `negunihu-powanajo-himojady` | ![typo](assets/avatars/negunihu-powanajo-himojady.svg) |

### Example 2 — change the ending of the first word

`bowulusy-buhopafy-pufisuzy` → `bowulusa-buhopafy-pufisuzy`: **65 cells** change.

| | Name | Avatar |
|---|---|---|
| Base | `bowulusy-buhopafy-pufisuzy` | ![base](assets/avatars/bowulusy-buhopafy-pufisuzy.svg) |
| Typo | `bowulusa-buhopafy-pufisuzy` | ![typo](assets/avatars/bowulusa-buhopafy-pufisuzy.svg) |

## Phishing resistance

The avatar is a visual fingerprint, not a password or a second secret. It
gives a quick visual check that the name is the one you expected; it is not a
proof of ownership.

- **Exact match:** distinct three-word names never share an avatar. A random
  72-bit name matches a fixed avatar with probability `2^-72`.
- **Random near-twins:** a random name lands within 5 bits of `V` (about 9 of
  132 cells) with probability about `2^-48`; a 12-bit difference (about 22
  cells) has probability about `2^-28`. For comparison, a pair avatar has a
  ~7-bit neighbour among only ~16.8 million random values. These are random
  draw probabilities; in bare-name mode a deliberately constructed name
  bypasses them, while in proof-bound mode each draw also costs about `2^20`
  HashWX calls (the last column of the table above).
- **One-character name lookalikes:** the mixing matrix guarantees that any
  feasible one-character name edit changes at least 43 avatar cells, so a
  visually similar name gets an obviously different avatar.
- **Deliberately chosen neighbours:** for bare names, because the codec and
  `A` are public, an attacker can pick a `V` close to the target avatar and
  invert `A` to get a valid three-word name at zero mining cost; that name is
  unrelated to the target name. For proof-bound names the attacker must also
  satisfy the PoW for a document, so the HashWX costs in the table above apply.
  Finding a string close in **both** name text and avatar requires searching
  both constraints either way; it is not a free bit flip. Reading the name
  carefully remains essential.

## Why near-identical three-word avatars aren't simply impossible

Every three-word avatar has 72 one-bit neighbours in `V` space, all 1–2 cells
away: the grid uses all 72 bits of `V` directly, not "60 payload bits + 12 spare
distance bits". Under the mixing transform, those `V` neighbours correspond
through `A^-1` to valid names that are unrelated to the target name.
Guaranteeing a minimum visual distance across *all* names would still require
giving up values or adding a structured code, and is unnecessary for typo
detection.

The `2^72` space limits accidental random collisions, and there is no ordinal
cap — unlike the optional pair extension, which only uses `2^40` of its `2^48`
values through the ordinal codec. The `2^20`-call mining cost adds no barrier
for bare names, because any chosen 72-bit value encodes directly into a valid
name; for proof-bound names it makes targeting a fixed name/avatar expensive
(see the table above). The mixing step makes name lookalikes visually
distinct, but the avatar remains a visual check rather than a security
boundary.
