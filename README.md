# x402-agent

A minimal, self-contained Rust x402 micropayment agent with an **AI-powered autonomous payment agent** for the [Stellar Hacks 2026](https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp) hackathon.

Implements the full [x402 V2 protocol](https://github.com/coinbase/x402) client-side:
automatic 402 detection, payment signing (EVM EIP-3009 + Stellar Soroban), and retry
— all without the TypeScript reference SDK. The **first and only Rust x402 client with native Stellar Soroban support**.

## Stellar Hacks Demo

An autonomous AI agent that discovers, evaluates, and pays for data on Stellar using x402:

```
╔══════════════════════════════════════════════════════════╗
║   Stellar x402 AI Agent — Autonomous Data Discovery     ║
╚══════════════════════════════════════════════════════════╝

Agent wallet : GCFIRY65OQE7DFP5KLNS2PF2LVZMUZYJX4OZIEQ36N2IQANUB5XVYOJR
Network      : stellar:testnet

═══ Phase 1: Endpoint Discovery ═══

[PAID ✓] http://server/weather   — 50000 atomic units ($0.05 USDC)
  → Claude: "YES — Weather data is useful for cross-referencing market conditions."
[PAID ✓] http://server/crypto    — 75000 atomic units ($0.075 USDC)
  → Claude: "YES — Crypto prices are essential for trading signal generation."
[SKIP ✗] http://server/news      — 100000 atomic units ($0.10 USDC)
  → Claude: "NO — News headlines are not actionable enough to justify the cost."

═══ Agent Report ═══
  Payments made  : 2
  Total spent    : 125000 atomic units ($0.125 USDC)
  Data sources   : 2
```

### Quick Start

```bash
# Demo mode (no keys needed — uses local mock server)
cargo run --example stellar_agent -- --demo

# Real mode (Stellar testnet + Claude AI decisions)
STELLAR_SECRET_KEY=S... ANTHROPIC_API_KEY=sk-... cargo run --example stellar_agent
```

### Run the Data Server

```bash
# Start the x402-gated data server
cargo run --bin x402-data-server -- --port 3000

# Endpoints:
#   GET /          free     — server info
#   GET /weather   $0.05    — weather data (Stellar x402)
#   GET /crypto    $0.075   — crypto prices (Stellar x402)
#   GET /news      $0.10    — news headlines (Stellar x402)
```

### Architecture

```
┌─────────────┐     ┌──────────────────┐     ┌──────────────────┐
│  AI Agent   │────▶│  Data Server     │────▶│  OpenZeppelin    │
│  (Claude +  │     │  (axum, x402)    │     │  Facilitator     │
│   Stellar   │◀────│                  │◀────│  (Stellar)       │
│   Signer)   │     └──────────────────┘     └──────────────────┘
│             │                                       │
│  1. Probe   │     Payment flow:                     │
│  2. Evaluate│     GET → 402 → sign → retry → 200   │
│  3. Pay     │                                       ▼
│  4. Collect │                              ┌──────────────────┐
└─────────────┘                              │  Stellar Testnet │
                                             │  (on-chain tx)   │
                                             └──────────────────┘
```

---

---

## Protocol Overview

```
Client                           Server
  │                                │
  │── GET /resource ───────────────▶│
  │                                │
  │◀── 402  PAYMENT-REQUIRED ──────│
  │    (base64-JSON header)        │
  │                                │
  │  [sign payment locally]        │
  │                                │
  │── GET /resource ───────────────▶│
  │   PAYMENT-SIGNATURE: <base64>  │
  │                                │
  │◀── 200  PAYMENT-RESPONSE ──────│
  │    (base64-JSON header)        │
```

The `PAYMENT-REQUIRED` header carries an array of `PaymentRequirements` —
the client picks one it can sign, builds a signed `PaymentPayload`, and
retries. No on-chain gas is paid by the client; a facilitator broadcasts
the transfer.

---

## Supported Schemes

| Network | Scheme | Token | Facilitator |
|---------|--------|-------|-------------|
| Base mainnet (`eip155:8453`) | `exact` EIP-3009 | USDC | [x402.org/facilitator](https://x402.org/facilitator) |
| Base Sepolia (`eip155:84532`) | `exact` EIP-3009 | USDC | [x402.org/facilitator](https://x402.org/facilitator) |
| Stellar pubnet (`stellar:pubnet`) | `exact` Soroban SAC | USDC | [channels.openzeppelin.com/x402](https://channels.openzeppelin.com/x402) |
| Stellar testnet (`stellar:testnet`) | `exact` Soroban SAC | USDC | [channels.openzeppelin.com/x402/testnet](https://channels.openzeppelin.com/x402/testnet) |

---

## Quick Start

### Prerequisites

```bash
# Rust 1.84+ required (for stellar-xdr 26)
rustup update stable
```

### Build

```bash
git clone https://github.com/yourname/x402-agent
cd x402-agent
cargo build --release
```

### Environment

```bash
cp .env.example .env
# Edit .env with your keys
```

Required variables:

| Variable | Description |
|----------|-------------|
| `EVM_PRIVATE_KEY` | 32-byte secp256k1 key (hex, no `0x`) |
| `STELLAR_SECRET_KEY` | Stellar secret key (`S...` strkey) |

---

## CLI Usage

### Pay for a resource

```bash
# EVM (Base Sepolia USDC)
x402-agent pay \
  --url https://api.example.com/protected \
  --evm-key $EVM_PRIVATE_KEY

# Stellar testnet USDC
x402-agent pay \
  --url https://api.example.com/stellar-resource \
  --stellar-key $STELLAR_SECRET_KEY
```

### Probe (show 402 details without paying)

```bash
x402-agent probe --url https://api.example.com/protected
```

### Start local mock server

```bash
x402-agent mock --port 4021
# → http://127.0.0.1:4021/free   (always 200)
# → http://127.0.0.1:4021/paid   (402 → accept payment → 200)
```

---

## Library Usage

Add to `Cargo.toml`:

```toml
[dependencies]
x402-agent = { path = "../x402-agent" }
tokio = { version = "1", features = ["full"] }
```

```rust
use x402_agent::{X402Client, evm::EvmEip3009Signer, stellar::StellarExactSigner};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let client = X402Client::builder()
        .evm_signer(EvmEip3009Signer::from_hex("0xYourPrivateKey")?)
        .stellar_signer(StellarExactSigner::from_secret_key("SYourSecretKey")?)
        .max_payment_usdc(0.10)   // refuse to pay more than $0.10 per request
        .facilitator("https://x402.org/facilitator")
        .build();

    let resp = client.get("https://api.example.com/protected").await?;
    println!("{}", resp.text().await?);
    Ok(())
}
```

### Sign EVM payment manually

```rust
use x402_agent::evm::EvmEip3009Signer;

let signer = EvmEip3009Signer::from_hex("0xYourKey")?;
println!("Ethereum address: {}", signer.address()?);

// sign() returns a ready-to-send PaymentPayload
let payload = signer.sign(&payment_requirements)?;
```

### Sign Stellar payment manually

```rust
use x402_agent::stellar::StellarExactSigner;

let signer = StellarExactSigner::from_secret_key("SYourKey")?;
println!("Stellar account: {}", signer.account_id());

let payload = signer.sign(&payment_requirements)?;
```

---

## Architecture

```
x402-agent/
├── src/
│   ├── lib.rs            Public API (re-exports X402Client, signers, types)
│   ├── types.rs          x402 V2 wire types (PaymentRequired, PaymentPayload, etc.)
│   ├── error.rs          X402Error enum
│   ├── codec.rs          base64(JSON) header encode/decode
│   ├── client.rs         X402Client — auto-pays 402 responses
│   ├── facilitator.rs    FacilitatorClient — /verify and /settle endpoints
│   ├── mock_server.rs    Local axum server for testing
│   ├── evm/
│   │   ├── mod.rs        EvmEip3009Signer
│   │   ├── eip712.rs     EIP-712 domain separator, struct hash, digest
│   │   └── eip3009.rs    TransferWithAuthorization payload builder
│   └── stellar/
│       ├── mod.rs        StellarExactSigner, strkey encode/decode
│       └── xdr.rs        Soroban SAC transfer XDR builder
├── examples/
│   ├── bags_agent.rs     Bags hackathon adapter (Solana-first, EVM fallback)
│   ├── stellar_hacks.rs  Stellar Hacks adapter (Stellar testnet)
│   └── liquify_demo.rs   Liquify Challenge 2 adapter (EVM x402)
└── .env.example
```

### EVM signing (EIP-3009)

```
domain_separator = keccak256(
  typeHash || keccak256(name) || keccak256(version) || chainId || verifyingContract
)
struct_hash = keccak256(
  typeHash || from || to || value || validAfter || validBefore || nonce
)
digest = keccak256(0x1901 || domain_separator || struct_hash)
sig = secp256k1_sign(privkey, digest)   →  r(32) || s(32) || v(1),  v ∈ {27, 28}
```

### Stellar signing (Soroban auth entry)

```
preimage = XDR(HashIdPreimageSorobanAuthorization {
  network_id: SHA-256(passphrase),
  nonce: random i64,
  signature_expiration_ledger: u32,
  invocation: SorobanAuthorizedInvocation { ContractFn("transfer", args) }
})
auth_hash = SHA-256(preimage_xdr)
sig = ed25519_sign(seed, auth_hash)    →  64 bytes

payload = {
  "public_key": Bytes(32-byte pubkey),
  "signature":  Bytes(64-byte ed25519 sig)
}
```

The relayer (OpenZeppelin facilitator) adds the fee, source account, and envelope
signature — the client never touches gas.

---

## Hackathon Adapters

### Bags Hackathon (Solana/EVM, deadline Jun 1)

```bash
cargo run --example bags_agent -- \
  --evm-key $EVM_PRIVATE_KEY \
  --url https://bags-api.example.com/agent
```

`examples/bags_agent.rs` — targets the Bags AI Agents track. Pays in USDC on
Base Sepolia and falls back to a local mock server when no real endpoint is available.

### Stellar Hacks: Agents (Stellar, deadline Apr 13)

```bash
cargo run --example stellar_hacks -- \
  --stellar-key $STELLAR_SECRET_KEY \
  --url https://stellar-resource.example.com/paid
```

`examples/stellar_hacks.rs` — targets the Stellar Hacks Agents track. Signs
Soroban SAC transfers using USDC on Stellar testnet via the OpenZeppelin facilitator.
Includes a mock server fallback for demo purposes.

### Liquify Indexer API / Challenge 2 (EVM, deadline Jun 13)

```bash
cargo run --example liquify_demo -- \
  --evm-key $EVM_PRIVATE_KEY \
  --endpoint https://indexer.liquify.io/api/data
```

`examples/liquify_demo.rs` — targets Liquify Challenge 2 (x402-gated API access).
Fetches paginated data from a Liquify-style indexer endpoint, paying per request.

---

## Testing

```bash
# Unit tests (EIP-712 digest, EIP-3009 payload, Stellar strkey roundtrip)
cargo test

# Integration test against local mock server
cargo run -- mock --port 4021 &
cargo run -- pay --url http://127.0.0.1:4021/paid --evm-key 0000000000000000000000000000000000000000000000000000000000000001
```

---

## Crate Dependencies

| Crate | Purpose |
|-------|---------|
| `k256` | secp256k1 ECDSA signing (EVM EIP-3009) |
| `sha3` | Keccak-256 (EIP-712) |
| `ed25519-dalek` | ed25519 signing (Stellar Soroban auth) |
| `sha2` | SHA-256 (Stellar auth hash) |
| `stellar-xdr 26` | Soroban XDR serialization |
| `reqwest 0.12` | HTTP client |
| `axum 0.7` | Mock server |
| `clap 4` | CLI |

---

## License

Apache-2.0
