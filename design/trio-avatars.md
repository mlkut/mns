# Trio avatars

Trio avatars are the symmetric pixel grid that sits next to each **three-word**
name, e.g. `negunihu-powanajo-himojajy`. They are derived deterministically
from the name's 72-bit internal value, so the same name always shows the same
avatar, and they double as a quick visual check that you've got the right name.

The original 48-bit avatar for two-word names is a **pair avatar** — see
[avatars.md](./avatars.md). Each word carries 24 bits, so a two-word name draws
48 bits and a three-word name draws 72 bits.

Three-word names are generated locally by `mns-namegen`, not registered in the
capped two-word registry: there is no `2^40` cap, every 72-bit value is a valid
three-word string, and mining a fresh name takes about `2^20` HashWX calls.

![Example trio avatars rendered in a grid](../assets/screenshot-trio.png)

The Rust implementation and SVG/terminal renderers live in
[`mns-namegen/src/avatar.rs`](../mns-namegen/src/avatar.rs).

## How a trio avatar is made

Every three-word name has a fixed 72-bit internal value (three 24-bit words in
order). The trio avatar is simply that value drawn on a grid — nothing random,
nothing stored.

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

   Bits are read most-significant first (bit 71 to bit 0), left to right across
   each row's source cells and top to bottom across rows. The top row's source
   cells map to bits 71, 70, 69, 68; the bottom row's to bits 3, 2, 1, 0.

Per bit, that means: a bit on the **centre column** turns on **1 cell**; every
other bit turns on **2 cells** (itself and its mirror). There are 12 centre
source cells (one per row) and 60 off-centre ones, so a fully lit avatar has
`12 + 2·60 = 132` cells. Averaged over bit positions, a bit that is on lights
`132/72 = 11/6 ≈ 1.83` cells. A random trio avatar therefore lights about half
the silhouette — roughly 66 cells.

Because the 72 source cells map one-to-one onto the 72 bits, **no two different
three-word names ever share an avatar** — every one of the `2^72` values has a
distinct pattern.

### Why 13 wide × 12 tall?

The 13-column width keeps the mirrored centre column: 7 source columns become
13 drawn columns (7·2−1). The 12-row height is forced by parity. A top-to-bottom
symmetric disc with an odd number of rows has a full middle row whose source
half is 7 cells (odd), while paired rows above and below add even amounts — so
an odd-row 13-wide disc has an odd number of source cells and cannot equal 72.
An even number of rows has no centre row and can hold 72. (A full 7×12 source
half-grid has 84 cells; rounding the corners trims 3+2+1 from the top and 3+2+1
from the bottom, leaving 72.)

### Pair vs trio at a glance

| | pair avatar | trio avatar |
|---|---|---|
| words | 2 | 3 |
| bits | 48 | 72 |
| source cells per row (left-half silhouette) | 2, 4, 5, 5, 5, 6, 5, 5, 5, 4, 2 | 4, 5, 6, 7, 7, 7, 7, 7, 7, 6, 5, 4 |
| source columns → drawn columns | 6 → 11 | 7 → 13 |
| drawn grid | 11×11 | 13×12 |
| silhouette cells | 85 | 132 |
| silhouette cells per bit (all lit) | 85/48 ≈ 1.77 | 132/72 ≈ 1.83 |
| expected lit cells (random avatar) | ~42.5 | ~66 |
| chance a random value matches this avatar | `2^-48` | `2^-72` |

The pair row counts are the left-half source cells of its 11×11 silhouette; see
[avatars.md](./avatars.md) for its construction. Density is essentially
unchanged: about half of the silhouette is lit in both. The 13×12 shape is
visibly larger and wider than the 11×11 pair grid, so it also signals a
three-word name at a glance.

The trade-off is cell size. At the same display width, the trio SVG's 370×344
viewBox (16 px margins plus a 13×12 grid of 26 px cells) makes each cell about
14% narrower than the pair SVG's 318×318 viewBox (318/370 ≈ 0.86). Keep the
13×12 grid shape and check the smallest UI size used; below the size where a
one-cell change is visible, the extra resolution is lost.

## How close avatars can be

Two values differing in `d` source bits differ in between `d` and `2·d` drawn
cells: a differing centre bit changes 1 cell, and any other differing bit
changes 2. If `c` of the `d` differing bits are on the centre column, changed
cells = `2d − c`. On average `c = d/6`, so typical distance is about
`(11/6)·d ≈ 1.83·d` cells.

For example, here is a name generated by `mns-namegen` (for input
`trio avatar example`):

| | name | value distance | changed cells | avatar |
|---|---|---|---|---|
| example | `negunihu-powanajo-himojajy` | — | — | ![example](assets/trio-avatars/negunihu-powanajo-himojajy.svg) |
| illustrative neighbour | `tokumufu-powunajo-jidojady` | 5 bits | 9 cells | ![5-bit neighbour](assets/trio-avatars/near-5bits.svg) |

The second string was not generated by `mns-namegen`; it is the first name's
72-bit value with five bits flipped. Because the three-word codec is a
bijection, it is still a valid three-word name — a point that matters for the
work estimates below.

For a fixed target, assuming uniform 72-bit values, a random draw differs in
each bit with probability 1/2, so the chance it lands within `d` source bits is
the binomial tail `(C(72,0) + … + C(72,d)) / 2^72`:

| at most `d` bits apart | typical changed cells | chance per random value | random values per match | ≈ HashWX calls to mine one at `K=20` |
|---:|---:|---:|---:|---:|
| 0 | 0 | `2^-72` | `2^72` (4.7×10²¹) | `2^92` (5.0×10²⁷) |
| 1 | ~2 | `2^-65.8` | `2^65.8` | `2^85.8` |
| 3 | ~5.5 | `2^-56.1` | `2^56.1` | `2^76.1` |
| 5 | ~9 | `2^-48.1` | `2^48.1` (~3.1×10¹⁴) | `2^68.1` (~3.3×10²⁰) |
| 8 | ~15 | `2^-38.3` | `2^38.3` (~3.5×10¹¹) | `2^58.3` (~3.6×10¹⁷) |
| 10 | ~18 | `2^-32.8` | `2^32.8` (~7.4×10⁹) | `2^52.8` (~7.8×10¹⁵) |
| 12 | ~22 | `2^-27.9` | `2^27.9` (~2.5×10⁸) | `2^47.9` (~2.6×10¹⁴) |

The last column uses the local generator's expected `2^20` HashWX calls per
fresh name. It is the expected *mining* work for a random name to land this
close, not a barrier to constructing a chosen three-word string: the
illustrative neighbour above was obtained by flipping bits with no mining.

The extra 24 bits over pair avatars are the main random-sampling upgrade. A
random 72-bit value is 16.7 million times less likely to match a fixed value
exactly than a random 48-bit value, and roughly two million times less likely
to land within 5 bits. At the same number of uniformly random values, the
nearest trio value is several bits — roughly a dozen cells — farther away:

| random values considered | pair avatar nearest | trio avatar nearest |
|---:|---:|---:|
| `2^24` (~16.8 million) | ~7 bits / 12 cells | ~14 bits / 26 cells |
| `2^32` (~4.3 billion) | ~4 bits / 7 cells | ~11 bits / 20 cells |
| `2^40` (~1.1 trillion) | ~2 bits / 3.5 cells | ~8 bits / 15 cells |

These are the smallest distances at which the cumulative expected match count
reaches at least one from the same binomial calculation; actual distances vary
slightly around these estimates.

## Phishing resistance

The avatar is a visual fingerprint, not a password or a second secret. It
gives a quick visual check that the name is the one you expected; it is not a
proof of ownership.

- **Exact match:** distinct trio names never share an avatar. A random value
  equals a fixed avatar with probability `2^-72`, or about `2^92` HashWX calls
  to mine.
- **Random near-twins:** a value within 5 bits (about 9 of 132 cells) is
  expected only after about `2^48` random draws (`2^68` HashWX calls); a
  12-bit difference (about 22 cells) still needs about `2^28` random draws
  (`2^48` calls). For comparison, a pair avatar has a ~7-bit neighbour among
  only ~16.8 million random values.
- **Deliberately chosen names:** the codec is a public bijection, so flipping
  bits yields a valid three-word string at zero mining cost — the neighbour in
  the example table is exactly that. A one-bit change can be as small as one
  cell. The avatar helps a careful user notice a wrong name; it cannot stop
  someone from constructing a nearby string, so reading the name and the
  name-ownership rules remain essential.

## Why near-identical trio avatars aren't simply impossible

Every trio avatar has 72 one-bit neighbours, all 1–2 cells away: the mapping
uses all 72 bits directly, not "60 payload bits + 12 spare distance bits".
Guaranteeing a minimum visual distance would mean giving up values or adding a
code/lookup, breaking the property that the name's full value draws the avatar
directly.

For randomly produced names, resistance comes from the `2^72` space plus the
`2^20`-call mining cost, with no ordinal registration cap — unlike pair names,
which only use `2^40` of their `2^48` values because of the registration cap.
But geometry alone does not rule out crafted neighbours: every 72-bit value
encodes to a valid three-word name, so the avatar remains a visual check rather
than a security boundary.
