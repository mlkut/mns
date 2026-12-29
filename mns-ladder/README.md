# mns-ladder

A real HashWX+BLAKE3 demonstration of progressively shorter MNS aliases.

- Every alias is found by an actual HashWX search, not a toy hash.
- BLAKE3 is used for the identity, challenge, proof digest, and name derivation.
- Four-word aliases are practically instant; three-word aliases take a few
  seconds on one thread; two and one word are projections.

```sh
cargo run --release -p mns-ladder
```

The CLI benchmarks HashWX on this machine, mines a real 4-word alias, mines a
real 3-word alias with progress, then projects 2 and 1 word. It shows attack
work in HashWX calls and estimated attacker time under an explicit adversary.

## Actual targets

A tier with `N` name bits and `K` required proof bits has expected work:

- to mint: `2^K` HashWX calls;
- to target one chosen name: `2^(N+K)` HashWX calls;
- to exhaust every name: about `(N*ln(2) + 0.577)` times the targeted work.

The targets are fixed protocol constants:

| Tier | Name bits `N` | Work bits `K` | Expected mint | Target-attack work |
|---|---:|---:|---:|---:|
| 4 words | 96 | 8 | 256 calls | 2^104 calls |
| 3 words | 72 | 20 | 1,048,576 calls | 2^92 calls |
| 2 words | 48 | 44 | 2^44 calls | 2^92 calls |
| 1 word | 24 | 68 | 2^68 calls | 2^92 calls |

The floor is 2^92 HashWX calls. Three-, two-, and one-word tiers sit exactly on
that targeted-attack floor; four words is 4096x above it. From three words
down, each shorter tier costs 2^24 times as much to mint as the tier above it.
The one-word exhaustive cost is lower than the two-word exhaustive cost because
its name space is smaller, but it still clears the same targeted floor.

`2^(N+K)` is the expected work to produce an alias matching one **chosen** name.
A collision between two independently minted aliases is much cheaper by the
birthday bound—about `2^(N/2+K)` HashWX calls—which is why the words are an
abbreviation, not a globally unique identifier.

HashWX returns 64 bits, which is not enough for `K = 68`. The proof therefore
uses its full 128-bit search counter and a 256-bit BLAKE3 result digest:

```
batch   = counter / 463                    (128-bit)
seed    = BLAKE3("mns-ladder/pow/hashwx-seed/v1" || challenge || batch_be16)
raw     = HashWX(seed).exec(counter % 463)
digest  = BLAKE3("mns-ladder/pow/hashwx-result/v1" || challenge || counter_be16 || raw_be8)
valid   = digest has at least K leading zero bits
```

One HashWX function is generated per 463 attempts, as upstream recommends.
The 128-bit counter space is necessary: targeting the floor takes an expected
`2^92` attempts, and the full exhaustion cost still fits inside `2^128`.

## Time and “worst case” estimates

Work counts are expected values under the random-oracle model for BLAKE3 and the
HashWX function family. A probabilistic search has no finite upper bound and no
positive lower bound on runtime—an attacker can get lucky or unlucky—so the CLI
uses an explicit, aggressive adversary for the time estimate:

- reference HashWX rate: 275,000 calls/s per hardware thread (upstream
  16-thread benchmark of 4.4M calls/s with 463-nonce batches, divided by 16),
  not the speed of the demo laptop;
- default adversary: 1,000,000 hardware threads at 1,000× per-thread speedup;
- change with `--attacker-cores` and `--attacker-speedup`.

Times for minting are estimates at the measured HashWX rate on this machine.
Two-word and one-word projections also show ideal linear scaling across the
machine's available logical cores.

## HashWX and ASICs

HashWX's documentation explicitly does **not** claim ASIC resistance. It is
designed against ordinary GPU speedups; an ASIC could be built. Work targets
can be raised or the proof suite replaced for new aliases, but old aliases keep
their birth proof. The CLI prints the speedup an ASIC would need to bring the
floor target down to one year at the assumed thread count, so the size of that
bet is visible instead of hidden.

No proof-of-work can promise permanent ASIC resistance. This implementation
makes the work exact, the external assumption explicit, and the suite easy to
replace without pretending the guarantee is absolute.

## Other constraints

- Live mining uses one thread, real HashWX, the simplified upstream-recommended
  463-nonce batch lifetime, and no fake hash-rate cap.
- The multi-word strings use the frozen 24-bit MNS word codec but are not
  accepted by the existing two-word `mns::Name` parser.
- HashWX is vendored at upstream commit
  `74b567a31276a4c5d7cb232a5b7639467f49f961` under
  `vendor/hashwx/` (LGPL-3.0-or-later); its license and upstream record are
  included there.
