//! EIP-712 typed data hashing for EVM payment signing.
//!
//! Implements the full EIP-712 spec:
//! 1. Domain separator
//! 2. TransferWithAuthorization struct hash
//! 3. Final `keccak256(0x1901 || domainSeparator || structHash)` digest

use sha3::{Keccak256, Digest};

/// Compute keccak256 of arbitrary bytes.
pub fn keccak256(data: &[u8]) -> [u8; 32] {
    let mut h = Keccak256::new();
    h.update(data);
    h.finalize().into()
}

/// ABI-encode an Ethereum address (20 bytes) as a 32-byte value (left zero-padded).
fn abi_address(addr: [u8; 20]) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[12..].copy_from_slice(&addr);
    out
}

/// ABI-encode a uint256 as a 32-byte value (big-endian).
pub fn abi_uint256(value: u128) -> [u8; 32] {
    let mut out = [0u8; 32];
    out[16..].copy_from_slice(&value.to_be_bytes());
    out
}

/// ABI-encode a uint256 from a big-endian 32-byte array (already in correct form).
fn abi_uint256_bytes(bytes: [u8; 32]) -> [u8; 32] {
    bytes
}

/// Compute the EIP-712 domain separator.
///
/// TypeHash: `keccak256("EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)")`
pub fn domain_separator(
    name: &str,
    version: &str,
    chain_id: u64,
    contract_address: [u8; 20],
) -> [u8; 32] {
    const DOMAIN_TYPE_STR: &str =
        "EIP712Domain(string name,string version,uint256 chainId,address verifyingContract)";

    let type_hash = keccak256(DOMAIN_TYPE_STR.as_bytes());
    let name_hash = keccak256(name.as_bytes());
    let version_hash = keccak256(version.as_bytes());

    let mut chain_id_bytes = [0u8; 32];
    chain_id_bytes[24..].copy_from_slice(&chain_id.to_be_bytes());

    let mut encoded = Vec::with_capacity(5 * 32);
    encoded.extend_from_slice(&type_hash);
    encoded.extend_from_slice(&name_hash);
    encoded.extend_from_slice(&version_hash);
    encoded.extend_from_slice(&chain_id_bytes);
    encoded.extend_from_slice(&abi_address(contract_address));

    keccak256(&encoded)
}

/// Compute the EIP-712 struct hash for `TransferWithAuthorization`.
///
/// TypeHash: `keccak256("TransferWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)")`
pub fn transfer_with_authorization_hash(
    from: [u8; 20],
    to: [u8; 20],
    value_bytes: [u8; 32],      // uint256, big-endian
    valid_after_bytes: [u8; 32], // uint256
    valid_before_bytes: [u8; 32], // uint256
    nonce: [u8; 32],              // bytes32 (raw, not padded)
) -> [u8; 32] {
    const TYPE_STR: &str = "TransferWithAuthorization(address from,address to,uint256 value,uint256 validAfter,uint256 validBefore,bytes32 nonce)";

    let type_hash = keccak256(TYPE_STR.as_bytes());

    let mut encoded = Vec::with_capacity(7 * 32);
    encoded.extend_from_slice(&type_hash);
    encoded.extend_from_slice(&abi_address(from));
    encoded.extend_from_slice(&abi_address(to));
    encoded.extend_from_slice(&abi_uint256_bytes(value_bytes));
    encoded.extend_from_slice(&abi_uint256_bytes(valid_after_bytes));
    encoded.extend_from_slice(&abi_uint256_bytes(valid_before_bytes));
    encoded.extend_from_slice(&nonce); // bytes32 — no padding needed

    keccak256(&encoded)
}

/// Compute the final EIP-712 digest to sign: `keccak256("\x19\x01" || domainSeparator || structHash)`.
pub fn eip712_digest(domain_sep: [u8; 32], struct_hash: [u8; 32]) -> [u8; 32] {
    let mut data = Vec::with_capacity(2 + 32 + 32);
    data.push(0x19u8);
    data.push(0x01u8);
    data.extend_from_slice(&domain_sep);
    data.extend_from_slice(&struct_hash);
    keccak256(&data)
}

/// Parse a decimal string into a big-endian 32-byte uint256.
/// Supports values up to u128::MAX (> 3.4e38 — more than enough for USDC amounts).
pub fn decimal_to_u256(s: &str) -> anyhow::Result<[u8; 32]> {
    let n: u128 = s.parse().map_err(|_| anyhow::anyhow!("Cannot parse '{}' as u128", s))?;
    let mut out = [0u8; 32];
    out[16..].copy_from_slice(&n.to_be_bytes());
    Ok(out)
}

/// Parse a Unix timestamp string into a big-endian 32-byte uint256.
pub fn timestamp_to_u256(s: &str) -> anyhow::Result<[u8; 32]> {
    let n: u64 = s.parse().map_err(|_| anyhow::anyhow!("Cannot parse '{}' as u64", s))?;
    let mut out = [0u8; 32];
    out[24..].copy_from_slice(&n.to_be_bytes());
    Ok(out)
}

/// Parse a 20-byte Ethereum address from "0x..." hex string.
pub fn parse_address(s: &str) -> anyhow::Result<[u8; 20]> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    let bytes = hex::decode(s).map_err(|e| anyhow::anyhow!("Invalid address hex: {}", e))?;
    let len = bytes.len();
    bytes.try_into().map_err(|_| anyhow::anyhow!("Address must be 20 bytes, got {}", len))
}

/// Parse a 32-byte nonce from "0x..." hex string.
pub fn parse_bytes32(s: &str) -> anyhow::Result<[u8; 32]> {
    let s = s.strip_prefix("0x").unwrap_or(s);
    let bytes = hex::decode(s).map_err(|e| anyhow::anyhow!("Invalid bytes32 hex: {}", e))?;
    let len = bytes.len();
    bytes.try_into().map_err(|_| anyhow::anyhow!("bytes32 must be 32 bytes, got {}", len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_domain_separator_deterministic() {
        let addr = [0x03u8; 20];
        let sep1 = domain_separator("USD Coin", "2", 84532, addr);
        let sep2 = domain_separator("USD Coin", "2", 84532, addr);
        assert_eq!(sep1, sep2);
    }

    #[test]
    fn test_eip712_digest_not_zero() {
        let sep = domain_separator("USD Coin", "2", 84532, [0u8; 20]);
        let struct_h = transfer_with_authorization_hash(
            [0u8; 20], [0u8; 20],
            [0u8; 32], [0u8; 32], [0u8; 32], [0u8; 32],
        );
        let digest = eip712_digest(sep, struct_h);
        assert_ne!(digest, [0u8; 32]);
    }
}
