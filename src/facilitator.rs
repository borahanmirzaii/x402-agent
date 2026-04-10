//! Facilitator HTTP client.
//!
//! The facilitator is a third-party service that:
//! - `POST /verify` — checks that a signed payment payload is valid
//! - `POST /settle` — broadcasts the payment to the blockchain
//! - `GET /supported` — lists supported networks and schemes
//!
//! Well-known facilitators:
//! - Coinbase: https://x402.org/facilitator (EVM: Base, Base Sepolia)
//! - OpenZeppelin: https://channels.openzeppelin.com/x402/testnet (Stellar testnet)
//! - OpenZeppelin: https://channels.openzeppelin.com/x402 (Stellar mainnet)

use reqwest::Client;
use crate::error::X402Error;
use crate::types::{
    PaymentPayload, PaymentRequirements, SettleRequest, SettleResponse,
    VerifyRequest, VerifyResponse,
};

/// HTTP client for the x402 facilitator API.
pub struct FacilitatorClient {
    http: Client,
    base_url: String,
}

impl FacilitatorClient {
    /// Create a facilitator client pointing to the given base URL.
    pub fn new(base_url: &str) -> Self {
        Self {
            http: Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
        }
    }

    /// The Coinbase facilitator (EVM: Base mainnet + Base Sepolia).
    pub fn coinbase() -> Self {
        Self::new(crate::types::facilitators::COINBASE)
    }

    /// The OpenZeppelin facilitator for Stellar testnet.
    pub fn openzeppelin_testnet() -> Self {
        Self::new(crate::types::facilitators::OPENZEPPELIN_TESTNET)
    }

    /// The OpenZeppelin facilitator for Stellar mainnet.
    pub fn openzeppelin_mainnet() -> Self {
        Self::new(crate::types::facilitators::OPENZEPPELIN_MAINNET)
    }

    /// `POST /verify` — check if a signed payment payload is valid.
    ///
    /// The resource server calls this before settling to ensure the client actually
    /// has the funds and the signature is cryptographically correct.
    pub async fn verify(
        &self,
        payload: &PaymentPayload,
        requirements: &PaymentRequirements,
    ) -> Result<VerifyResponse, X402Error> {
        let req_body = VerifyRequest {
            payment_payload: payload.clone(),
            payment_requirements: requirements.clone(),
        };

        let resp = self.http
            .post(format!("{}/verify", self.base_url))
            .json(&req_body)
            .send()
            .await?
            .error_for_status()?;

        Ok(resp.json::<VerifyResponse>().await?)
    }

    /// `POST /settle` — broadcast the payment to the blockchain.
    ///
    /// The resource server calls this after verifying, to finalize the payment.
    /// Returns the on-chain transaction ID on success.
    pub async fn settle(
        &self,
        payload: &PaymentPayload,
        requirements: &PaymentRequirements,
    ) -> Result<SettleResponse, X402Error> {
        let req_body = SettleRequest {
            payment_payload: payload.clone(),
            payment_requirements: requirements.clone(),
        };

        let resp = self.http
            .post(format!("{}/settle", self.base_url))
            .json(&req_body)
            .send()
            .await?
            .error_for_status()?;

        Ok(resp.json::<SettleResponse>().await?)
    }

    /// Choose the right facilitator URL for a given network.
    pub fn for_network(network: &str) -> String {
        if network.starts_with("stellar:testnet") {
            crate::types::facilitators::OPENZEPPELIN_TESTNET.to_string()
        } else if network.starts_with("stellar:") {
            crate::types::facilitators::OPENZEPPELIN_MAINNET.to_string()
        } else {
            // Default to Coinbase for EVM and Solana
            crate::types::facilitators::COINBASE.to_string()
        }
    }
}
