# Registration rate & the asymptotic name-space cap

This document explains *why* the registry paces registrations the way it does,
and how the constants on chain map to a concrete growth schedule.

## Goal: fast early, asymptotic forever

The registry's raw capacity is enormous: **2^40 names**, each a unique
two-word pronounceable name. If names were handed out at a constant rate it
would either flood the space (no anti-phishing pressure) or crawl to scale
(useless as an identity system).

We want three things at once:

1. **Reach meaningful scale as fast as a real network did.** Bluesky went from
   ~2M to ~50M accounts in roughly two years. A name registry that can't
   absorb that many registrations in that window is a nonstarter.
2. **Slow down increasingly as the space fills.** The reason is phishing: two
   names that are visually near-identical (`kufiwemo-kowopimo` vs
   `kufiwemo-kowodimo`) can be used to impersonate each other. The generated
   pools over a 2^48 space keep 1-character twins scarce far past the cap and
   make single-bit-flip neighbours
   maximally different; the residual risk is names only a few characters
   apart. The more names are taken, the more such close pairs necessarily
   exist; the design goal is to make close pairs rare for as long as
   possible.
3. **Never actually fill the space.** The space is an asymptote, not a ceiling.

This mirrors Bitcoin's halving: emissions are fastest early and decay to zero
forever without ever quite exhausting the supply.

## The on-chain mechanism

Registration is gated by a token bucket. Each name costs one token; each
`register()` consumes a whole batch (BATCH_SIZE = 256) of tokens.

The bucket's *refill rate* is not constant. It is proportional to how much of
the name space is still unclaimed:

```
rate(n) = BASE_REFILL_RATE * ((MAX_NAMES - n) / MAX_NAMES) ^ REFILL_DECAY
```

tokens per REFILL_PERIOD (one day), where:

- `n` is the number of registered names (batches.length * BATCH_SIZE),
- `MAX_NAMES = 2^40` is the asymptote,
- `BASE_REFILL_RATE = 2^16` is the rate at occupancy zero,
- `REFILL_DECAY = 1` is the exponent (1 = linear proportional decay).

Because occupancy only changes inside `register()`, the rate is constant
between registrations, so token-bucket accrual stays **piecewise exact** - the
dynamic rate costs no precision and no extra state. The rate never quite hits
zero: it is floored at `MIN_REFILL_RATE = 1` token/day, and `register()`
additionally refuses to create a batch beyond `MAX_BATCHES = MAX_NAMES / 256`,
a backstop that will in practice never be reached.

## The resulting schedule

At the default constants (`BASE_REFILL_RATE = 2^16`, `MAX_NAMES = 2^40`,
`REFILL_DECAY = 1`), with `r0` = 65,536 names/day at launch:

| names n          | approx. year | names/day | names within 2 chars of another |
|------------------|-------------:|----------:|-------------------------------:|
| 50M              |           2  |   ~65,500  | 0.5% |
| 100M             |           4  |   ~65,500  | 0.9% |
| 250M             |          10  |   ~65,500  | 2.3% |
| 1B               |          40  |   ~65,500  | 9% |
| 2B               |          80  |   ~65,500  | 17% |
| 4B               |         160  |   ~65,500  | 31% |
| 8B               |         320  |   ~65,500  | 53% |

(Times solve `n(t) = MAX_NAMES * (1 - exp(-r0*t/MAX_NAMES))`.)

Two features worth noting:

- **Early rate is essentially flat.** At 2^32 names - 0.4% of the space - the
  rate has only fallen ~0.4%. The proportionally-to-remaining schedule shows
  up as *doubling times doubling* (1B@40y, 2B@80y, 4B@160y), not as a steep
  early drop. If a steeper early slowdown is ever wanted, raise `REFILL_DECAY`
  (rate ~ (1 - n/C)^k) without changing the shape of the asymptote.
- **1-char twins stay scarce.** With ~281T possible names and a 1T cap, the
  exposure metric is "names within a couple of characters of another", and it
  stays in low digits through the first billion registrations (see
  [names](./names.md)).

## Why 2^40 and why not an absolute "safe number"

An appealing idea is: find the largest `n` such that *no two* registered names
are "too close", then cap the registry there. The problem is that the numbers
are tiny, even at 2^48:

- No pair within 2 changed characters (whole name): first violation at
  **ordinal ~109,648**.
- No pair within 1 changed character: first at **ordinal ~265,572**.
- Identical first words (benign, still 10+ characters different): first at
  **ordinal ~235** - an inescapable consequence of the 2^20 word space.

So an absolute guarantee buys ~110k-265k names - far short of the scale goal;
worse, nothing can remove the identical-word collisions that arrive in the
low hundreds. Close pairs are therefore guaranteed to exist; the cap controls
*how many* and *how likely*, not *whether*. The 2^40 asymptote with a decaying
rate gives the best achievable policy:

- reach 50M names at Bluesky pace (~2 years), and
- keep the *fraction* of names sitting within typo-distance of another
  registered name low essentially forever - it crosses ~10% only after ~1B
  names.

For reference, the original 256-entry Urbit-derived lists performed worse on
both axes AND were built on the same pronounceable principle: a 1-character
twin first appeared at ordinal ~200,704 and a 2-character twin at ordinal
~47,250. An intermediate all-vowel experiment pushed the 1-character twin to
"never" but produced unpronounceable names (`ekogjuru-ojonyhiw`) and was
abandoned. See [names.md](./names.md) for the full history and measurements.

Doubling the space (or lengthening the name format) is a future migration if
human-perception distance ever needs more room; the schedule above gives
centuries to get there.