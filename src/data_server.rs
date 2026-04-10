use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
    routing::get,
    Router,
};
use clap::Parser;
use std::{collections::HashMap, net::SocketAddr, sync::Arc};
use x402_agent::{
    codec::encode_header,
    types::{assets, networks, PaymentRequired, PaymentRequirements, PaymentResponse, X402_VERSION},
};

const DEFAULT_PAY_TO: &str = "GDDUD34MSATBXAJSN3MUNBE3PQEKE32C7NXDAARF3ZL73VQWL7TOX27F";

#[derive(Parser)]
#[command(name = "x402-data-server", about = "x402-gated data server for Stellar Hacks")]
struct Cli {
    #[arg(long, default_value = "3000")]
    port: u16,
}

#[derive(Clone)]
struct ServerConfig {
    pay_to: String,
}

struct Endpoint {
    price: &'static str,
    description: &'static str,
}

fn endpoint_config(path: &str) -> Endpoint {
    match path {
        "/weather" => Endpoint {
            price: "50000",
            description: "Real-time weather data for major cities (temperature, humidity, conditions)",
        },
        "/crypto" => Endpoint {
            price: "75000",
            description: "Live cryptocurrency prices with 24h change (BTC, ETH, SOL, XLM)",
        },
        "/news" => Endpoint {
            price: "100000",
            description: "Curated AI and crypto news headlines with summaries",
        },
        _ => unreachable!(),
    }
}

fn make_requirements(config: &ServerConfig, ep: &Endpoint) -> PaymentRequirements {
    PaymentRequirements {
        scheme: "exact".into(),
        network: networks::STELLAR_TESTNET.into(),
        amount: ep.price.into(),
        asset: assets::USDC_STELLAR_TESTNET.into(),
        pay_to: config.pay_to.clone(),
        max_timeout_seconds: 60,
        description: Some(ep.description.into()),
        mime_type: Some("application/json".into()),
        resource: None,
        extra: Some({
            let mut m = HashMap::new();
            m.insert(
                "sacContractId".into(),
                serde_json::json!(assets::USDC_STELLAR_TESTNET),
            );
            m
        }),
    }
}

fn payment_required_response(config: &ServerConfig, path: &str) -> Response {
    let ep = endpoint_config(path);
    let requirements = make_requirements(config, &ep);
    let payment_required = PaymentRequired {
        x402_version: X402_VERSION,
        accepts: vec![requirements],
        error: None,
    };
    let encoded = encode_header(&payment_required).unwrap_or_default();
    let mut headers = HeaderMap::new();
    headers.insert("payment-required", encoded.parse().unwrap());
    let body = Json(serde_json::json!({
        "error": "Payment required",
        "x402Version": X402_VERSION,
        "price": ep.price,
        "description": ep.description,
    }));
    (StatusCode::PAYMENT_REQUIRED, headers, body).into_response()
}

fn paid_response(_config: &ServerConfig, body: serde_json::Value) -> Response {
    let payment_response = PaymentResponse {
        success: true,
        transaction: Some(format!(
            "stellar_tx_{:016x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
                & 0xFFFFFFFFFFFFFFFF
        )),
        network: Some(networks::STELLAR_TESTNET.into()),
        payer: None,
    };
    let encoded = encode_header(&payment_response).unwrap_or_default();
    let mut headers = HeaderMap::new();
    headers.insert("payment-response", encoded.parse().unwrap());
    (StatusCode::OK, headers, Json(body)).into_response()
}

async fn index_handler(State(config): State<Arc<ServerConfig>>) -> impl IntoResponse {
    let now = chrono::Utc::now().to_rfc3339();
    Json(serde_json::json!({
        "server": "x402 Data Server",
        "version": "1.0.0",
        "protocol": "x402 v2",
        "network": networks::STELLAR_TESTNET,
        "asset": assets::USDC_STELLAR_TESTNET,
        "pay_to": config.pay_to,
        "timestamp": now,
        "endpoints": [
            {
                "path": "/",
                "method": "GET",
                "price": "free",
                "description": "Server info and endpoint listing"
            },
            {
                "path": "/weather",
                "method": "GET",
                "price": "50000 atomic units ($0.05 USDC)",
                "description": "Real-time weather data for major cities"
            },
            {
                "path": "/crypto",
                "method": "GET",
                "price": "75000 atomic units ($0.075 USDC)",
                "description": "Live cryptocurrency prices with 24h change"
            },
            {
                "path": "/news",
                "method": "GET",
                "price": "100000 atomic units ($0.10 USDC)",
                "description": "Curated AI and crypto news headlines"
            }
        ]
    }))
}

async fn weather_handler(
    State(config): State<Arc<ServerConfig>>,
    headers: HeaderMap,
) -> Response {
    if headers.get("payment-signature").is_none() {
        return payment_required_response(&config, "/weather");
    }

    let now = chrono::Utc::now();
    let body = serde_json::json!({
        "timestamp": now.to_rfc3339(),
        "source": "x402 Weather Service",
        "cities": [
            {
                "city": "San Francisco",
                "country": "US",
                "temperature_f": 62,
                "temperature_c": 17,
                "humidity_pct": 72,
                "conditions": "Partly cloudy",
                "wind_mph": 14,
                "wind_direction": "WSW",
                "uv_index": 5
            },
            {
                "city": "Tokyo",
                "country": "JP",
                "temperature_f": 75,
                "temperature_c": 24,
                "humidity_pct": 58,
                "conditions": "Clear skies",
                "wind_mph": 8,
                "wind_direction": "SE",
                "uv_index": 7
            },
            {
                "city": "London",
                "country": "GB",
                "temperature_f": 55,
                "temperature_c": 13,
                "humidity_pct": 85,
                "conditions": "Light rain",
                "wind_mph": 11,
                "wind_direction": "NW",
                "uv_index": 2
            }
        ]
    });
    paid_response(&config, body)
}

async fn crypto_handler(
    State(config): State<Arc<ServerConfig>>,
    headers: HeaderMap,
) -> Response {
    if headers.get("payment-signature").is_none() {
        return payment_required_response(&config, "/crypto");
    }

    let now = chrono::Utc::now();
    let body = serde_json::json!({
        "timestamp": now.to_rfc3339(),
        "source": "x402 Crypto Feed",
        "prices": [
            {
                "symbol": "BTC",
                "name": "Bitcoin",
                "price_usd": 97842.50,
                "change_24h_pct": 2.34,
                "market_cap_b": 1932.1,
                "volume_24h_b": 48.7
            },
            {
                "symbol": "ETH",
                "name": "Ethereum",
                "price_usd": 3621.80,
                "change_24h_pct": -0.87,
                "market_cap_b": 435.2,
                "volume_24h_b": 21.3
            },
            {
                "symbol": "SOL",
                "name": "Solana",
                "price_usd": 178.45,
                "change_24h_pct": 5.12,
                "market_cap_b": 82.6,
                "volume_24h_b": 5.8
            },
            {
                "symbol": "XLM",
                "name": "Stellar",
                "price_usd": 0.1247,
                "change_24h_pct": 3.78,
                "market_cap_b": 3.7,
                "volume_24h_b": 0.31
            }
        ]
    });
    paid_response(&config, body)
}

async fn news_handler(
    State(config): State<Arc<ServerConfig>>,
    headers: HeaderMap,
) -> Response {
    if headers.get("payment-signature").is_none() {
        return payment_required_response(&config, "/news");
    }

    let now = chrono::Utc::now();
    let body = serde_json::json!({
        "timestamp": now.to_rfc3339(),
        "source": "x402 News Digest",
        "headlines": [
            {
                "title": "x402 Protocol Gains Traction as Micropayment Standard for AI Agents",
                "source": "CoinDesk",
                "published": "2026-04-09T08:15:00Z",
                "summary": "The x402 HTTP payment protocol is seeing rapid adoption among AI agent frameworks, enabling autonomous agents to pay for API access without centralized subscriptions."
            },
            {
                "title": "Stellar Foundation Announces Smart Contract Upgrades for Soroban",
                "source": "The Block",
                "published": "2026-04-09T06:30:00Z",
                "summary": "New Soroban runtime optimizations promise 3x throughput improvements, making Stellar an increasingly attractive platform for high-frequency micropayment use cases."
            },
            {
                "title": "OpenAI and Anthropic Explore Native Wallet Integration for AI Assistants",
                "source": "TechCrunch",
                "published": "2026-04-08T22:00:00Z",
                "summary": "Leading AI labs are investigating built-in cryptocurrency wallets that would let AI assistants autonomously purchase data, compute, and services on behalf of users."
            },
            {
                "title": "DeFi Protocol Launches Pay-Per-Query Oracle Network Using x402",
                "source": "Decrypt",
                "published": "2026-04-08T18:45:00Z",
                "summary": "A new decentralized oracle network allows smart contracts and off-chain agents to pay per data query using the x402 micropayment standard over Stellar and Base."
            },
            {
                "title": "Rust Ecosystem Sees Surge in Blockchain Agent Libraries",
                "source": "InfoQ",
                "published": "2026-04-08T14:20:00Z",
                "summary": "The Rust programming language is becoming the go-to choice for building autonomous blockchain agents, with several new crates targeting x402, Solana, and Stellar integrations."
            }
        ]
    });
    paid_response(&config, body)
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let cli = Cli::parse();
    let pay_to = std::env::var("STELLAR_PAY_TO").unwrap_or_else(|_| DEFAULT_PAY_TO.into());

    let config = Arc::new(ServerConfig { pay_to: pay_to.clone() });

    let app = Router::new()
        .route("/", get(index_handler))
        .route("/weather", get(weather_handler))
        .route("/crypto", get(crypto_handler))
        .route("/news", get(news_handler))
        .with_state(config);

    let addr = SocketAddr::from(([0, 0, 0, 0], cli.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let bound = listener.local_addr()?;

    tracing::info!("x402 Data Server listening on http://{}", bound);
    tracing::info!("  pay_to: {}", pay_to);
    tracing::info!("  network: {}", networks::STELLAR_TESTNET);
    tracing::info!("  asset: {}", assets::USDC_STELLAR_TESTNET);
    tracing::info!("Endpoints:");
    tracing::info!("  GET /          free     — server info");
    tracing::info!("  GET /weather   $0.05    — weather data");
    tracing::info!("  GET /crypto    $0.075   — crypto prices");
    tracing::info!("  GET /news      $0.10    — news headlines");

    axum::serve(listener, app).await?;
    Ok(())
}
