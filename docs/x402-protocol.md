# x402 Protocol Research

> Last updated: 2026-04-09

## Overview

x402 is an open payment protocol by Coinbase that gives HTTP 402 "Payment Required" its first real implementation. It enables machine-to-machine and human-to-machine micropayments over HTTP using stablecoins (primarily USDC) on blockchain networks.

- **Created by**: Coinbase, co-launched with Cloudflare
- **Open-sourced**: May 2025
- **Foundation**: x402 Foundation (Coinbase + Cloudflare)
- **License**: Apache-2.0
- **Repo**: https://github.com/coinbase/x402 (moved to x402-foundation/x402)
- **Website**: https://www.x402.org
- **Docs**: https://docs.x402.org

## Current Scale (as of April 2026)

- 75.41M transactions (last 30 days)
- $24.24M volume (last 30 days)
- 94K buyers, 22K sellers
- 2-second average settlement
- 10,000%+ YoY transaction growth

## Protocol Flow (V2)

```
Client                              Server                      Facilitator
  |                                   |                              |
  |-- GET /resource ----------------->|                              |
  |                                   |                              |
  |<-- 402 + PAYMENT-REQUIRED --------|                              |
  |    (base64-JSON header)           |                              |
  |                                   |                              |
  |  [decode requirements]            |                              |
  |  [select payment option]          |                              |
  |  [sign payment locally]           |                              |
  |                                   |                              |
  |-- GET /resource ----------------->|                              |
  |   PAYMENT-SIGNATURE: <base64>     |                              |
  |                                   |-- POST /verify ------------->|
  |                                   |<-- { isValid: true } --------|
  |                                   |-- POST /settle ------------->|
  |                                   |<-- { tx: "0x..." } ----------|
  |                                   |                              |
  |<-- 200 + PAYMENT-RESPONSE --------|                              |
  |    (base64-JSON: tx hash)         |                              |
```

## Wire Format (V2 HTTP Transport)

### Headers

| Header | Direction | Content |
|--------|-----------|---------|
| `PAYMENT-REQUIRED` | Server -> Client | Base64(JSON PaymentRequired) |
| `PAYMENT-SIGNATURE` | Client -> Server | Base64(JSON PaymentPayload) |
| `PAYMENT-RESPONSE` | Server -> Client | Base64(JSON SettlementResponse) |

### PaymentRequired (402 response)

```json
{
  "x402Version": 2,
  "error": "string",
  "resource": {
    "url": "string",
    "description": "string",
    "mimeType": "string"
  },
  "accepts": [
    {
      "scheme": "exact",
      "network": "eip155:8453",
      "amount": "100000",
      "asset": "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913",
      "payTo": "0xRecipient",
      "maxTimeoutSeconds": 60,
      "extra": { "name": "USD Coin", "version": "2" }
    }
  ]
}
```

### PaymentPayload (retry with payment)

```json
{
  "x402Version": 2,
  "resource": { "url": "...", "description": "...", "mimeType": "..." },
  "accepted": { /* mirror of selected PaymentRequirements */ },
  "payload": {
    "signature": "0x...",
    "authorization": {
      "from": "0xPayer",
      "to": "0xRecipient",
      "value": "100000",
      "validAfter": "1712000000",
      "validBefore": "1712000060",
      "nonce": "0xRandomBytes32"
    }
  }
}
```

### SettlementResponse (200 OK)

```json
{
  "success": true,
  "transaction": "0xTxHash",
  "network": "eip155:8453",
  "payer": "0xPayer"
}
```

## Payment Schemes

| Scheme | Description |
|--------|-------------|
| `exact` | Client authorizes exactly the amount requested. One-shot. |
| `upto` | Client authorizes up to a maximum; server charges actual cost. Good for variable-cost resources (LLM inference). |

## Supported Networks

### EVM (via EIP-3009 or Permit2)

| Network | CAIP-2 ID | Status |
|---------|-----------|--------|
| Base Mainnet | `eip155:8453` | Production |
| Base Sepolia | `eip155:84532` | Testnet |
| Polygon | `eip155:137` | Production |
| Polygon Amoy | `eip155:80002` | Testnet |
| Avalanche C-Chain | `eip155:43114` | Production |
| Avalanche Fuji | `eip155:43113` | Testnet |
| Sei | `eip155:1329` | Production |
| SKALE | `eip155:1187947933` | Production |

### Non-EVM

| Network | CAIP-2 ID | Token Support |
|---------|-----------|---------------|
| Solana Mainnet | `solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp` | Any SPL / Token-2022 |
| Solana Devnet | `solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1` | Any SPL / Token-2022 |
| Aptos Mainnet | `aptos:1` | Native fungible assets |
| Aptos Testnet | `aptos:2` | Native fungible assets |
| Stellar Mainnet | `stellar:pubnet` | Soroban tokens (SEP-41) |
| Stellar Testnet | `stellar:testnet` | Soroban tokens (SEP-41) |

### EVM Transfer Methods

| Method | Use Case |
|--------|----------|
| EIP-3009 | Tokens with `transferWithAuthorization` (USDC). Single signature, gasless. |
| Permit2 | Any ERC-20 via Uniswap's Permit2 contract. Optional gas sponsoring. |

## Facilitator Model

Facilitators are servers that verify and settle payments on behalf of resource servers. They abstract blockchain complexity (gas, RPCs, nonce management).

### Facilitator API

- `POST /verify` -- check if a signed payment payload is valid
- `POST /settle` -- broadcast the payment on-chain, return tx hash

### Known Facilitators

| Facilitator | Networks | Notes |
|-------------|----------|-------|
| Coinbase CDP | Base, Polygon, Solana | 1,000 free tx/month |
| Cloudflare | Base, Ethereum | Edge computing |
| OpenZeppelin | Stellar testnet/mainnet | Relayer model |
| BNB Chain Pieverse | BNB Chain | Instant settlement |
| AsterPay | EVM | EUR off-ramp via SEPA |
| Primev FastRPC | Ethereum mainnet | Fee-free, sub-200ms |
| Kora | Solana | Gasless SPL transfers |
| x402-rs (self-hosted) | EVM, Solana, Aptos | Docker, REST API |

## Design Principles

- **HTTP-native**: works with standard infrastructure (proxies, CDNs, load balancers)
- **Permissionless**: no accounts, API keys, or registration needed
- **Machine-friendly**: designed for AI agents to pay autonomously
- **Zero protocol fees**: no platform charges
- **Network-agnostic**: extensible to any blockchain via CAIP-2
- **Trust-minimizing**: facilitators can be self-hosted

## Ecosystem Partners

Stripe, AWS, Messari, Alchemy, Nansen, Vercel, Cloudflare, Google, Visa, thirdweb.

## Sources

- https://github.com/coinbase/x402
- https://www.x402.org
- https://docs.x402.org
- https://docs.cdp.coinbase.com/x402/welcome
- https://blog.cloudflare.com/x402/
- https://www.coinbase.com/developer-platform/discover/launches/x402
- https://github.com/coinbase/x402/blob/main/specs/transports-v2/http.md
- https://docs.x402.org/core-concepts/network-and-token-support
