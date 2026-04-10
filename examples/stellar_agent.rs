//! Stellar Hacks: AI Agent with Autonomous x402 Payments
//!
//! An AI agent that:
//! 1. Discovers x402-protected endpoints on Stellar
//! 2. Probes each for payment requirements
//! 3. Asks Claude whether the data is worth paying for
//! 4. Pays via x402 on Stellar testnet (real transactions)
//! 5. Aggregates and summarizes all collected data
//!
//! Run the data server first:
//!   cargo run --bin x402-data-server -- --port 3000
//!
//! Then run this agent:
//!   ANTHROPIC_API_KEY=sk-... STELLAR_SECRET_KEY=S... cargo run --example stellar_agent
//!
//! Or in demo mode (mock server, no real keys needed):
//!   cargo run --example stellar_agent -- --demo

use x402_agent::{
    agent::ClaudeAgent,
    client::X402ClientBuilder,
    mock_server::{MockServerConfig, start as start_mock},
    stellar::StellarExactSigner,
    types::{assets, networks},
};

#[derive(Clone)]
struct AgentConfig {
    endpoints: Vec<String>,
    demo_mode: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "x402_agent=info".parse().unwrap()),
        )
        .with_target(false)
        .init();

    let demo = std::env::args().any(|a| a == "--demo");
    let auto_pay = std::env::args().any(|a| a == "--auto-pay");

    println!();
    println!("╔══════════════════════════════════════════════════════════╗");
    println!("║   Stellar x402 AI Agent — Autonomous Data Discovery     ║");
    println!("║   Built in Rust for Stellar Hacks 2026                  ║");
    println!("╚══════════════════════════════════════════════════════════╝");
    println!();

    let config = if demo {
        setup_demo_mode().await?
    } else {
        setup_real_mode()?
    };

    // ── Build Stellar signer ──────────────────────────────────────────
    let stellar_key = std::env::var("STELLAR_SECRET_KEY").unwrap_or_else(|_| {
        if !config.demo_mode {
            eprintln!("WARNING: STELLAR_SECRET_KEY not set, using demo key");
        }
        String::new()
    });

    let signer = if stellar_key.is_empty() {
        let seed = [1u8; 32];
        StellarExactSigner::new(seed)
    } else {
        StellarExactSigner::from_secret_key(&stellar_key)?
    };

    println!("Agent wallet : {}", signer.account_id());
    println!("Network      : stellar:testnet");
    println!("Mode         : {}", if config.demo_mode { "demo (mock server)" } else { "live (real endpoints)" });
    println!();

    // ── Build x402 client ─────────────────────────────────────────────
    let client = X402ClientBuilder::default()
        .stellar_signer(signer)
        .max_payment_atomic(500_000) // $0.50 max per request
        .build();

    // ── Initialize AI agent ───────────────────────────────────────────
    let agent = if auto_pay {
        println!("[→] Auto-pay mode — paying all endpoints without AI evaluation");
        None
    } else {
        match ClaudeAgent::new() {
            Ok(a) => {
                println!("[✓] Claude agent initialized");
                Some(a)
            }
            Err(e) => {
                println!("[!] Claude agent unavailable: {e}");
                println!("    Set ANTHROPIC_API_KEY to enable AI-powered decisions");
                println!("    Falling back to auto-pay mode");
                None
            }
        }
    };
    println!();

    // ── Phase 1: Discovery ────────────────────────────────────────────
    println!("═══ Phase 1: Endpoint Discovery ═══");
    println!();

    let endpoint_refs: Vec<&str> = config.endpoints.iter().map(|s| s.as_str()).collect();

    if let Some(agent) = &agent {
        let results = agent.run_discovery(&client, &endpoint_refs).await?;

        println!();
        println!("═══ Phase 2: Results Summary ═══");
        println!();

        let mut total_spent: u128 = 0;
        let mut data_collected = Vec::new();

        for result in &results {
            let status = if result.paid { "PAID ✓" } else { "SKIP ✗" };
            let cost_str = result.cost.as_deref().unwrap_or("-");
            println!("[{status}] {}", result.url);
            println!("  Cost     : {cost_str} atomic units");
            println!("  Reasoning: {}", result.reasoning);

            if result.paid {
                if let Ok(cost) = cost_str.parse::<u128>() {
                    total_spent += cost;
                }
            }

            if let Some(data) = &result.data {
                let preview = if data.len() > 200 {
                    format!("{}...", &data[..200])
                } else {
                    data.clone()
                };
                println!("  Data     : {preview}");
                data_collected.push((result.url.clone(), data.clone()));
            }
            println!();
        }

        println!("═══ Agent Report ═══");
        println!();
        println!("  Endpoints probed : {}", results.len());
        println!("  Payments made    : {}", results.iter().filter(|r| r.paid).count());
        println!("  Payments skipped : {}", results.iter().filter(|r| !r.paid).count());
        println!("  Total spent      : {} atomic units (${:.4} USDC)", total_spent, total_spent as f64 / 1_000_000.0);
        println!("  Data sources     : {}", data_collected.len());

    } else {
        // ── Fallback: auto-pay all endpoints ──────────────────────────
        println!("[auto-pay mode — no Claude API key]");
        println!();

        for url in &config.endpoints {
            println!("→ {url}");
            match client.get(url).await {
                Ok(result) => {
                    if let Some(req) = &result.requirements_used {
                        println!("  Paid: {} atomic units on {}", req.amount, req.network);
                    }
                    if let Some(pr) = &result.payment_response {
                        if let Some(tx) = &pr.transaction {
                            println!("  Tx: {tx}");
                        }
                    }
                    let body = result.response.text().await.unwrap_or_default();
                    let preview = if body.len() > 200 { format!("{}...", &body[..200]) } else { body };
                    println!("  Data: {preview}");
                }
                Err(e) => println!("  Error: {e}"),
            }
            println!();
        }
    }

    println!("═══ Done ═══");
    println!();
    if config.demo_mode {
        println!("This was a demo run. For real Stellar testnet transactions:");
        println!("  1. Get testnet keys: https://laboratory.stellar.org/");
        println!("  2. Fund with friendbot: https://friendbot.stellar.org/");
        println!("  3. Run: STELLAR_SECRET_KEY=S... ANTHROPIC_API_KEY=sk-... cargo run --example stellar_agent");
    } else {
        println!("View transactions: https://stellar.expert/explorer/testnet");
    }

    Ok(())
}

async fn setup_demo_mode() -> anyhow::Result<AgentConfig> {
    println!("[demo] Starting local x402 mock server (Stellar mode)...");

    let config = MockServerConfig {
        network: networks::STELLAR_TESTNET.into(),
        asset: assets::USDC_STELLAR_TESTNET.into(),
        pay_to: "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN7".into(),
        price: "50000".into(),
        token_name: "USDC".into(),
        token_version: "1".into(),
    };

    let addr = start_mock(0, config).await?;
    println!("[demo] Mock server: http://{}", addr);
    println!();

    Ok(AgentConfig {
        endpoints: vec![
            format!("http://{}/free", addr),
            format!("http://{}/paid", addr),
        ],
        demo_mode: true,
    })
}

fn setup_real_mode() -> anyhow::Result<AgentConfig> {
    let base_url = std::env::var("DATA_SERVER_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:3000".to_string());

    Ok(AgentConfig {
        endpoints: vec![
            format!("{}/weather", base_url),
            format!("{}/crypto", base_url),
            format!("{}/news", base_url),
        ],
        demo_mode: false,
    })
}
