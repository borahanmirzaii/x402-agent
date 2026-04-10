//! x402 V2 protocol wire types.
//!
//! All field names match the TypeScript reference implementation exactly
//! (camelCase in JSON, snake_case in Rust).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// x402 protocol version supported by this crate.
pub const X402_VERSION: u32 = 2;

/// CAIP-2 network identifier string, e.g. "eip155:8453", "stellar:pubnet", "solana:mainnet"
pub type Network = String;

// ─────────────────────────────────────────────────────────────
// Server → Client (402 response)
// ─────────────────────────────────────────────────────────────

/// Full `PAYMENT-REQUIRED` header payload (base64-encoded JSON).
///
/// Server returns this in the `PAYMENT-REQUIRED` header when responding 402.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRequired {
    pub x402_version: u32,
    /// One or more payment options the server accepts.
    pub accepts: Vec<PaymentRequirements>,
    /// Optional error message from the server.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A single payment option from the server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRequirements {
    /// Payment scheme: "exact" | "upto"
    pub scheme: String,
    /// CAIP-2 network identifier
    pub network: Network,
    /// Maximum amount in atomic units (e.g. "1000000" = $1 USDC with 6 decimals)
    pub amount: String,
    /// Token/asset contract address (or "native" for gas token)
    pub asset: String,
    /// Recipient address (server's payment address)
    pub pay_to: String,
    /// Maximum seconds for the server to respond before the authorization expires
    pub max_timeout_seconds: u64,
    /// Human-readable description of what you're paying for
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Expected MIME type of the 200 response
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mime_type: Option<String>,
    /// URL of the resource being paid for (helps with replay protection)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resource: Option<String>,
    /// Scheme/chain-specific extra parameters
    /// For EVM EIP-3009: { "name": "USD Coin", "version": "2", "assetTransferMethod": "eip3009" }
    /// For Stellar: { "sacContractId": "C..." }
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<HashMap<String, serde_json::Value>>,
}

impl PaymentRequirements {
    /// Returns true if this requirement targets an EVM network (eip155:*).
    pub fn is_evm(&self) -> bool {
        self.network.starts_with("eip155:")
    }

    /// Returns true if this requirement targets Stellar (stellar:*).
    pub fn is_stellar(&self) -> bool {
        self.network.starts_with("stellar:")
    }

    /// Returns true if this requirement targets Solana (solana:*).
    pub fn is_solana(&self) -> bool {
        self.network.starts_with("solana:")
    }

    /// Parses the chain ID from an eip155:* network string.
    /// Returns None for non-EVM networks.
    pub fn evm_chain_id(&self) -> Option<u64> {
        self.network
            .strip_prefix("eip155:")
            .and_then(|s| s.parse().ok())
    }
}

// ─────────────────────────────────────────────────────────────
// Client → Server (retry with payment)
// ─────────────────────────────────────────────────────────────

/// Full `PAYMENT-SIGNATURE` header payload (base64-encoded JSON).
///
/// Client sends this in the `PAYMENT-SIGNATURE` header when retrying a paid request.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentPayload {
    pub x402_version: u32,
    /// Mirror of the accepted PaymentRequirements (for the facilitator)
    pub accepted: PaymentRequirements,
    /// Scheme-specific payment proof
    pub payload: serde_json::Value,
}

// ─────────────────────────────────────────────────────────────
// Server → Client (200 response)
// ─────────────────────────────────────────────────────────────

/// `PAYMENT-RESPONSE` header payload (base64-encoded JSON) — returned on 200 OK.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payer: Option<String>,
}

// ─────────────────────────────────────────────────────────────
// Facilitator API types
// ─────────────────────────────────────────────────────────────

/// POST /verify request body
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyRequest {
    pub payment_payload: PaymentPayload,
    pub payment_requirements: PaymentRequirements,
}

/// POST /verify response
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifyResponse {
    pub is_valid: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalidation_reason: Option<String>,
}

/// POST /settle request body
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleRequest {
    pub payment_payload: PaymentPayload,
    pub payment_requirements: PaymentRequirements,
}

/// POST /settle response
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettleResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

// ─────────────────────────────────────────────────────────────
// EVM-specific payload types
// ─────────────────────────────────────────────────────────────

/// EIP-3009 `transferWithAuthorization` parameters.
/// This is the scheme-specific `payload` for EVM/exact payments.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Eip3009Authorization {
    /// Sender address "0x..."
    pub from: String,
    /// Recipient address "0x..."
    pub to: String,
    /// Transfer amount as decimal string (atomic units)
    pub value: String,
    /// Unix timestamp: signature valid AFTER this time (string for JSON compat)
    pub valid_after: String,
    /// Unix timestamp: signature valid BEFORE this time
    pub valid_before: String,
    /// Random bytes32 nonce "0x..." (prevents replay)
    pub nonce: String,
}

/// EIP-3009 scheme-specific payload (`payload` field in PaymentPayload).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExactEvmPayload {
    pub authorization: Eip3009Authorization,
    /// 65-byte ECDSA signature "0x..." (r || s || v where v=27|28)
    pub signature: String,
}

// ─────────────────────────────────────────────────────────────
// Stellar-specific payload types
// ─────────────────────────────────────────────────────────────

/// Stellar exact scheme payload — a Soroban SAC transfer transaction.
/// The transaction envelope XDR has signed auth entries but NO envelope signatures
/// (the relayer submits it and adds its own source account + fee).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StellarExactPayload {
    /// Base64-encoded Soroban transaction XDR with signed auth entries
    pub transaction: String,
    /// Network passphrase used for signing (for verification)
    pub network_passphrase: String,
}

// ─────────────────────────────────────────────────────────────
// Well-known network constants
// ─────────────────────────────────────────────────────────────

pub mod networks {
    /// Base mainnet
    pub const BASE: &str = "eip155:8453";
    /// Base Sepolia testnet (recommended for testing)
    pub const BASE_SEPOLIA: &str = "eip155:84532";
    /// Stellar public network
    pub const STELLAR_PUBNET: &str = "stellar:pubnet";
    /// Stellar testnet
    pub const STELLAR_TESTNET: &str = "stellar:testnet";
    /// Solana mainnet
    pub const SOLANA_MAINNET: &str = "solana:mainnet";
    /// Solana devnet
    pub const SOLANA_DEVNET: &str = "solana:devnet";
}

pub mod facilitators {
    /// Coinbase facilitator — supports EVM (Base, Base Sepolia)
    pub const COINBASE: &str = "https://x402.org/facilitator";
    /// OpenZeppelin facilitator — supports Stellar testnet
    pub const OPENZEPPELIN_TESTNET: &str = "https://channels.openzeppelin.com/x402/testnet";
    /// OpenZeppelin facilitator — supports Stellar mainnet
    pub const OPENZEPPELIN_MAINNET: &str = "https://channels.openzeppelin.com/x402";
}

pub mod assets {
    /// USDC on Base mainnet
    pub const USDC_BASE: &str = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913";
    /// USDC on Base Sepolia testnet
    pub const USDC_BASE_SEPOLIA: &str = "0x036CbD53842c5426634e7929541eC2318f3dCF7e";
    /// USDC SAC contract on Stellar testnet (CENTRE issuer)
    pub const USDC_STELLAR_TESTNET: &str = "CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA";
}
