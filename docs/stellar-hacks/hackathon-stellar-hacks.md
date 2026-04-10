# Stellar Hacks: Agents Hackathon

> Last updated: 2026-04-09

## Overview

- **Platform**: DoraHacks
- **URL**: https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp
- **Focus**: x402 protocol on Stellar network + Stripe MPP
- **Deadline**: April 13, 2026 (per codebase references)

## Requirements

- Must use x402 protocol on Stellar (testnet or mainnet)
- Must demonstrate machine-to-machine payment flows
- Public GitHub repo required
- 2-3 minute demo video required

## Technical Stack

- **Network**: Stellar testnet (`stellar:testnet`) or mainnet (`stellar:pubnet`)
- **Token**: USDC via Soroban Asset Contract (SAC)
- **Facilitator**: OpenZeppelin Relayer
  - Testnet: https://channels.openzeppelin.com/x402/testnet
  - Mainnet: https://channels.openzeppelin.com/x402
- **Auth**: Soroban authorization entries (ed25519 signed)

## x402 on Stellar (Technical)

Stellar uses Soroban smart contracts for x402. The flow:

1. Client builds a Soroban tx calling `transfer(from, to, amount)` on the SAC
2. Client signs the Soroban auth entries with ed25519 key
3. Transaction envelope has NO signatures (relayer adds fee source + submits)
4. Base64 XDR of the transaction is the payload
5. Facilitator verifies auth entries, simulates, then submits via relayer

### Soroban Auth Signing

```
preimage = XDR(HashIdPreimageSorobanAuthorization {
    network_id: SHA-256(passphrase),
    nonce: random i64,
    signature_expiration_ledger: u32,
    invocation: SorobanAuthorizedInvocation { ContractFn("transfer", args) }
})
auth_hash = SHA-256(preimage_xdr)
sig = ed25519_sign(seed, auth_hash)
```

### Key Addresses

- USDC SAC (testnet): `CBIELTK6YBZJU5UP2WWQEZTMKZVPXRXWCHOVFBF3GFJ67ZVEF2CTALI`
- Network passphrase (testnet): `Test SDF Network ; September 2015`
- Network passphrase (mainnet): `Public Global Stellar Network ; September 2015`

## Our Crate's Status

**Full Stellar support implemented**:
- `StellarExactSigner` -- ed25519 signing
- Soroban SAC transfer XDR builder
- Custom strkey encode/decode (base32, CRC-16)
- Auth entry signing with proper preimage hashing
- OpenZeppelin facilitator client

## What to Build for Submission

The `examples/stellar_hacks.rs` adapter is ready. To complete:
1. Deploy a real x402-gated API endpoint (server side)
2. Use real STELLAR_SECRET_KEY funded on testnet
3. Demonstrate real testnet transactions in demo video
4. Show the full flow: probe -> discover -> pay -> receive data

## Sources

- https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp
- https://stellar.org/blog/foundation-news/x402-on-stellar
- https://docs.x402.org/core-concepts/network-and-token-support
