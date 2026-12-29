# Names

MNS names are human-readable labels made from two frozen pools of short
syllable pieces.

The default scheme is **three-word names**, 72 bits in length, generated
offline from arbitrary input with a HashWX proof-of-work. Two-word names are an
optional extension: 48-bit names derived from allocator-assigned ordinals,
intended to be paired with an allocator (such as a blockchain registry) that
can safely rate-limit and assign unique ordinals.

## Three-word names (default)

A three-word name is three 8-letter words joined by dashes, e.g.
`negunihu-powanajo-himojajy`, for **26 characters** total. Every word is built
from two 3-letter pieces plus one vowel from each of two fixed vowel sets:

```
prefix + mid-vowel + suffix + end-vowel
```

- **prefix** and **suffix** — 3-letter pieces from two fixed lists (below),
- **mid-vowel** — one of `PREFIX_EXTRA_VOWEL = "iaou"`,
- **end-vowel** — one of `SUFFIX_EXTRA_VOWEL = "yaou"`.

So a word always reads consonant-vowel-consonant-vowel… and always ends in a
vowel. The vowels are squeezed in deliberately — `e` is left out because a
silent/weak `e` makes the word stumble (`wofe`-style breaks) and every word
closes cleanly.

### How a three-word name is generated

The crate hashes arbitrary input bytes (a document) with BLAKE3, mines a
HashWX proof whose domain-separated BLAKE3 digest has `K=20` leading zero bits,
and derives the 72-bit name as the first 72 bits of a domain-separated BLAKE3
hash of the winning proof digest. The name is then split into three 24-bit
words.

The winning 128-bit search counter is the nonce. Given the input document and
the proof (`NameProof`: counter, HashWX result, proof digest), anyone can
recompute the single HashWX call and check the name with `verify_name_proof`,
which is cheap compared with mining. (`generate_name` returns only the name;
`generate_name_with_proof` also returns the proof.)

- The same input always produces the same three-word name.
- Mining takes about `2^20` HashWX calls on average; verification needs one.
- There is no ordinal registration cap and no `2^40` limit: every 72-bit value
  is a valid three-word string, so all **`2^72` ≈ 4.7×10²¹** values are
  available.
- The proof-of-work is a practical work factor, not a guarantee of ASIC
  resistance, ownership, or global uniqueness. What it buys depends on whether
  a verifier checks the proof; see below.

### Bare names vs proof-bound names

**Bare names.** Every 72-bit value is a valid name, so anyone can encode a
chosen name or avatar directly (with no mining at all), and `A^-1` turns a
chosen avatar value into a valid name. For bare names the PoW adds no attacker
cost. The practical defenses are the 72-bit collision space, avatar mixing
(one-character name edits change 43–97 cells), and careful name/avatar checks.

**Proof-bound names.** To prove a name belongs to a document — for example a
canonical document containing the public keys you will sign with:

1. encode the document bytes, then mine with `generate_name_with_proof` to get
   the name and its `NameProof` (keep the counter/nonce);
2. publish the document and the name with the `NameProof` (which carries the
   counter/nonce) so anyone can check the binding;
3. a verifier runs `verify_name_proof(document, &proof)`, confirms the name,
   and can then verify signatures made by the private keys in the document.
   Never put secret keys in the document.

Anyone can replay a valid proof; it proves the name is the protocol output for
that document and nonce, not who mined it first. Ordering/ownership still needs
an external first-publication mechanism such as OpenTimestamps or a registry.

In this proof-bound mode the PoW is a real practical rate limit: a fresh bound
name costs about `2^20` HashWX calls, binding a *different* document/key to an
existing exact 72-bit name costs about `2^92` attempts, and reaching any of `M`
acceptable lookalikes or avatars costs roughly `2^20 · 2^72 / M` attempts.
ASICs can lower the constant, which is why this is practical deterrence rather
than a mathematical guarantee; timestamping establishes order independently.
See [avatars.md](./avatars.md) for the avatar-closeness costs.

No registry is needed to produce or display a three-word name. Two independent
generators can produce the same name by chance, but with a 72-bit space the
birthday collision probability is negligible at realistic scales (about
`N² / 2^73`; roughly one in ten billion for a million names). The scheme is a
deterministic naming and visual-identity tool, not an ownership proof by
itself.

Three-word names use 72-bit avatars — see [avatars.md](./avatars.md).

## Two-word names (optional extension)

A two-word name is two 8-letter words joined by a dash, e.g.
`mafojefo-logivada`, for **17 characters** total. It is available behind the
non-default `pair-names` Cargo feature. It uses the same word building blocks
and frozen piece lists as a three-word name, but has a 48-bit internal value
and only uses ordinals in `0..2^40` (**~1.1 trillion** names) through its
ordinal codec.

Two-word names are intended as an extension for an allocator that assigns
unique ordinals in order and rate-limits how quickly they are handed out. The
Solidity contract in [`contracts/`](../contracts/README.md) is research for one
possible rate-limited allocator; it is not required by the Rust crate.

### How an ordinal becomes a two-word name

The allocator hands out ordinals in order. To keep small numbers from being
special and worth squatting (`1`, `42`), the ordinal is scrambled with a fixed
48-bit Feistel permutation and then split into two 24-bit halves; each half
picks a prefix, a vowel, a suffix, and a vowel:

```
ordinal 0   → mafojefo-logivada
ordinal 1   → bugofema-fatagipa
ordinal 42  → wubizuko-mabakasa
```

The scrambling is one-to-one: every ordinal in the cap yields a different
name, and any two-word name can be turned back into its ordinal. The codec
only accepts ordinals below `2^40`, even though the internal value is 48 bits;
only `1/256` of the 48-bit values are reachable through the ordinal codec.

### Lookalikes and the allocator cap

Every name that's just a few characters off from yours is known up-front from
the frozen pool tables, so we can reverse each to its ordinal and see where it
would fall in the allocator's sequence. For `mafojefo-logivada`:

| how close | first such name | first ordinal | in the `2^40` cap? |
|---|---:|---:|---|
| 3 characters | `mafojemo-lonivaja` | 61,334,793 | yes |
| 2 characters | `fafojefo-zogivada` | 28,447,665,756 | yes |
| 1 character | `majojefo-logivada` | 1,465,657,709,275 | never — beyond the cap |

With a sequentially assigning allocator, closer lookalikes appear at later
ordinal positions, and a 1-character lookalike is beyond the cap entirely. An
allocator that also rate-limits how fast ordinals can be claimed makes those
positions expensive to reach. Pair avatars provide a visual check for
two-word names — see [pair-avatars.md](./pair-avatars.md).

### Why not generate two-word names offchain?

Encoding an arbitrary ordinal is deterministic and easy offline, but **the
current two-word scheme is not safe as a standalone offchain naming scheme**:

- The ordinal codec only spans `2^40` names. Picking random ordinals gives a
  birthday collision probability of about **36–39% at roughly one million
  names**, because `N² / (2·2^40)` is already around `0.5`.
- Even using arbitrary 48-bit values outside the ordinal codec would only
  give a `2^48` space; the collision probability reaches about 39% around
  16.8 million names (`2^24`).
- Without a shared allocator, two people can independently generate the same
  ordinal/name, and there is no way to decide who owns it. A cheap generator
  also lets someone grind for preferred strings or pair avatars.
- Adding proof-of-work would make grinding more expensive but would not fix
  the smaller name space or the lack of a unique allocation order.

So the design treats two-word names as an **optional extension** for a
rate-limited allocator. Offchain users can still call `PairName::from_ordinal`
for compatibility or local use, but they must supply unique ordinals
themselves and accept that duplicates are possible. The default standalone
scheme is the three-word 72-bit name.

## The two fixed piece lists

There are two frozen lists of **1,024 pieces each** — one for the prefix slot,
one for the suffix slot. The crate ships and uses the same lists (they live in
`mns/src/luts.rs`, together with the code that looks pieces up). Nothing is
generated at run time and nothing is generated later: the lists are fixed.

Pieces are 3 letters, built like **CVC** from:

| position | letters |
|---|---|
| first | `b d f g h j k l m n p r s t v w z` |
| middle | `a e i o u` |
| last | `b d f g h j k l m n p r s t v w z` |

Some letters are left out on purpose:

- `c` and `q` — confusing (a hard/soft pair, `c` reads like s/k/q).
- `x` and `y` — look like typos in the middle of a word (`syxy`, `nuxy`).

The lists started life as the old Urbit piece lists, were expanded, and the
expansions were ranked by how naturally the whole word flows in Spanish /
Italian / Portuguese / Catalan. Then the result was checked by blind testers
(name taste, not objective fact) — more on that at the bottom.

## Design goals, in one line each

- **Readable** — open syllables, always ends in a vowel, no tricky letters.
- **Safe** — banned 3-letter strings (`fuk`, `sik`, `jod`, …) are excluded from
  individual pieces; cross-boundary formations were measured when picking the
  lists but are not all eliminated (e.g. `bafakaby` contains `fak`).
- **Fair** — for the ordinal-based extension, every name has the same shape and
  the fixed permutation makes small ordinals look unremarkable.
- **Phishing resistant** — visible lookalikes are understood up front, and
  avatars add a separate visual check.

## Why the lists overlap (the one compromise)

A repeated-piece word like `zazozaza` exists only because the prefix and
suffix lists are not fully separate: **621 of the 1,024** prefix pieces are
also usable as suffixes. That overlap is the price of keeping the full name
space. There are only `17 × 5 × 17 = 1,445` possible CVC pieces, so two
1,024-entry lists cannot be disjoint. The maximum disjoint split (722/723)
would cut the per-word space roughly in half; the clean power-of-two
alternative, 512-piece lists, gives `2^44 ≈ 17.6 trillion` two-word values (or
`2^66` three-word values), and the ordinal codec only uses `2^40` of the
two-word space anyway.

## How the lists were picked (for the record)

The script that made them is gone; this is what was done once:

1. generated every possible 3-letter CVC piece from the alphabet;
2. dropped pieces that spell banned English/Romance words (`fuk`, `sik`, …);
3. seeded from the old Urbit lists and scored the rest by how the whole word
   flows in Spanish/Italian/Portuguese/Catalan;
4. kept the best 1,024 for each slot, minimising lookalike pieces and the
   overlap;
5. blind testers confirmed these read better than the old lists, and the lists
   were frozen.

There is taste in all of this — the lists reflect judgment as much as numbers.
They can change, but any change is a breaking change.
