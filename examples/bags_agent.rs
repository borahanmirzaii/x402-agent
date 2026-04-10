//! Bags Hackathon — AI Agent with x402 Payments (Solana/EVM)
//!
//! The Bags Hackathon (AI Agents track) requires:
//! - Integration with the Bags REST API / TypeScript SDK
//! - Autonomous agents that trade, analyze markets, or manage token communities on Solana
//! - Token linked on bags.fm
//!
//! This example shows how an AI agent loop uses x402 to autonomously pay for:
//! - Market data APIs
//! - LLM inference
//! - Agent-to-agent coordination services
//!
//! The x402 payments happen transparently inside `client.get()`.
//!
//! ## Adapting for Solana (Bags is Solana-native)
//! Bags uses Solana/USDC. The x402-agent crate stubs Solana signing.
//! To complete: implement the SPL token transfer payload in `solana_signer.rs`,
//! using `solana-sdk` + `spl-token` crates (see TODO comments).
//!
//! Run:
//!   cargo run --example bags_agent -- --evm-key 0xYourKey

use x402_agent::{
    client::X402ClientBuilder,
    evm::EvmEip3009Signer,
    types::networks,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();

    // ── Configure agent wallet ─────────────────────────────────────────────
    // In production: load from environment variable or secure vault
    let evm_key = std::env::var("EVM_PRIVATE_KEY")
        .unwrap_or_else(|_| {
            eprintln!("Set EVM_PRIVATE_KEY env var for real payments.");
            eprintln!("Using mock key (will fail on testnet).");
            "0x0000000000000000000000000000000000000000000000000000000000000001".into()
        });

    let signer = EvmEip3009Signer::from_hex(&evm_key)?;
    println!("Agent EVM address: {}", signer.address()?);

    // ── Build x402 client with spending cap ────────────────────────────────
    // Cap: $0.10 per request (100,000 atomic units of USDC with 6 decimals)
    let client = X402ClientBuilder::default()
        .evm_signer(signer)
        .max_payment_atomic(100_000) // $0.10 max per call
        .build();

    // ── Agent loop ─────────────────────────────────────────────────────────
    println!("\n=== Bags AI Agent Loop ===\n");

    // Step 1: Get market data (paid API call)
    println!("[1] Fetching market data...");
    match client.get("https://api.bags.fm/v1/market/top-tokens").await {
        Ok(result) => {
            if let Some(req) = &result.requirements_used {
                println!(
                    "    Paid: {} {} on {}",
                    req.amount, req.asset, req.network
                );
            } else {
                println!("    (free endpoint)");
            }
            let text = result.response.text().await?;
            println!("    Response: {}...", &text[..text.len().min(200)]);
        }
        Err(e) => println!("    [demo mode] would pay for market data: {}", e),
    }

    // Step 2: Pay for LLM analysis (agent-to-agent x402 payment)
    println!("\n[2] Requesting LLM market analysis...");
    match client.get("https://api.bags.fm/v1/ai/analyze?query=top-movers").await {
        Ok(result) => {
            println!("    Analysis received (paid: {})", result.payment_payload.is_some());
        }
        Err(e) => println!("    [demo mode] would pay for analysis: {}", e),
    }

    // Step 3: Execute trading action via Bags API
    println!("\n[3] Agent decision: buy signal detected");
    println!("    [demo mode] Would call Bags API to execute trade...");
    println!("    Integration point: POST https://api.bags.fm/v1/tokens/buy");
    println!("    with bags-sdk TypeScript client (or HTTP directly)");

    println!("\n=== Agent loop complete ===");
    println!("\nFor the Bags hackathon, extend this by:");
    println!("  1. Integrating bags.fm TypeScript SDK via Node.js subprocess or WASM");
    println!("  2. Adding Solana SPL token signing (see src/solana/ stub)");
    println!("  3. Implementing Claude Skills integration for market analysis");
    println!("  4. Building autonomous trading logic with spending limits");

    Ok(())
}
