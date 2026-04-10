//! x402-agent CLI
//!
//! A command-line tool for making x402 micropayments.
//!
//! ## Usage
//!
//! ```
//! # Pay for a protected resource (EVM / Base Sepolia)
//! x402-agent pay https://api.example.com/protected \
//!     --evm-key 0xYourPrivateKey
//!
//! # Pay with Stellar
//! x402-agent pay https://api.example.com/protected \
//!     --stellar-key SYourStellarSecretKey
//!
//! # Start a local mock server and pay it (no real blockchain)
//! x402-agent mock --port 3000
//! # Then in another terminal:
//! x402-agent pay http://localhost:3000/paid --evm-key 0x...
//!
//! # Probe a URL to see payment requirements without paying
//! x402-agent probe https://api.example.com/protected
//! ```

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;
use x402_agent::{
    client::X402ClientBuilder,
    evm::EvmEip3009Signer,
    mock_server::{MockServerConfig, start as start_mock},
    stellar::StellarExactSigner,
    client::parse_payment_required,
};

#[derive(Parser)]
#[command(
    name = "x402-agent",
    about = "Minimal Rust x402 micropayment agent",
    version = "0.1.0"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Make a payment to access a protected resource
    Pay {
        /// URL to request
        url: String,

        /// EVM private key (hex, with or without 0x prefix)
        #[arg(long, env = "EVM_PRIVATE_KEY")]
        evm_key: Option<String>,

        /// Stellar secret key (S...)
        #[arg(long, env = "STELLAR_SECRET_KEY")]
        stellar_key: Option<String>,

        /// Maximum payment in atomic units (refuse if cost exceeds this)
        #[arg(long, default_value = "10000000")]
        max_payment: u128,

        /// HTTP method (GET or POST)
        #[arg(long, default_value = "GET")]
        method: String,
    },

    /// Probe a URL to see its payment requirements without paying
    Probe {
        /// URL to probe
        url: String,
    },

    /// Start a local mock x402 server for testing
    Mock {
        /// Port to listen on
        #[arg(long, default_value = "3000")]
        port: u16,

        /// Price in USDC atomic units
        #[arg(long, default_value = "10000")]
        price: String,

        /// Network (e.g. eip155:84532, stellar:testnet)
        #[arg(long, default_value = "eip155:84532")]
        network: String,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize logging
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("x402_agent=info".parse()?))
        .with_target(false)
        .init();

    let cli = Cli::parse();

    match cli.command {
        Command::Pay { url, evm_key, stellar_key, max_payment, method } => {
            run_pay(&url, evm_key, stellar_key, max_payment, &method).await?
        }
        Command::Probe { url } => {
            run_probe(&url).await?
        }
        Command::Mock { port, price, network } => {
            run_mock(port, price, network).await?
        }
    }

    Ok(())
}

/// `pay` subcommand handler.
async fn run_pay(
    url: &str,
    evm_key: Option<String>,
    stellar_key: Option<String>,
    max_payment: u128,
    method: &str,
) -> anyhow::Result<()> {
    let mut builder = X402ClientBuilder::default()
        .max_payment_atomic(max_payment);

    if let Some(key) = evm_key {
        let signer = EvmEip3009Signer::from_hex(&key)?;
        println!("EVM address: {}", signer.address()?);
        builder = builder.evm_signer(signer);
    }

    if let Some(key) = stellar_key {
        let signer = StellarExactSigner::from_secret_key(&key)?;
        println!("Stellar account: {}", signer.account_id());
        builder = builder.stellar_signer(signer);
    }

    let client = builder.build();

    println!("→ {method} {url}");

    let http_method = match method.to_uppercase().as_str() {
        "GET"  => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        other  => anyhow::bail!("unsupported method: {}", other),
    };

    let result = client.request(http_method, url, None).await?;

    if result.payment_payload.is_some() {
        println!("✓ Payment sent");
        if let Some(req) = &result.requirements_used {
            println!(
                "  Network : {}",
                req.network
            );
            println!(
                "  Amount  : {} ({})",
                req.amount, req.asset
            );
        }
        if let Some(pr) = &result.payment_response {
            if let Some(tx) = &pr.transaction {
                println!("  Tx hash : {}", tx);
            }
        }
    }

    println!("← Status: {}", result.response.status());
    let body = result.response.text().await?;
    println!("{}", body);

    Ok(())
}

/// `probe` subcommand handler.
async fn run_probe(url: &str) -> anyhow::Result<()> {
    let client = reqwest::Client::new();
    let resp = client.get(url).send().await?;

    if resp.status() != reqwest::StatusCode::PAYMENT_REQUIRED {
        println!("Status: {} (no payment required)", resp.status());
        return Ok(());
    }

    println!("Status: 402 Payment Required");
    println!();

    let payment_required = parse_payment_required(&resp)?;

    println!("x402 Version : {}", payment_required.x402_version);
    println!("Options      : {}", payment_required.accepts.len());
    println!();

    for (i, req) in payment_required.accepts.iter().enumerate() {
        println!("Option #{}", i + 1);
        println!("  Scheme    : {}", req.scheme);
        println!("  Network   : {}", req.network);
        println!("  Amount    : {} (atomic units)", req.amount);
        println!("  Asset     : {}", req.asset);
        println!("  Pay To    : {}", req.pay_to);
        println!("  Timeout   : {}s", req.max_timeout_seconds);
        if let Some(desc) = &req.description {
            println!("  Desc      : {}", desc);
        }
        println!();
    }

    Ok(())
}

/// `mock` subcommand handler.
async fn run_mock(port: u16, price: String, network: String) -> anyhow::Result<()> {
    println!("Starting mock x402 server...");

    let mut config = MockServerConfig::default();
    config.price = price;

    // Update asset and token_name based on network
    if network.starts_with("stellar:") {
        config.network = network.clone();
        config.asset = x402_agent::types::assets::USDC_STELLAR_TESTNET.into();
        config.token_name = "USDC".into();
        config.pay_to = "GAAZI4TCR3TY5OJHCTJC2A4QSY6CJWJH5IAJTGKIN2ER7LBNVKOCCWN".into();
    } else {
        config.network = network.clone();
    }

    let addr = start_mock(port, config).await?;

    println!();
    println!("Mock server running:");
    println!("  Free   : http://{}/free", addr);
    println!("  Paid   : http://{}/paid", addr);
    println!();
    println!("Press Ctrl+C to stop.");
    println!();
    println!("Test with:");
    println!("  x402-agent probe http://{}/paid", addr);
    println!("  x402-agent pay http://{}/paid --evm-key 0xYourPrivateKey", addr);

    // Keep running until Ctrl+C
    tokio::signal::ctrl_c().await?;
    println!("\nShutting down.");
    Ok(())
}
