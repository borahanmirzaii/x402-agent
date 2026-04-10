use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::client::{parse_payment_required, X402Client};
use crate::error::X402Error;
use crate::types::PaymentRequirements;

const CLAUDE_API_URL: &str = "https://api.anthropic.com/v1/messages";
const CLAUDE_MODEL: &str = "claude-sonnet-4-20250514";

pub struct AgentDecision {
    pub should_pay: bool,
    pub reasoning: String,
}

pub struct DiscoveryResult {
    pub url: String,
    pub paid: bool,
    pub cost: Option<String>,
    pub reasoning: String,
    pub data: Option<String>,
}

pub struct ClaudeAgent {
    api_key: String,
    http: Client,
}

#[derive(Serialize)]
struct ClaudeRequest {
    model: String,
    max_tokens: u32,
    messages: Vec<ClaudeMessage>,
}

#[derive(Serialize)]
struct ClaudeMessage {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct ClaudeResponse {
    content: Vec<ContentBlock>,
}

#[derive(Deserialize)]
struct ContentBlock {
    text: Option<String>,
}

impl ClaudeAgent {
    pub fn new() -> Result<Self, X402Error> {
        let api_key = std::env::var("ANTHROPIC_API_KEY").map_err(|_| {
            X402Error::Other(
                "ANTHROPIC_API_KEY not set — required for AI-powered payment decisions".into(),
            )
        })?;

        tracing::info!("ClaudeAgent initialized");

        Ok(Self {
            api_key,
            http: Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .map_err(|e| X402Error::Other(format!("failed to build HTTP client: {e}")))?,
        })
    }

    pub async fn evaluate_payment(
        &self,
        endpoint_url: &str,
        requirements: &PaymentRequirements,
    ) -> Result<AgentDecision, X402Error> {
        let amount = &requirements.amount;
        let amount_atomic: u128 = amount.parse().unwrap_or(0);
        let amount_human = format!("{:.6}", amount_atomic as f64 / 1_000_000.0);
        let description = requirements
            .description
            .as_deref()
            .unwrap_or("(no description)");
        let network = &requirements.network;

        let prompt = format!(
            "You are an autonomous AI agent with a limited USDC budget. \
             Should you pay {amount} atomic units ({amount_human} USDC) for: {description}? \
             The endpoint is {endpoint_url} on {network}. \
             Reply with exactly YES or NO on the first line, followed by one sentence of reasoning."
        );

        tracing::debug!(%endpoint_url, %amount, %network, "evaluating payment with Claude");

        let body = ClaudeRequest {
            model: CLAUDE_MODEL.into(),
            max_tokens: 128,
            messages: vec![ClaudeMessage {
                role: "user".into(),
                content: prompt,
            }],
        };

        let resp = self
            .http
            .post(CLAUDE_API_URL)
            .header("x-api-key", &self.api_key)
            .header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| X402Error::Other(format!("Claude API request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(X402Error::Other(format!(
                "Claude API returned {status}: {text}"
            )));
        }

        let claude_resp: ClaudeResponse = resp.json().await?;
        let text = claude_resp
            .content
            .first()
            .and_then(|b| b.text.as_deref())
            .unwrap_or("NO\nFailed to parse Claude response");

        let mut lines = text.lines();
        let first_line = lines.next().unwrap_or("NO").trim().to_uppercase();
        let should_pay = first_line.starts_with("YES");
        let reasoning = lines.collect::<Vec<_>>().join(" ").trim().to_string();
        let reasoning = if reasoning.is_empty() {
            first_line.clone()
        } else {
            reasoning
        };

        tracing::info!(%endpoint_url, should_pay, %reasoning, "payment decision");

        Ok(AgentDecision {
            should_pay,
            reasoning,
        })
    }

    pub async fn run_discovery(
        &self,
        client: &X402Client,
        endpoints: &[&str],
    ) -> Result<Vec<DiscoveryResult>, X402Error> {
        let mut results = Vec::with_capacity(endpoints.len());

        for &url in endpoints {
            tracing::info!(%url, "probing endpoint");
            let result = self.probe_endpoint(client, url).await;
            match result {
                Ok(r) => results.push(r),
                Err(e) => {
                    tracing::debug!(%url, error = %e, "probe failed");
                    results.push(DiscoveryResult {
                        url: url.to_string(),
                        paid: false,
                        cost: None,
                        reasoning: format!("error: {e}"),
                        data: None,
                    });
                }
            }
        }

        Ok(results)
    }

    async fn probe_endpoint(
        &self,
        client: &X402Client,
        url: &str,
    ) -> Result<DiscoveryResult, X402Error> {
        // Plain GET to check for 402
        let probe = reqwest::get(url).await?;

        if probe.status() != StatusCode::PAYMENT_REQUIRED {
            let status = probe.status();
            let body = probe.text().await.unwrap_or_default();
            tracing::debug!(%url, %status, "endpoint did not return 402");
            return Ok(DiscoveryResult {
                url: url.to_string(),
                paid: false,
                cost: None,
                reasoning: format!("returned {status}, not a paid endpoint"),
                data: Some(body),
            });
        }

        let payment_required = parse_payment_required(&probe)?;

        if payment_required.accepts.is_empty() {
            return Ok(DiscoveryResult {
                url: url.to_string(),
                paid: false,
                cost: None,
                reasoning: "402 but no payment options".into(),
                data: None,
            });
        }

        let req = &payment_required.accepts[0];
        let decision = self.evaluate_payment(url, req).await?;

        if !decision.should_pay {
            return Ok(DiscoveryResult {
                url: url.to_string(),
                paid: false,
                cost: Some(req.amount.clone()),
                reasoning: decision.reasoning,
                data: None,
            });
        }

        tracing::info!(%url, amount = %req.amount, "paying for endpoint");
        let payment_result = client.get(url).await?;
        let body = payment_result.response.text().await.ok();

        Ok(DiscoveryResult {
            url: url.to_string(),
            paid: true,
            cost: Some(req.amount.clone()),
            reasoning: decision.reasoning,
            data: body,
        })
    }
}
