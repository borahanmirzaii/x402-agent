//! # x402-agent
//!
//! A minimal, self-contained Rust x402 micropayment agent.
//!
//! Implements the full x402 V2 protocol flow:
//! - Parse `PAYMENT-REQUIRED` (base64-JSON) from HTTP 402 responses
//! - Build and sign `PAYMENT-SIGNATURE` payloads
//! - Retry the request with payment attached
//! - Handle `PAYMENT-RESPONSE` from 200 OK
//!
//! ## Network Support
//! | Network     | Scheme        | Chain ID            | Status |
//! |-------------|---------------|---------------------|--------|
//! | Base Sepolia| exact/EIP-3009| eip155:84532        | ✅ Full |
//! | Base        | exact/EIP-3009| eip155:8453         | ✅ Full |
//! | Stellar     | exact/SAC     | stellar:testnet     | ✅ Full |
//! | Stellar     | exact/SAC     | stellar:pubnet      | ✅ Full |
//! | Solana      | exact/SPL     | solana:devnet       | 🔧 Stub |
//!
//! ## Hackathon targets
//! - **Bags** (AI Agents / Solana): Use `SolanaExactSigner` stub → integrate SPL transfer
//! - **Stellar Hacks** (x402/Stellar): Use `StellarExactSigner`
//! - **Liquify** (Challenge 2 / EVM): Use `EvmEip3009Signer` on Base

pub mod agent;
pub mod client;
pub mod codec;
pub mod error;
pub mod evm;
pub mod facilitator;
pub mod mock_server;
pub mod stellar;
pub mod types;

pub use client::X402Client;
pub use error::X402Error;
pub use types::{
    Network, PaymentPayload, PaymentRequired, PaymentRequirements, PaymentResponse,
    SettleRequest, SettleResponse, VerifyRequest, VerifyResponse,
};
