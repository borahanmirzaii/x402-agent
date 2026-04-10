//! EIP-3009 `transferWithAuthorization` payload builder.
//!
//! EIP-3009 allows a token holder to sign a message authorizing a transfer,
//! without submitting a transaction themselves. The facilitator broadcasts
//! the transfer on-chain using this signed authorization — gasless for the client.
//!
//! Flow:
//! 1. Build authorization parameters (from, to, value, validAfter, validBefore, nonce)
//! 2. Compute EIP-712 typed data hash
//! 3. Sign with secp256k1 private key
//! 4. Return ExactEvmPayload { authorization, signature }

use std::time::{SystemTime, UNIX_EPOCH};
use k256::ecdsa::SigningKey;
use rand::Rng;
use crate::error::X402Error;
use crate::types::{Eip3009Authorization, ExactEvmPayload, PaymentRequirements};
use super::eip712::{
    decimal_to_u256, domain_separator, eip712_digest, parse_address,
    transfer_with_authorization_hash,
};

/// Build and sign an EIP-3009 payment payload for an EVM `exact` payment requirement.
///
/// # Arguments
/// * `private_key` - 32-byte secp256k1 private key (hex without "0x" prefix is also accepted)
/// * `req` - The `PaymentRequirements` from the server's 402 response
///
/// # Returns
/// An `ExactEvmPayload` ready to be serialized into the `PAYMENT-SIGNATURE` header.
pub fn build_eip3009_payload(
    private_key: &[u8; 32],
    req: &PaymentRequirements,
) -> Result<ExactEvmPayload, X402Error> {
    // ── 1. Derive sender address from private key ─────────────────────────
    let signing_key = SigningKey::from_slice(private_key)
        .map_err(|e| X402Error::EvmSigning(format!("invalid private key: {}", e)))?;
    let verifying_key = signing_key.verifying_key();
    let sender_address = public_key_to_address(verifying_key);

    // ── 2. Parse payment requirements ────────────────────────────────────
    let chain_id = req.evm_chain_id()
        .ok_or_else(|| X402Error::EvmSigning(format!("not an EVM network: {}", req.network)))?;

    let asset_addr = parse_address(&req.asset)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?;

    let pay_to_addr = parse_address(&req.pay_to)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?;

    // ── 3. Get EIP-712 domain parameters from `extra` ────────────────────
    // The server provides token name and version in extra for EIP-712 domain construction.
    let (token_name, token_version) = extract_domain_params(req)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?;

    // ── 4. Build authorization parameters ────────────────────────────────
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?
        .as_secs();

    let valid_after = now.saturating_sub(60); // 60s grace for clock skew
    let valid_before = now + req.max_timeout_seconds;
    let nonce = generate_nonce();

    let authorization = Eip3009Authorization {
        from: format!("0x{}", hex::encode(sender_address)),
        to: format!("0x{}", hex::encode(pay_to_addr)),
        value: req.amount.clone(),
        valid_after: valid_after.to_string(),
        valid_before: valid_before.to_string(),
        nonce: format!("0x{}", hex::encode(nonce)),
    };

    // ── 5. Compute EIP-712 digest ─────────────────────────────────────────
    let value_bytes = decimal_to_u256(&req.amount)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?;

    let mut valid_after_bytes = [0u8; 32];
    valid_after_bytes[24..].copy_from_slice(&valid_after.to_be_bytes());

    let mut valid_before_bytes = [0u8; 32];
    valid_before_bytes[24..].copy_from_slice(&valid_before.to_be_bytes());

    let domain_sep = domain_separator(&token_name, &token_version, chain_id, asset_addr);
    let struct_hash = transfer_with_authorization_hash(
        sender_address,
        pay_to_addr,
        value_bytes,
        valid_after_bytes,
        valid_before_bytes,
        nonce,
    );
    let digest = eip712_digest(domain_sep, struct_hash);

    // ── 6. Sign the digest ────────────────────────────────────────────────
    let signature_hex = sign_digest(&signing_key, &digest)
        .map_err(|e| X402Error::EvmSigning(e.to_string()))?;

    Ok(ExactEvmPayload {
        authorization,
        signature: signature_hex,
    })
}

/// Sign a 32-byte digest with a secp256k1 key, returning a "0x..." hex string
/// of the 65-byte signature (r || s || v) where v is 27 or 28 (EIP-2 format).
fn sign_digest(signing_key: &SigningKey, digest: &[u8; 32]) -> anyhow::Result<String> {
    let (sig, recovery_id) = signing_key
        .sign_prehash_recoverable(digest)
        .map_err(|e| anyhow::anyhow!("signing failed: {}", e))?;

    // Convert (r, s) to 64 raw bytes
    let sig_bytes: [u8; 64] = sig.to_bytes().into();

    let mut full = [0u8; 65];
    full[..64].copy_from_slice(&sig_bytes);
    // v = recovery_id + 27 (legacy Ethereum format required by USDC's ecrecover)
    full[64] = u8::from(recovery_id) + 27;

    Ok(format!("0x{}", hex::encode(full)))
}

/// Derive the Ethereum address from a secp256k1 verifying (public) key.
/// Address = keccak256(uncompressed_pubkey[1..])[12..]
fn public_key_to_address(verifying_key: &k256::ecdsa::VerifyingKey) -> [u8; 20] {
    use crate::evm::eip712::keccak256;

    let point = verifying_key.to_encoded_point(false); // uncompressed: 0x04 || x || y
    let pubkey_bytes = point.as_bytes();
    // Skip the 0x04 prefix, hash the remaining 64 bytes (x || y)
    let hash = keccak256(&pubkey_bytes[1..]);
    // Address is the last 20 bytes of the hash
    let mut addr = [0u8; 20];
    addr.copy_from_slice(&hash[12..]);
    addr
}

/// Generate a cryptographically random 32-byte nonce.
fn generate_nonce() -> [u8; 32] {
    let mut nonce = [0u8; 32];
    rand::thread_rng().fill(&mut nonce);
    nonce
}

/// Extract EIP-712 domain parameters (token name, version) from PaymentRequirements.extra.
/// Defaults to well-known USDC values if not specified.
fn extract_domain_params(req: &PaymentRequirements) -> anyhow::Result<(String, String)> {
    let extra = req.extra.as_ref();

    let name = extra
        .and_then(|e| e.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("USD Coin")
        .to_string();

    let version = extra
        .and_then(|e| e.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("2")
        .to_string();

    Ok((name, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::networks;

    fn dummy_key() -> [u8; 32] {
        let mut key = [0u8; 32];
        key[31] = 1; // minimal non-zero key
        key
    }

    fn dummy_req() -> PaymentRequirements {
        PaymentRequirements {
            scheme: "exact".into(),
            network: networks::BASE_SEPOLIA.into(),
            amount: "100000".into(), // $0.10 USDC
            asset: "0x036CbD53842c5426634e7929541eC2318f3dCF7e".into(),
            pay_to: "0x209693Bc6afc0C5328bA36FaF03C514EF312287C".into(),
            max_timeout_seconds: 60,
            description: Some("test payment".into()),
            mime_type: None,
            resource: None,
            extra: Some({
                let mut m = std::collections::HashMap::new();
                m.insert("name".into(), serde_json::Value::String("USD Coin".into()));
                m.insert("version".into(), serde_json::Value::String("2".into()));
                m
            }),
        }
    }

    #[test]
    fn test_build_payload_smoke() {
        let key = dummy_key();
        let req = dummy_req();
        let payload = build_eip3009_payload(&key, &req).unwrap();

        assert!(payload.signature.starts_with("0x"));
        assert_eq!(payload.signature.len(), 132); // "0x" + 130 hex chars = 65 bytes
        assert!(payload.authorization.from.starts_with("0x"));
        assert_eq!(payload.authorization.value, "100000");
    }

    #[test]
    fn test_address_derivation() {
        // Private key 0x...01 should give a deterministic address
        let key = dummy_key();
        let signing_key = SigningKey::from_slice(&key).unwrap();
        let addr = public_key_to_address(signing_key.verifying_key());
        // Just verify it's non-zero and deterministic
        let addr2 = public_key_to_address(signing_key.verifying_key());
        assert_eq!(addr, addr2);
        assert_ne!(addr, [0u8; 20]);
    }
}
