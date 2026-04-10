//! Base64 codec helpers for x402 headers.
//!
//! x402 V2 encodes header values as `base64(JSON)`.

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{de::DeserializeOwned, Serialize};
use crate::error::X402Error;

/// Encode a serializable value as base64(JSON) for use in x402 headers.
pub fn encode_header<T: Serialize>(value: &T) -> Result<String, X402Error> {
    let json = serde_json::to_string(value)?;
    Ok(STANDARD.encode(json.as_bytes()))
}

/// Decode a base64(JSON) header value.
pub fn decode_header<T: DeserializeOwned>(header_value: &str) -> Result<T, X402Error> {
    let bytes = STANDARD.decode(header_value.trim())?;
    let value = serde_json::from_slice(&bytes)?;
    Ok(value)
}

/// Encode raw bytes as base64.
pub fn b64_encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Decode base64 to raw bytes.
pub fn b64_decode(s: &str) -> Result<Vec<u8>, X402Error> {
    Ok(STANDARD.decode(s.trim())?)
}
