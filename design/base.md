# Base spec

This document specifies the minimum required features for interoperability between mns implementations.

## Key types

Unlike pkarr, which hard-codes Ed25519 (a public key is always exactly 32 bytes), mns uses **type-prefixed keys**. Every key is serialized as:

```
<1 byte key type><key bytes, length depends on key type>
```

The type byte determines the key algorithm, public key length, and signature length. `KeyType::Ed25519 = 0` is the only implemented type today.

| Key type | Byte | Public key len | Signature len |
|----------|------|---------------|---------------|
| Ed25519  | 0x00 | 32            | 64            |

Adding a new key type later means adding a new match arm — no wire format changes to existing keys.

## ZSK (Zone Signing Key hash)

Because different key types can have different native lengths, they cannot be used directly as a fixed-size identity. Instead, mns derives a **ZSK** (zone signing key hash):

```
zsk = SHA256(key_type_byte || raw_key_bytes)
```

The ZSK is always 32 bytes regardless of key type. It is used to:

- **Identify** the keypair inside a [`SignedPacket`](#signedpacket) — recomputed at verification time from the embedded key.
- **Bind** records to a keypair — a verifier recomputes the ZSK from the key it just verified a signature against, rather than trusting a caller-supplied identity.

## SignedPacket

### Encoding

The canonical serialization for a signed mns packet is:

```
SignedPacket = key-type public-key signature timestamp dns-packet

key-type    =  1 OCTET ; key algorithm identifier (0x00 = Ed25519)
public-key  = 32 OCTET ; ed25519 public key (length implied by key-type)
signature   = 64 OCTET ; ed25519 signature over timestamp and DNS packet (length implied by key-type)
timestamp   =  8 OCTET ; big-endian UNIX timestamp in microseconds
dns-packet  =  * OCTET ; compressed encoded DNS answer packet, less than 1000 bytes
```

### DNS packet

Resource records use their original names directly — mns does **not** normalize record names against an encoded key hash (unlike pkarr, which appends a z-base-32 encoded public key as the TLD).

Because the relationship between a name and its keypair is established by the on-chain [registry](./registry.md), the signed packet does not need to carry the name as a DNS origin.

### Signing and verification

Signing follows the [bep_0044](https://www.bittorrent.org/beps/bep_0044.html) specification for signing Mutable Items (same as pkarr):

```
signable          = prefix dns-packet
prefix            = "3:seqi" timestamp "e1:v" dns-packet-length ":"
dns-packet        = * OCTET ; compressed encoded DNS answer packet, less than 1000 bytes
timestamp         = 1*DIGIT
dns-packet-length = 1*DIGIT
```

Verification steps:

1. Parse the key type byte to determine key and signature lengths.
2. Extract the public key and verify the signature over the signable bytes.
3. Parse the DNS packet.
4. Return the verified `SignedPacket` together with its computed ZSK.

A convenience `verify_for_zsk()` function additionally checks that the embedded ZSK matches an expected value — useful when the caller already knows which keypair should own the data.
