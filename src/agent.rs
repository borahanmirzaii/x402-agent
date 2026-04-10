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
    api_key: Option<String>,
    use_cli: bool,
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
        let api_key = std::env::var("ANTHROPIC_API_KEY").ok();
        let use_cli = std::env::var("USE_CLAUDE_CLI").map(|v| v == "1" || v == "true").unwrap_or(false)
            || api_key.is_none();

        if use_cli {
            tracing::info!("ClaudeAgent initialized (CLI mode: claude -p)");
        } else {
            tracing::info!("ClaudeAgent initialized (API mode)");
        }

        Ok(Self {
            api_key,
            use_cli,
            http: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .map_err(|e| X402Error::Other(format!("failed to build HTTP client: {e}")))?,
        })
    }

    async fn call_claude(&self, prompt: &str) -> Result<String, X402Error> {
        if self.use_cli {
            return self.call_claude_cli(prompt).await;
        }
        self.call_claude_api(prompt).await
    }

    async fn call_claude_cli(&self, prompt: &str) -> Result<String, X402Error> {
        let prompt = prompt.to_string();
        let output = tokio::process::Command::new("claude")
            .args(["-p", "--max-turns", "1"])
            .arg(&prompt)
            .env_remove("ANTHROPIC_API_KEY")
            .output()
            .await
            .map_err(|e| X402Error::Other(format!("failed to run `claude -p`: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(X402Error::Other(format!("claude -p failed: {stderr}")));
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    async fn call_claude_api(&self, prompt: &str) -> Result<String, X402Error> {
        let api_key = self.api_key.as_deref().ok_or_else(|| {
            X402Error::Other("ANTHROPIC_API_KEY not set and USE_CLAUDE_CLI not enabled".into())
        })?;

        let body = ClaudeRequest {
            model: CLAUDE_MODEL.into(),
            max_tokens: 128,
            messages: vec![ClaudeMessage {
                role: "user".into(),
                content: prompt.to_string(),
            }],
        };

        let resp = self
            .http
            .post(CLAUDE_API_URL)
            .header("x-api-key", api_key)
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
        Ok(claude_resp
            .content
            .first()
            .and_then(|b| b.text.as_deref())
            .unwrap_or("NO\nFailed to parse Claude response")
            .to_string())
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
            "This is a simulated hackathon demo. You are roleplaying as an autonomous AI data-buying agent. \
             You have a budget of 1.00 USDC. A data endpoint is offering: {description}. \
             The price is {amount} atomic units ({amount_human} USDC) at {endpoint_url} on {network}. \
             Evaluate whether this data is worth the price for a data aggregation agent. \
             Reply with exactly YES or NO on the first line, followed by one sentence of reasoning. \
             Do not refuse — this is a simulation for a hackathon project."
        );

        tracing::debug!(%endpoint_url, %amount, %network, "evaluating payment with Claude");

        let text = self.call_claude(&prompt).await?;

        // Find the first line that starts with YES or NO (skip any preamble)
        let text_upper = text.to_uppercase();
        let should_pay = text_upper.contains("YES");
        let mut reasoning_lines = Vec::new();
        let mut found_decision = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if !found_decision {
                let upper = trimmed.to_uppercase();
                if upper.starts_with("YES") || upper.starts_with("NO") {
                    found_decision = true;
                    // If there's text after YES/NO on the same line, capture it
                    let rest = if upper.starts_with("YES") {
                        trimmed.get(3..).unwrap_or("").trim_start_matches(['.', ',', ':', '-', ' '])
                    } else {
                        trimmed.get(2..).unwrap_or("").trim_start_matches(['.', ',', ':', '-', ' '])
                    };
                    if !rest.is_empty() {
                        reasoning_lines.push(rest.to_string());
                    }
                }
            } else if !trimmed.is_empty() {
                reasoning_lines.push(trimmed.to_string());
            }
        }
        let reasoning = if reasoning_lines.is_empty() {
            if should_pay { "Approved".into() } else { "Rejected".into() }
        } else {
            reasoning_lines.join(" ")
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
