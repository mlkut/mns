# Resolvers

Resolvers are long-running HTTP servers that cache MNS signed packets and serve them to clients. Unlike pkarr relays, MNS resolvers **do not** connect to a DHT — the authoritative binding between a name and its zone signing key (ZSK) comes from the [on-chain registry](./registry.md), not from the packet itself.

## Trust model

A resolver maintains two sources of truth:

1. **Name → ZSK** — synced from the MNS Registry contract on Rootstock. The resolver watches contract events (`BatchRegistered`, `BatchUpdated`, `EntryCreated`, `EntryUpdated`) and stores the current ZSK for each ordinal in a local database.
2. **ZSK → signed packet** — published by the key holder via `PUT`. The resolver caches the raw signed packet and cryptographically verifies it against the stored ZSK before serving it.

A signed packet is only accepted if its embedded public key's ZSK matches the on-chain ZSK for the name. This prevents a key holder from publishing records for a name they don't own.

## API

Public resolvers should set CORS headers to allow browser access.

### Content types

| Media type | Usage |
|-----------|-------|
| `application/mns.mlkut.org#payload` | Signed packet wire format (PUT body, GET binary response) |
| `application/octet-stream` | Also accepted on PUT |
| `text/html` | Browser-friendly GET response |

### PUT

Publish a signed packet for a name.

```
PUT /:name HTTP/2
Content-Type: application/mns.mlkut.org#payload
Access-Control-Allow-Origin: *

<body: raw SignedPacket bytes>
```

On receiving a PUT request, the resolver:

1. Verify the URL path contains a valid MNS [Name](./names.md). If not → `400 Bad Request`.
2. Parse and verify the body as a [SignedPacket](./base.md#signedpacket). If the signature is invalid or the DNS packet won't parse → `400 Bad Request`.
3. Verify the embedded name in the packet matches the URL name → `400 Bad Request` on mismatch.
4. Compute the ZSK from the embedded public key and look up the expected ZSK in the local store. If the name is not registered on-chain → `404 Not Found`.
5. If the ZSK does not match → `403 Forbidden` (this key is not authorized for this name).
6. Store the signed packet in the local cache → `204 No Content`.

#### Errors

| Status | When |
|--------|------|
| `400` | Invalid name in URL, malformed packet, invalid signature, name mismatch between URL and packet |
| `404` | Name does not exist in the on-chain registry |
| `403` | Packet's ZSK does not match the on-chain ZSK for this name |
| `413` | Payload too large (max ~1100 bytes for a signed packet) |
| `429` | Rate limited |

### GET

Retrieve the signed packet for a name.

```
GET /:name HTTP/2
Accept: application/mns.mlkut.org#payload
Access-Control-Allow-Origin: *
```

On receiving a GET request, the resolver:

1. Verify the URL path contains a valid MNS Name → `400` if not.
2. Look up the ZSK for the name in the local store. If not found → `404 Not Found` (name not registered on-chain).
3. Look up the cached signed packet for the name. If not found → `404 Not Found` (not published yet).
4. Call `verify_for_zsk()` on the packet to cryptographically verify the signature and confirm the embedded ZSK matches the on-chain ZSK.
5. Negotiate the response format:
   - `Accept: application/mns.mlkut.org#payload` → return `200` with raw packet bytes and `Content-Type: application/mns.mlkut.org#payload`.
   - `Accept: text/html` or `Accept: */*` (browser) → return `200` with an HTML page rendering the packet metadata, avatar, and DNS records.
   - Query param `?format=payload` forces binary response.
   - Query param `?format=html` forces HTML response.

If verification fails in step 4, the cached packet is stale (the on-chain ZSK changed). The resolver should evict it and return `404`.

#### Errors

| Status | When |
|--------|------|
| `400` | Invalid name in URL |
| `404` | Name not on-chain, or no packet published, or packet is stale (ZSK changed on-chain) |
| `429` | Rate limited |

## Caching

The resolver maintains an internal cache of signed packets. Packets are evicted when:

- A newer packet with a higher timestamp is PUT for the same name.
- The on-chain ZSK changes for the name (detected during GET verification or via the background syncer).
- A TTL-based eviction policy (future).

## Background syncer

The resolver runs a background task that polls the MNS Registry contract for state changes:

1. **Startup** — query `nextOrdinal()` to discover the registered ordinal space, then iterate batch ordinals and call `getZoneConfig()` to populate the local ZSK store.
2. **Ongoing** — poll `eth_getLogs` for `BatchRegistered`, `BatchUpdated`, `EntryCreated`, and `EntryUpdated` events. For each event, compute `Name::from_ordinal(ordinal)` and upsert the ZSK into the local store.
3. **Reorg safety** — event queries use `BlockNumberOrTag::Safe` as the upper bound. A configurable lookback window is maintained so that reorged events within the window are re-fetched and re-processed.

## Relation to pkarr relays

MNS resolvers serve a similar role to [pkarr relays](https://pkarr.org/relays) — they cache signed packets and expose them over HTTP. The key differences:

| Aspect | Pkarr relay | MNS resolver |
|--------|-------------|--------------|
| Identity in URL | z-base-32 encoded public key | Human-readable MNS Name |
| Key-to-name binding | Implicit (key is the name) | On-chain registry |
| Verification | Signature only | Signature + ZSK match against registry |
| DHT | Required (relay bridges to DHT) | None (registry is the source of truth) |
| Payload format | BEP44 bencoded seq + v | Raw SignedPacket bytes |
| Content type | `application/pkarr.org/relays#payload` | `application/mns.mlkut.org#payload` |
