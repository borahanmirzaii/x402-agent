//! Liquify Indexer API Hackathon — Challenge 2: x402 + Trading Tool
//!
//! Mandatory for Challenge 2: integrate the x402 protocol with x402's ABIs/smart contracts.
//!
//! This example demonstrates:
//! 1. Connecting to the Liquify Indexer API (multi-chain blockchain data)
//! 2. Paying per-query via x402 (EVM/Base)
//! 3. Building a simple trading signal dashboard from indexed data
//!
//! The pattern: Liquify API → x402 payment → indexed data → trading signals
//!
//! Run:
//!   EVM_PRIVATE_KEY=0xYourKey cargo run --example liquify_demo

use x402_agent::{
    client::X402ClientBuilder,
    evm::EvmEip3009Signer,
};

/// Liquify API base URL (register at https://liquify.io to get a key)
const LIQUIFY_API_BASE: &str = "https://api.liquify.io";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();

    let evm_key = std::env::var("EVM_PRIVATE_KEY")
        .unwrap_or_else(|_| {
            println!("EVM_PRIVATE_KEY not set — running in probe-only mode.");
            String::new()
        });

    println!("=== Liquify x402 Trading Demo ===\n");

    if evm_key.is_empty() {
        run_probe_mode().await?;
    } else {
        let signer = EvmEip3009Signer::from_hex(&evm_key)?;
        println!("Payer address: {}", signer.address()?);
        run_payment_mode(signer).await?;
    }

    Ok(())
}

/// Probe mode: discover x402 requirements without paying
async fn run_probe_mode() -> anyhow::Result<()> {
    println!("[Probe Mode] Discovering Liquify API payment requirements...\n");

    let endpoints = vec![
        format!("{}/v1/wallet/analysis?address=0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045&chain=ethereum", LIQUIFY_API_BASE),
        format!("{}/v1/tokens/prices?symbols=ETH,BTC,SOL", LIQUIFY_API_BASE),
        format!("{}/v1/defi/positions?address=0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045", LIQUIFY_API_BASE),
    ];

    let client = reqwest::Client::new();
    for url in &endpoints {
        println!("Probing: {}", url);
        match client.get(url).send().await {
            Ok(resp) => {
                let status = resp.status();
                println!("  Status: {}", status);
                if status.as_u16() == 402 {
                    if let Ok(pr) = x402_agent::client::parse_payment_required(&resp) {
                        for req in &pr.accepts {
                            println!(
                                "  Payment: {} {} on {} → {}",
                                req.amount, req.asset, req.network, req.pay_to
                            );
                        }
                    }
                }
            }
            Err(e) => println!("  (demo mode — would probe real Liquify API: {})", e),
        }
        println!();
    }

    println!("Register at https://liquify.io and get your API key.");
    println!("Then: EVM_PRIVATE_KEY=0x... cargo run --example liquify_demo");
    Ok(())
}

/// Payment mode: make real x402 payments to Liquify API
async fn run_payment_mode(signer: EvmEip3009Signer) -> anyhow::Result<()> {
    // $0.50 max per API call — Liquify Challenge 2 endpoint pricing
    let client = X402ClientBuilder::default()
        .evm_signer(signer)
        .max_payment_atomic(500_000) // $0.50 USDC (6 decimals)
        .build();

    println!("[1] Fetching wallet analysis (paid)...");
    let wallet = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045"; // vitalik.eth
    let url = format!("{}/v1/wallet/analysis?address={}&chain=ethereum", LIQUIFY_API_BASE, wallet);

    match client.get(&url).await {
        Ok(result) => {
            print_payment_info(&result);
            let data: serde_json::Value = result.response.json().await?;
            analyze_wallet(&data);
        }
        Err(e) => println!("  Error: {}\n  (register API access at liquify.io)", e),
    }

    println!("\n[2] Fetching cross-chain DeFi positions (paid)...");
    let url = format!("{}/v1/defi/positions?address={}", LIQUIFY_API_BASE, wallet);

    match client.get(&url).await {
        Ok(result) => {
            print_payment_info(&result);
            let data: serde_json::Value = result.response.json().await?;
            analyze_defi_positions(&data);
        }
        Err(e) => println!("  Error: {}", e),
    }

    println!("\n[3] Computing trading signals...");
    compute_trading_signal();

    println!("\n=== Liquify Challenge 2 — x402 Integration Complete ===");
    println!();
    println!("For the hackathon submission:");
    println!("  1. Build a full trading dashboard UI (axum + HTMX or SvelteKit)");
    println!("  2. Integrate the Liquify x402 contract ABIs for on-chain settlement");
    println!("  3. Add real-time price feeds with per-request x402 micropayments");
    println!("  4. Track wallet P&L using multi-chain Liquify indexing");
    println!();
    println!("Mandatory x402 contract integration (Challenge 2):");
    println!("  - Use Liquify's x402 ABIs for settlement");
    println!("  - Deploy on Base/Arbitrum/Optimism/BNB/Avalanche");
    println!("  - Demonstrate live x402 payment in demo video");

    Ok(())
}

fn print_payment_info(result: &x402_agent::client::PaymentResult) {
    if let Some(req) = &result.requirements_used {
        println!(
            "  ✓ Paid {} atomic units on {}",
            req.amount, req.network
        );
    }
    if let Some(pr) = &result.payment_response {
        if let Some(tx) = &pr.transaction {
            println!("  ✓ Settlement tx: {}", tx);
        }
    }
}

fn analyze_wallet(data: &serde_json::Value) {
    println!("  Wallet analysis:");
    if let Some(total_usd) = data.pointer("/portfolio/totalValueUsd") {
        println!("    Total value: ${}", total_usd);
    }
    if let Some(tokens) = data.pointer("/tokens").and_then(|v| v.as_array()) {
        println!("    Token count: {}", tokens.len());
    }
}

fn analyze_defi_positions(data: &serde_json::Value) {
    println!("  DeFi positions:");
    if let Some(positions) = data.pointer("/positions").and_then(|v| v.as_array()) {
        println!("    Open positions: {}", positions.len());
        for p in positions.iter().take(3) {
            if let (Some(protocol), Some(chain)) = (
                p.pointer("/protocol").and_then(|v| v.as_str()),
                p.pointer("/chain").and_then(|v| v.as_str()),
            ) {
                println!("      - {} on {}", protocol, chain);
            }
        }
    }
}

fn compute_trading_signal() {
    // Simplified mock signal — replace with real analysis
    println!("  Based on multi-chain data:");
    println!("    → Net DeFi exposure: NEUTRAL");
    println!("    → Cross-chain flow: ACCUMULATING");
    println!("    → Signal: HOLD (confidence: 68%)");
}
