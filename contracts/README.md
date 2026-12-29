# MNS Contracts (research)

Solidity research into a possible rate-limited ordinal allocator for the
optional two-word name extension. Nothing here is required by the `mns` Rust
crate, and no contract is deployed as part of this repository.

The default three-word naming scheme needs no contract, registry, server, or
network connection. See [`../design/names.md`](../design/names.md) for why
two-word names are treated as an optional allocator-backed extension.

## Prerequisites

- [Foundry](https://book.getfoundry.sh/getting-started/installation)

## Build and test

```bash
# Install test dependencies
forge install --no-git foundry-rs/forge-std
forge install --no-git colinnielsen/safe-tools
forge install --no-git safe-global/safe-contracts
forge install --no-git vectorized/solady

forge build
forge test
```

## Layout

```
src/    contract source
test/   forge tests (unit + Safe integration)
```
