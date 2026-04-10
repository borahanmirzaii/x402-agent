# Stellar Hacks: Submission Checklist

> Deadline: April 13, 2026 (4 days from now)
> Platform: DoraHacks
> Prize: ~$10K XLM (1st $5K, 2nd $2K, 3rd $1.25K)

---

## Pre-Submission Requirements

- [ ] Public GitHub repo
  - Link: Create at https://github.com/new
  - Must be public before submission

- [ ] Demo video (2-3 minutes)
  - Upload to YouTube or Loom
  - Must show real Stellar testnet transactions
  - Must show the full x402 flow: discover -> pay -> receive

- [ ] DoraHacks account + submission
  - Register: https://dorahacks.io
  - Hackathon page: https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp
  - Submit before Apr 13

---

## Day 1 (Apr 9): Foundation

### Stellar Testnet Setup

- [ ] Generate Stellar testnet keypair
  - Tool: https://laboratory.stellar.org/
  - Save secret key (S...) and public key (G...)

- [ ] Fund testnet account with Friendbot
  - URL: `https://friendbot.stellar.org/?addr=YOUR_G_ADDRESS`
  - Gives 10,000 XLM on testnet

- [ ] Verify account on explorer
  - Check: https://stellar.expert/explorer/testnet/account/YOUR_G_ADDRESS

- [ ] Test the existing `stellar_hacks` example against mock server
  ```bash
  cd x402-agent
  cargo run --example stellar_hacks
  ```

### Build x402-Gated Server

- [ ] Create an axum server with 2-3 paid endpoints
  - `/weather` -- mock weather data
  - `/crypto-prices` -- mock crypto price feed
  - `/news` -- mock news headlines
  - Each returns 402 with Stellar payment requirements

- [ ] Server uses `stellar:testnet` network in payment requirements
  - Asset: `CBIELTK6YBZJU5UP2WWQEZTMKZVPXRXWCHOVFBF3GFJ67ZVEF2CTALI` (USDC SAC testnet)
  - Facilitator: https://channels.openzeppelin.com/x402/testnet

- [ ] Deploy server to a public URL
  - Options: fly.io, railway.app, render.com
  - fly.io quickstart: https://fly.io/docs/rust/
  - Must be reachable from the internet for demo

---

## Day 2 (Apr 10): Agent Brain

### Claude API Integration

- [ ] Get Claude API key
  - Dashboard: https://console.anthropic.com/
  - Docs: https://docs.anthropic.com/en/api/getting-started

- [ ] Implement agent decision loop
  - Agent probes multiple endpoints
  - Claude evaluates: "Is this data worth $0.01?"
  - Agent pays only if Claude says yes
  - Agent aggregates results

- [ ] Wire up the full flow
  ```
  Agent starts
    -> probes endpoint 1 (gets 402 + requirements)
    -> asks Claude: "Should I pay $X for weather data?"
    -> Claude: "Yes, relevant to task"
    -> pays via x402 on Stellar testnet
    -> receives data
    -> probes endpoint 2...
    -> aggregates all paid data into summary
  ```

### Test Against Real Facilitator

- [ ] Test against OpenZeppelin Stellar facilitator
  - Endpoint: https://channels.openzeppelin.com/x402/testnet
  - POST /verify with your signed payload
  - POST /settle to broadcast

- [ ] Verify transaction on Stellar explorer
  - https://stellar.expert/explorer/testnet/tx/TX_HASH

---

## Day 3 (Apr 11): Polish

### Code Quality

- [ ] Clean up repo structure
- [ ] Write clear README with:
  - What it does (1 paragraph)
  - Architecture diagram (ASCII art is fine)
  - How to run it
  - Demo video link
  - Testnet transaction links

- [ ] Add error handling for:
  - Facilitator unreachable
  - Insufficient testnet funds
  - Invalid payment requirements

- [ ] Run `cargo test` -- all tests pass
- [ ] Run `cargo clippy` -- no warnings

### End-to-End Testing

- [ ] Run full flow 3+ times successfully
- [ ] Save testnet transaction hashes for demo
- [ ] Screenshot Stellar Explorer showing successful payments

---

## Day 4 (Apr 12): Submit

### Demo Video

- [ ] Record 2-3 min terminal demo
  - Tool: asciinema (https://asciinema.org/) or screen recording
  - Show: agent startup -> probe -> Claude reasoning -> payment -> data received
  - Show: Stellar Explorer with real tx hashes
  - Mention: "Built in Rust -- first Rust x402 client with native Stellar support"

- [ ] Upload video (YouTube unlisted or Loom)

### Submission

- [ ] Push all code to public GitHub repo
- [ ] Submit on DoraHacks before Apr 13
  - Include: GitHub link, demo video link, description
  - Hackathon: https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp

---

## Key Links

| Resource | URL |
|----------|-----|
| DoraHacks hackathon | https://dorahacks.io/hackathon/stellar-agents-x402-stripe-mpp |
| Stellar Laboratory | https://laboratory.stellar.org/ |
| Stellar Friendbot | https://friendbot.stellar.org/ |
| Stellar Explorer (testnet) | https://stellar.expert/explorer/testnet |
| OpenZeppelin facilitator (testnet) | https://channels.openzeppelin.com/x402/testnet |
| x402 protocol docs | https://docs.x402.org |
| x402 GitHub | https://github.com/coinbase/x402 |
| Stellar x402 blog | https://stellar.org/blog/foundation-news/x402-on-stellar |
| Claude API | https://docs.anthropic.com/en/api/getting-started |
| fly.io Rust deploy | https://fly.io/docs/rust/ |
