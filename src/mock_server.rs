//! Local mock x402 server for testing and development.
//!
//! Starts a minimal axum HTTP server that:
//! 1. Returns 402 with PAYMENT-REQUIRED header for GET /paid
//! 2. On retry with PAYMENT-SIGNATURE: validates the header exists and returns 200
//! 3. Returns 200 for GET /free
//!
//! This lets you test the full x402 client flow locally without real blockchain payments.
//! Use `MockServer::start(port).await` in tests or with `--mock` CLI flag.

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::get,
    Router,
};
use std::{net::SocketAddr, sync::Arc};
use crate::codec::encode_header;
use crate::types::{
    networks, assets, PaymentRequired, PaymentRequirements, PaymentResponse, X402_VERSION,
};

/// Mock server configuration.
#[derive(Clone)]
pub struct MockServerConfig {
    /// Price in USDC atomic units (default: 10000 = $0.01)
    pub price: String,
    /// Network to advertise (default: Base Sepolia)
    pub network: String,
    /// Asset address
    pub asset: String,
    /// Recipient address
    pub pay_to: String,
    /// Token name for EIP-712 domain
    pub token_name: String,
    /// Token version for EIP-712 domain
    pub token_version: String,
}

impl Default for MockServerConfig {
    fn default() -> Self {
        Self {
            price: "10000".into(), // $0.01 USDC
            network: networks::BASE_SEPOLIA.into(),
            asset: assets::USDC_BASE_SEPOLIA.into(),
            pay_to: "0x209693Bc6afc0C5328bA36FaF03C514EF312287C".into(),
            token_name: "USD Coin".into(),
            token_version: "2".into(),
        }
    }
}

/// Start the mock x402 server on the given port.
/// Returns the actual bound address.
pub async fn start(port: u16, config: MockServerConfig) -> Result<SocketAddr, anyhow::Error> {
    let config = Arc::new(config);
    let app = Router::new()
        .route("/free", get(free_handler))
        .route("/paid", get(paid_handler))
        .with_state(config);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;

    tracing::info!("Mock x402 server listening on http://{}", bound);
    tracing::info!("  GET http://{}/free   -> 200 OK (no payment)", bound);
    tracing::info!("  GET http://{}/paid   -> 402 (requires payment)", bound);

    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("mock server failed");
    });

    Ok(bound)
}

/// Free endpoint — always returns 200 OK.
async fn free_handler() -> impl IntoResponse {
    Json(serde_json::json!({
        "message": "This resource is free — no payment required.",
        "protocol": "x402"
    }))
}

/// Paid endpoint — returns 402 if no payment header, 200 if payment header present.
async fn paid_handler(
    State(config): State<Arc<MockServerConfig>>,
    headers: HeaderMap,
) -> Response {
    // Check for PAYMENT-SIGNATURE header
    if let Some(payment_sig) = headers.get("payment-signature") {
        // In a real server you'd verify the payment with a facilitator.
        // For mock purposes, we just check the header exists.
        tracing::info!("Received payment signature: {} bytes", payment_sig.len());

        let payment_response = PaymentResponse {
            success: true,
            transaction: Some("mock_tx_0000000000000000".into()),
            network: Some(config.network.clone()),
            payer: None,
        };

        let encoded = encode_header(&payment_response)
            .unwrap_or_else(|_| String::new());

        let mut response_headers = HeaderMap::new();
        response_headers.insert(
            "payment-response",
            encoded.parse().unwrap_or_else(|_| "".parse().unwrap()),
        );

        let body = Json(serde_json::json!({
            "message": "Payment accepted. Here is your premium content.",
            "data": {
                "secret": "The answer is 42.",
                "timestamp": chrono::Utc::now().to_rfc3339()
            }
        }));

        (StatusCode::OK, response_headers, body).into_response()
    } else {
        // Return 402 with payment requirements
        let requirements = PaymentRequirements {
            scheme: "exact".into(),
            network: config.network.clone(),
            amount: config.price.clone(),
            asset: config.asset.clone(),
            pay_to: config.pay_to.clone(),
            max_timeout_seconds: 60,
            description: Some("Access to premium mock content".into()),
            mime_type: Some("application/json".into()),
            resource: None,
            extra: Some({
                let mut m = std::collections::HashMap::new();
                m.insert("name".into(), serde_json::json!(config.token_name));
                m.insert("version".into(), serde_json::json!(config.token_version));
                m.insert("assetTransferMethod".into(), serde_json::json!("eip3009"));
                m
            }),
        };

        let payment_required = PaymentRequired {
            x402_version: X402_VERSION,
            accepts: vec![requirements],
            error: None,
        };

        let encoded = encode_header(&payment_required)
            .unwrap_or_else(|_| String::new());

        let mut response_headers = HeaderMap::new();
        response_headers.insert(
            "payment-required",
            encoded.parse().unwrap_or_else(|_| "".parse().unwrap()),
        );

        let body = Json(serde_json::json!({
            "error": "Payment required",
            "x402Version": X402_VERSION
        }));

        (StatusCode::PAYMENT_REQUIRED, response_headers, body).into_response()
    }
}
