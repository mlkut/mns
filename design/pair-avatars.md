# Pair avatars (two-word extension)

Pair avatars are the smaller 48-bit symmetric pixel grid that sits next to a
two-word name. They belong to the optional two-word ordinal extension described
in [names.md](./names.md), and are behind the non-default `pair-names` Cargo
feature. The default three-word names use the 72-bit avatar described in
[avatars.md](./avatars.md).

They are derived deterministically from the name's internal value, so the same
name always shows the same avatar, and they double as a quick visual check that
you've got the right name.

## How a pair avatar is made

Every two-word name has a fixed 48-bit internal value (the same permuted value
the name string is encoded from). The avatar is simply that value drawn on a
grid — nothing random, nothing stored.

1. **48 bits fill 11 source rows.** The source half-grid has rows of
   `2, 4, 5, 5, 5, 6, 5, 5, 5, 4, 2` cells, summing to 48. Each row runs from
   its outer edge to the centre column (column 5): the widest rows use columns
   0–5, while the top and bottom rows use only columns 4–5.
2. **The 6 source columns mirror to 11.** Each source cell lights its own cell
   and its mirror across the centre, so the 6 source columns become 11 drawn
   columns (6·2−1; the centre column is its own mirror).
3. **The 11-row silhouette shapes which cells the 48 bits fill.** The 11×11
   grid is a rounded disc — 3 cells wide at the very top and bottom, growing to
   7, then 9, and the middle row stretches across all 11. Reading the 48 bits
   row-major over this silhouette gives the pattern; here it is (each `[#]` is
   a cell the silhouette fills, `[ ]` is outside the avatar):

```
[ ][ ][ ][ ][#][#][#][ ][ ][ ][ ]
[ ][ ][#][#][#][#][#][#][#][ ][ ]
[ ][#][#][#][#][#][#][#][#][#][ ]
[ ][#][#][#][#][#][#][#][#][#][ ]
[ ][#][#][#][#][#][#][#][#][#][ ]
[#][#][#][#][#][#][#][#][#][#][#]
[ ][#][#][#][#][#][#][#][#][#][ ]
[ ][#][#][#][#][#][#][#][#][#][ ]
[ ][#][#][#][#][#][#][#][#][#][ ]
[ ][ ][#][#][#][#][#][#][#][ ][ ]
[ ][ ][ ][ ][#][#][#][ ][ ][ ][ ]
```

   Because the disc is left-right symmetric, the bits only need to describe
   its left half — each source cell fills its own cell **and** the mirror on
   the right. The `[#]`s above show the full mirrored silhouette.

Per bit, that means: a bit whose source cell is on the **centre column** turns
on **1 pixel**; every other bit turns on **2 pixels** (itself + the mirror).
The SVG is an 11×11 grid of squares (25 px cells, centred, single fill
colour).

Because the 48 bits map one-to-one onto the lit pattern, **no two different
names ever share an avatar** — they can only *look* similar.

## How close pair avatars can be

One changed bit = 1–2 pixels (~1.8 pixels per bit on average), so avatars `d`
bits apart differ by roughly `2·d` pixels. Here is how close the closest
allocated avatar gets to yours (`mafojefo-logivada`, ordinal 0) as an
allocator advances through ordinals — each one is a real avatar found by
scanning the actual codec:

| at ordinal | name (ordinal) | hidden pixels | avatar |
|---|---|---|---|
| _yours_ | `mafojefo-logivada` (0) | — | ![ordinal 0](assets/pair-avatars/o0-mafojefo-logivada.svg) |
| 199,229 | `lufihugo-lamihafa` (199,229) | 8 bits / 14 px | ![199,229](assets/pair-avatars/near-199229.svg) |
| 3,470,688 | `lubojido-zisivava` (3,470,688) | 7 bits / 13 px | ![3,470,688](assets/pair-avatars/near-3470688.svg) |
| 15,368,224 | `zufojegu-gotivoza` (15,368,224) | 6 bits / 9 px | ![15,368,224](assets/pair-avatars/near-15368224.svg) |
| 23,759,741 | `mafojasu-lopivada` (23,759,741) | 5 bits / 8 px | ![23,759,741](assets/pair-avatars/near-23759741.svg) |

The closest doppelgänger creeps closer only very slowly — advancing through
tens of millions of ordinals buys just a few pixels. A ≤2-bit twin is expected
only around 240 billion names (inside the `2^40` cap, which is ~1.1 trillion),
while a ≤1-bit twin is expected around 5.7 trillion names, beyond the cap.
Every avatar stays different by at least one pixel.

## Why aren't near-identical pairs simply impossible?

The ordinal codec only ever uses `2^40` of the `2^48` values — plenty of spare
room — so it's tempting to think avatars could be guaranteed far apart. They
can't: the 48-bit value is a scrambled bijection over the *whole* `2^48` space,
not a “40 payload + 8 spare bits” encoding. How close the nearest avatar gets
is set by how many allocated values happen to land within a few bits of yours.
Combined with the name-level lookalike resistance in [names.md](./names.md), a
would-be impersonator needs both a near-identical name *and* a near-identical
avatar, and neither comes within reach for the foreseeable future.
