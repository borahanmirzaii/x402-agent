//! Stellar Hacks: Agents — x402 on Stellar (4-day hackathon)
//!
//! Deadline: April 13, 2026. Prize: $10,000 XLM (1st: $5K, 2nd: $2K, 3rd: $1.25K)
//!
//! Requirements:
//! - Must use x402 protocol on Stellar (testnet or mainnet)
//! - Must use x402 + `stellar-mpp-sdk` / x402 for machine-to-machine payment flows
//! - Public GitHub repo + 2-3 minute demo video
//! - Real Stellar testnet transactions
//!
//! This example demonstrates:
//! 1. An AI agent that discovers a paid Stellar API endpoint
//! 2. Automatically pays in XLM/USDC via x402
//! 3. Receives the protected data
//!
//! Run:
//!   STELLAR_SECRET_KEY=SYourSecretKey cargo run --example stellar_hacks

use x402_agent::{
    client::X402ClientBuilder,
    stellar::StellarExactSigner,
    mock_server::{MockServerConfig, start as start_mock},
    types::networks,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();

    // ── Load Stellar signing key ───────────────────────────────────────────
    // Get testnet keys from: https://laboratory.stellar.org/
    // Fund them with: https://friendbot.stellar.org/
    let stellar_key = std::env::var("STELLAR_SECRET_KEY")
        .unwrap_or_else(|_| {
            println!("STELLAR_SECRET_KEY not set — using demo mode with mock server.");
            String::new()
        });

    let (client, demo_mode) = if stellar_key.is_empty() {
        // ── Demo mode: start local mock server ─────────────────────────────
        println!("Starting local mock x402 server (Stellar mode)...");

        let config = MockServerConfig {
            network: networks::STELLAR_TESTNET.into(),
            asset: x402_agent::types::assets::USDC_STELLAR_TESTNET.into(),
            pay_to: "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN".into(),
            price: "100000".into(), // 0.01 USDC in 7-decimal Stellar format
            token_name: "USDC".into(),
            token_version: "1".into(),
        };

        let addr = start_mock(0, config).await?;
        println!("Mock server: http://{}", addr);

        // Use a deterministic test key for demo
        let seed = [1u8; 32];
        let signer = StellarExactSigner::new(seed);
        println!("Demo Stellar account: {}", signer.account_id());

        let c = X402ClientBuilder::default()
            .stellar_signer(signer)
            .max_payment_atomic(1_000_000)
            .build();

        (c, Some(addr))
    } else {
        // ── Real mode: use provided key against testnet ────────────────────
        let signer = StellarExactSigner::from_secret_key(&stellar_key)?;
        println!("Stellar account ID: {}", signer.account_id());
        println!();
        println!("NOTE: Fund your testnet account at:");
        println!("  https://friendbot.stellar.org/?addr={}", signer.account_id());

        let c = X402ClientBuilder::default()
            .stellar_signer(signer)
            .max_payment_atomic(10_000_000) // $1 max
            .build();

        (c, None)
    };

    // ── Determine target URL ───────────────────────────────────────────────
    let target_url = if let Some(addr) = demo_mode {
        format!("http://{}/paid", addr)
    } else {
        // Real Stellar x402 endpoint — replace with actual hackathon target
        // The Stellar Hacks judges test against real endpoints
        "https://your-x402-stellar-api.example.com/weather".into()
    };

    println!("\n=== Stellar x402 Agent Demo ===\n");
    println!("Target: {}", target_url);
    println!();

    // ── Step 1: Probe (discover payment requirements) ─────────────────────
    println!("[1] Probing endpoint...");
    let probe_resp = reqwest::get(&target_url).await?;
    if probe_resp.status().as_u16() == 402 {
        let pr = x402_agent::client::parse_payment_required(&probe_resp)?;
        println!("    402 received — {} payment option(s):", pr.accepts.len());
        for req in &pr.accepts {
            println!("      {} {} {} on {}", req.scheme, req.amount, req.asset, req.network);
        }
    }

    // ── Step 2: Make paid request ─────────────────────────────────────────
    println!("\n[2] Making paid request...");
    match client.get(&target_url).await {
        Ok(result) => {
            if result.payment_payload.is_some() {
                println!("    ✓ Payment submitted to Stellar network");
                if let Some(req) = &result.requirements_used {
                    println!("      Network : {}", req.network);
                    println!("      Amount  : {}", req.amount);
                    println!("      Asset   : {}", req.asset);
                }
                if let Some(pr) = &result.payment_response {
                    if let Some(tx) = &pr.transaction {
                        println!("      Tx hash : {}", tx);
                        println!("      View at : https://stellar.expert/explorer/testnet/tx/{}", tx);
                    }
                }
            }
            println!("\n    Response: {}", result.response.text().await?);
        }
        Err(e) => {
            println!("    Error: {}", e);
            println!();
            println!("    If this is a real Stellar endpoint, ensure:");
            println!("    1. Your account is funded on testnet (friendbot)");
            println!("    2. The USDC SAC contract address is correct");
            println!("    3. The OpenZeppelin facilitator is reachable");
        }
    }

    println!("\n=== Demo complete ===");
    println!();
    println!("For the Stellar Hacks hackathon:");
    println!("  1. Replace target URL with your x402-protected API");
    println!("  2. Use real STELLAR_SECRET_KEY funded on testnet");
    println!("  3. Build your server with @x402/express + stellar:testnet network");
    println!("  4. Record a 2-3 min demo video showing real testnet transactions");
    println!();
    println!("OpenZeppelin Stellar Facilitator:");
    println!("  Testnet: https://channels.openzeppelin.com/x402/testnet");
    println!("  Mainnet: https://channels.openzeppelin.com/x402");

    Ok(())
}
