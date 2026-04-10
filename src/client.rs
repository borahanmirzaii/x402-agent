//! x402 HTTP client with automatic 402 payment handling.
//!
//! The `X402Client` wraps `reqwest::Client` and implements the full x402 protocol flow:
//!
//! 1. Make the original HTTP request
//! 2. If 402 → parse `PAYMENT-REQUIRED` header
//! 3. Select a matching signer (EVM / Stellar / Solana)
//! 4. Build and sign the `PaymentPayload`
//! 5. Retry the request with `PAYMENT-SIGNATURE` header
//! 6. Return the 200 response (or error on second 402)
//!
//! ## Usage
//!
//! ```rust,ignore
//! let client = X402Client::builder()
//!     .evm_signer(EvmEip3009Signer::from_hex("0xYourPrivateKey")?)
//!     .stellar_signer(StellarExactSigner::from_secret_key("SYourSecretKey")?)
//!     .max_payment_usdc(1.0) // refuse to pay more than $1
//!     .build();
//!
//! let resp = client.get("https://api.example.com/protected").await?;
//! println!("{}", resp.text().await?);
//! ```

use reqwest::{Client, Method, RequestBuilder, Response, StatusCode};
use crate::codec::{decode_header, encode_header};
use crate::error::X402Error;
use crate::evm::EvmEip3009Signer;
use crate::stellar::StellarExactSigner;
use crate::types::{PaymentPayload, PaymentRequired, PaymentRequirements, PaymentResponse};

/// Header names for x402 V2 protocol.
const HEADER_PAYMENT_REQUIRED: &str = "payment-required";
const HEADER_PAYMENT_SIGNATURE: &str = "payment-signature";
const HEADER_PAYMENT_RESPONSE: &str = "payment-response";

/// The result of a payment attempt.
pub struct PaymentResult {
    pub response: Response,
    pub payment_payload: Option<PaymentPayload>,
    pub payment_response: Option<PaymentResponse>,
    pub requirements_used: Option<PaymentRequirements>,
}

/// x402 payment client — automatically handles 402 responses.
pub struct X402Client {
    http: Client,
    evm_signer: Option<EvmEip3009Signer>,
    stellar_signer: Option<StellarExactSigner>,
    /// Maximum allowed payment in atomic units (None = no limit).
    max_payment: Option<u128>,
}

impl X402Client {
    pub fn builder() -> X402ClientBuilder {
        X402ClientBuilder::default()
    }

    /// Make a GET request, automatically paying if required.
    pub async fn get(&self, url: &str) -> Result<PaymentResult, X402Error> {
        self.request(Method::GET, url, None).await
    }

    /// Make a POST request, automatically paying if required.
    pub async fn post(&self, url: &str, body: serde_json::Value) -> Result<PaymentResult, X402Error> {
        self.request(Method::POST, url, Some(body)).await
    }

    /// Make an arbitrary HTTP request with automatic 402 handling.
    pub async fn request(
        &self,
        method: Method,
        url: &str,
        body: Option<serde_json::Value>,
    ) -> Result<PaymentResult, X402Error> {
        // ── First attempt (unpaid) ────────────────────────────────────────
        let resp = self.build_request(method.clone(), url, body.as_ref()).send().await?;

        if resp.status() != StatusCode::PAYMENT_REQUIRED {
            return Ok(PaymentResult {
                response: resp,
                payment_payload: None,
                payment_response: None,
                requirements_used: None,
            });
        }

        // ── Parse PAYMENT-REQUIRED header ─────────────────────────────────
        let payment_required = parse_payment_required(&resp)?;

        tracing::debug!(
            "402 received: {} options available",
            payment_required.accepts.len()
        );

        // ── Select matching requirement ────────────────────────────────────
        let req = self.select_requirement(&payment_required.accepts)?;

        // ── Enforce payment limit ─────────────────────────────────────────
        if let Some(max) = self.max_payment {
            let amount: u128 = req.amount.parse().unwrap_or(u128::MAX);
            if amount > max {
                return Err(X402Error::MaxPaymentExceeded {
                    required: req.amount.clone(),
                    limit: max.to_string(),
                });
            }
        }

        // ── Sign the payment ───────────────────────────────────────────────
        let payload = self.sign_payment(req)?;

        tracing::debug!(
            "Signed payment for network={} amount={} {}",
            req.network, req.amount, req.asset
        );

        // ── Encode payload as base64(JSON) ─────────────────────────────────
        let encoded = encode_header(&payload)?;

        // ── Retry with PAYMENT-SIGNATURE header ────────────────────────────
        let retry_resp = self
            .build_request(method, url, body.as_ref())
            .header(HEADER_PAYMENT_SIGNATURE, &encoded)
            .send()
            .await?;

        if retry_resp.status() == StatusCode::PAYMENT_REQUIRED {
            let pr = parse_payment_required(&retry_resp)?;
            return Err(X402Error::PaymentRejected {
                reason: pr.error.unwrap_or_else(|| "unknown reason".into()),
            });
        }

        // ── Parse PAYMENT-RESPONSE header (if present) ─────────────────────
        let payment_response = retry_resp
            .headers()
            .get(HEADER_PAYMENT_RESPONSE)
            .and_then(|h| h.to_str().ok())
            .and_then(|s| decode_header::<PaymentResponse>(s).ok());

        Ok(PaymentResult {
            response: retry_resp,
            payment_payload: Some(payload),
            payment_response,
            requirements_used: Some(req.clone()),
        })
    }

    fn build_request(
        &self,
        method: Method,
        url: &str,
        body: Option<&serde_json::Value>,
    ) -> RequestBuilder {
        let mut rb = self.http.request(method, url);
        if let Some(b) = body {
            rb = rb.json(b);
        }
        rb
    }

    /// Select the first matching payment requirement we can sign.
    fn select_requirement<'a>(
        &self,
        accepts: &'a [PaymentRequirements],
    ) -> Result<&'a PaymentRequirements, X402Error> {
        for req in accepts {
            if let Some(ref signer) = self.evm_signer {
                if signer.can_sign(req) {
                    return Ok(req);
                }
            }
            if let Some(ref signer) = self.stellar_signer {
                if signer.can_sign(req) {
                    return Ok(req);
                }
            }
        }
        Err(X402Error::NoMatchingOption)
    }

    /// Sign a payment requirement using the appropriate signer.
    fn sign_payment(&self, req: &PaymentRequirements) -> Result<PaymentPayload, X402Error> {
        if let Some(ref signer) = self.evm_signer {
            if signer.can_sign(req) {
                return signer.sign(req);
            }
        }
        if let Some(ref signer) = self.stellar_signer {
            if signer.can_sign(req) {
                return signer.sign(req);
            }
        }
        Err(X402Error::NoMatchingOption)
    }
}

/// Parse the `PAYMENT-REQUIRED` header from a 402 response.
pub fn parse_payment_required(resp: &Response) -> Result<PaymentRequired, X402Error> {
    let header_val = resp
        .headers()
        .get(HEADER_PAYMENT_REQUIRED)
        .ok_or_else(|| X402Error::Other("402 response missing PAYMENT-REQUIRED header".into()))?
        .to_str()
        .map_err(|e| X402Error::Other(format!("invalid header encoding: {}", e)))?;

    decode_header::<PaymentRequired>(header_val)
}

// ─────────────────────────────────────────────────────────────────────────────
// Builder
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Default)]
pub struct X402ClientBuilder {
    evm_signer: Option<EvmEip3009Signer>,
    stellar_signer: Option<StellarExactSigner>,
    max_payment: Option<u128>,
}

impl X402ClientBuilder {
    /// Register an EVM (EIP-3009) signer.
    pub fn evm_signer(mut self, signer: EvmEip3009Signer) -> Self {
        self.evm_signer = Some(signer);
        self
    }

    /// Register a Stellar (SAC) signer.
    pub fn stellar_signer(mut self, signer: StellarExactSigner) -> Self {
        self.stellar_signer = Some(signer);
        self
    }

    /// Set a maximum payment cap in USDC atomic units (e.g. 1_000_000 = $1.00 USDC with 6 decimals).
    pub fn max_payment_atomic(mut self, max: u128) -> Self {
        self.max_payment = Some(max);
        self
    }

    pub fn build(self) -> X402Client {
        X402Client {
            http: Client::new(),
            evm_signer: self.evm_signer,
            stellar_signer: self.stellar_signer,
            max_payment: self.max_payment,
        }
    }
}
