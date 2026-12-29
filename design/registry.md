# On-chain registry

The mapping between mns names and public keys is maintained by a smart contract (the MNS Registry), deployed on an Ethereum-compatible chain.

## Registry interface

The registry provides:

- **Register** — associate an mns name with a public key for a given duration.
- **Update** — change the public key for an existing name.
- **Lookup** — given an mns ordinal, return the associated public key.
- **Has entry** — check whether an ordinal is registered.

## Registration pacing

Registrations are rate-limited by a token bucket whose refill rate decays as
the name space fills, so the registry approaches its 2^40-name capacity
asymptotically: fast at launch (Bluesky-scale growth, ~50M names in ~2 years)
and increasingly slowly afterwards, keeping typo-close (phishable) pairs of
names rare for as long as possible. The design rationale and schedule are
documented in [`rate_limit.md`](./rate_limit.md).

## Verification flow

1. Resolve an mns name to its ordinal (via the LUT).
2. Look up the ordinal in the registry to get the public key.
3. Fetch the signed packet from the network.
4. Call `verify()` on the packet to obtain the signed data and ZSK.
5. (Optional) Call `verify_for_zsk()` to confirm the packet's ZSK matches the public key's ZSK.

Because the registry is the source of truth for name-to-key binding, the signed packet does not need to embed the name or use it as a DNS origin.
