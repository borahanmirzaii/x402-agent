//! EVM payment signer module.
//!
//! Implements the `exact` scheme on EVM networks using EIP-3009
//! `transferWithAuthorization` — gasless stablecoin transfers signed
//! by the client and settled by the facilitator.

pub mod eip712;
pub mod eip3009;

use crate::error::X402Error;
use crate::types::{PaymentPayload, PaymentRequirements, X402_VERSION};
use eip3009::build_eip3009_payload;

/// EVM EIP-3009 payment signer.
///
/// Holds the client's private key and signs `exact` scheme payments for EVM networks.
pub struct EvmEip3009Signer {
    private_key: [u8; 32],
}

impl EvmEip3009Signer {
    /// Create a signer from a 32-byte raw private key.
    pub fn new(private_key: [u8; 32]) -> Self {
        Self { private_key }
    }

    /// Create a signer from a hex-encoded private key string (with or without "0x" prefix).
    pub fn from_hex(hex_key: &str) -> Result<Self, X402Error> {
        let hex_key = hex_key.strip_prefix("0x").unwrap_or(hex_key);
        let bytes = hex::decode(hex_key)?;
        let key: [u8; 32] = bytes
            .try_into()
            .map_err(|_| X402Error::InvalidKey("private key must be 32 bytes".into()))?;
        Ok(Self::new(key))
    }

    /// Returns true if this signer can handle the given requirement.
    pub fn can_sign(&self, req: &PaymentRequirements) -> bool {
        req.is_evm() && req.scheme == "exact"
    }

    /// Build a signed `PaymentPayload` for the given requirement.
    pub fn sign(&self, req: &PaymentRequirements) -> Result<PaymentPayload, X402Error> {
        if !self.can_sign(req) {
            return Err(X402Error::NoMatchingOption);
        }
        let evm_payload = build_eip3009_payload(&self.private_key, req)?;
        let payload_json = serde_json::to_value(&evm_payload)?;

        Ok(PaymentPayload {
            x402_version: X402_VERSION,
            accepted: req.clone(),
            payload: payload_json,
        })
    }

    /// Return the Ethereum address for this signer (hex, "0x"-prefixed).
    pub fn address(&self) -> Result<String, X402Error> {
        use k256::ecdsa::SigningKey;
        use eip712::keccak256;
        let signing_key = SigningKey::from_slice(&self.private_key)
            .map_err(|e| X402Error::InvalidKey(e.to_string()))?;
        let point = signing_key.verifying_key().to_encoded_point(false);
        let hash = keccak256(&point.as_bytes()[1..]);
        Ok(format!("0x{}", hex::encode(&hash[12..])))
    }
}
