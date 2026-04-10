//! Stellar x402 payment signer.
//!
//! Implements the `exact` scheme on Stellar networks.
//! Uses the OpenZeppelin Relayer as the facilitator:
//!   Testnet: https://channels.openzeppelin.com/x402/testnet
//!   Mainnet: https://channels.openzeppelin.com/x402
//!
//! ## How it works
//!
//! The Stellar x402 payment flow uses Soroban (smart contracts):
//! 1. The resource requires payment in a Stellar Asset Contract (SAC) token (e.g. USDC)
//! 2. The client builds a Soroban transaction calling `transfer(from, to, amount)` on the SAC
//! 3. The client signs the Soroban auth entries with their ed25519 key
//! 4. The transaction envelope has NO signatures (the relayer adds fee source + submits)
//! 5. The base64 XDR of this transaction is the payload
//! 6. The facilitator verifies the auth entries, simulates the tx, then submits via its relayer

pub mod xdr;

use crate::error::X402Error;
use crate::types::{PaymentPayload, PaymentRequirements, StellarExactPayload, X402_VERSION};
use ed25519_dalek::{SigningKey as Ed25519SigningKey};
use xdr::build_stellar_payment_xdr;

/// Stellar network passphrases (used in auth entry signing).
pub mod passphrases {
    pub const TESTNET: &str = "Test SDF Network ; September 2015";
    pub const MAINNET: &str = "Public Global Stellar Network ; September 2015";
}

/// Stellar exact-scheme payment signer (ed25519).
pub struct StellarExactSigner {
    signing_key: Ed25519SigningKey,
}

impl StellarExactSigner {
    /// Create from a 32-byte ed25519 seed (raw private key bytes).
    pub fn new(seed: [u8; 32]) -> Self {
        Self {
            signing_key: Ed25519SigningKey::from_bytes(&seed),
        }
    }

    /// Create from a Stellar secret key (S...) in base32/strkey encoding.
    /// The strkey format is: version_byte (0x12) + 32_bytes_seed + 2_byte_checksum
    pub fn from_secret_key(secret: &str) -> Result<Self, X402Error> {
        let seed = decode_stellar_secret(secret)
            .map_err(|e| X402Error::StellarSigning(e.to_string()))?;
        Ok(Self::new(seed))
    }

    /// Returns true if this signer can handle the given requirement.
    pub fn can_sign(&self, req: &PaymentRequirements) -> bool {
        req.is_stellar() && req.scheme == "exact"
    }

    /// Build a signed `PaymentPayload` for the given requirement.
    pub fn sign(&self, req: &PaymentRequirements) -> Result<PaymentPayload, X402Error> {
        if !self.can_sign(req) {
            return Err(X402Error::NoMatchingOption);
        }

        let passphrase = if req.network == "stellar:testnet" {
            passphrases::TESTNET
        } else {
            passphrases::MAINNET
        };

        let tx_xdr = build_stellar_payment_xdr(&self.signing_key, req, passphrase)
            .map_err(|e| X402Error::StellarSigning(e.to_string()))?;

        let stellar_payload = StellarExactPayload {
            transaction: tx_xdr,
            network_passphrase: passphrase.to_string(),
        };

        let payload_json = serde_json::to_value(&stellar_payload)?;

        Ok(PaymentPayload {
            x402_version: X402_VERSION,
            accepted: req.clone(),
            payload: payload_json,
        })
    }

    /// Return the Stellar account ID (G...) for this key.
    pub fn account_id(&self) -> String {
        let public_key = self.signing_key.verifying_key();
        encode_stellar_account_id(public_key.as_bytes())
    }
}

/// Decode a Stellar secret key (S...) to 32-byte seed.
/// Stellar strkey: version(1) + payload(32) + checksum(2), base32 encoded.
pub fn decode_stellar_secret(secret: &str) -> anyhow::Result<[u8; 32]> {
    // Stellar uses unpadded base32 (RFC 4648) — we use the standard alphabet
    // The first character 'S' indicates ed25519 secret seed (version byte 0x12 = 18 << 3 = 144... no,
    // actually Stellar uses a 5-bit version in the first base32 character):
    //   'S' = version 18 (seed)
    //   'G' = version 6 (public key / account ID)

    // Use our own minimal base32 decode
    let decoded = base32_decode_stellar(secret)?;
    if decoded.len() != 35 {
        anyhow::bail!("expected 35 bytes after base32 decode, got {}", decoded.len());
    }

    // Verify checksum (last 2 bytes = CRC-16/XModem of first 33 bytes)
    let payload = &decoded[..33];
    let expected_checksum = crc16_xmodem(payload);
    let actual_checksum = u16::from_le_bytes([decoded[33], decoded[34]]);
    if expected_checksum != actual_checksum {
        anyhow::bail!("invalid Stellar secret key checksum");
    }

    // Version byte should be 0x90 (= 18 << 3, Stellar seed version)
    if decoded[0] != 0x90 {
        anyhow::bail!("not a Stellar seed key (wrong version byte 0x{:02x})", decoded[0]);
    }

    // Extract the 32-byte seed
    let mut seed = [0u8; 32];
    seed.copy_from_slice(&decoded[1..33]);
    Ok(seed)
}

/// Encode 32-byte public key as Stellar account ID (G...).
pub fn encode_stellar_account_id(pubkey_bytes: &[u8; 32]) -> String {
    // Version byte for account ID: 6 << 3 = 48 = 0x30
    let mut payload = Vec::with_capacity(35);
    payload.push(0x30u8); // version byte
    payload.extend_from_slice(pubkey_bytes);
    let checksum = crc16_xmodem(&payload);
    payload.push(checksum as u8);
    payload.push((checksum >> 8) as u8);
    base32_encode_stellar(&payload)
}

/// Stellar-style base32 encode (standard alphabet, no padding).
pub fn base32_encode_stellar(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::new();
    let mut buf = 0u32;
    let mut bits = 0u32;

    for &byte in data {
        buf = (buf << 8) | (byte as u32);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((buf >> bits) & 0x1F) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 0x1F) as usize] as char);
    }
    out
}

/// Stellar-style base32 decode (standard alphabet, no padding).
fn base32_decode_stellar(s: &str) -> anyhow::Result<Vec<u8>> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = Vec::new();
    let mut buf = 0u32;
    let mut bits = 0u32;

    for ch in s.chars() {
        let val = ALPHABET.iter().position(|&a| a == ch as u8)
            .ok_or_else(|| anyhow::anyhow!("invalid base32 character '{}'", ch))?;
        buf = (buf << 5) | (val as u32);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Ok(out)
}

/// CRC-16/XModem checksum used by Stellar strkey encoding.
fn crc16_xmodem(data: &[u8]) -> u16 {
    let mut crc: u16 = 0x0000;
    for &byte in data {
        crc ^= (byte as u16) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_account_id_roundtrip() {
        let seed = [1u8; 32];
        let signer = StellarExactSigner::new(seed);
        let account_id = signer.account_id();
        assert!(account_id.starts_with('G'));
        assert_eq!(account_id.len(), 56);
    }
}

/// Decode a Stellar account ID (G...) to 32-byte public key bytes.
pub fn decode_stellar_account_id(s: &str) -> anyhow::Result<[u8; 32]> {
    let decoded = base32_decode_stellar_public(s)?;
    if decoded.len() != 35 {
        anyhow::bail!("expected 35 bytes for account ID");
    }
    if decoded[0] != 0x30 {
        anyhow::bail!("not a Stellar account ID (wrong version byte 0x{:02x})", decoded[0]);
    }
    let payload = &decoded[..33];
    let expected = crc16_xmodem(payload);
    let actual = u16::from_le_bytes([decoded[33], decoded[34]]);
    if expected != actual {
        anyhow::bail!("invalid Stellar account ID checksum");
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&decoded[1..33]);
    Ok(key)
}

/// Decode a Stellar strkey (any type) to raw bytes without version/checksum validation.
/// Used for parsing contract IDs and other strkey types.
pub fn base32_decode_stellar_public(s: &str) -> anyhow::Result<Vec<u8>> {
    base32_decode_stellar(s)
}
