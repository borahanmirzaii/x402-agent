//! Error types for the x402 agent.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum X402Error {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("Base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),

    #[error("No matching payment option for supported networks/schemes")]
    NoMatchingOption,

    #[error("EVM signing error: {0}")]
    EvmSigning(String),

    #[error("Stellar signing error: {0}")]
    StellarSigning(String),

    #[error("Facilitator verification failed: {0}")]
    VerificationFailed(String),

    #[error("Facilitator settlement failed: {0}")]
    SettlementFailed(String),

    #[error("Max payment exceeded: required {required}, limit {limit}")]
    MaxPaymentExceeded { required: String, limit: String },

    #[error("Server returned 402 again after payment: {reason}")]
    PaymentRejected { reason: String },

    #[error("Invalid private key: {0}")]
    InvalidKey(String),

    #[error("Hex decode error: {0}")]
    Hex(#[from] hex::FromHexError),

    #[error("{0}")]
    Other(String),
}

impl From<anyhow::Error> for X402Error {
    fn from(e: anyhow::Error) -> Self {
        X402Error::Other(e.to_string())
    }
}
