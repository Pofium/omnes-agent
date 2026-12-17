//! `omnesagent-test-mcp` — Rust MCP stdio driver & E2E smoke runner for OmnesAgent.

mod bridge_client;
mod mcp;
mod pixeldiff;

use anyhow::Result;
use bridge_client::TestBridgeClient;

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--smoke") {
        let port = std::env::var("OMNES_TEST_BRIDGE_PORT")
            .ok()
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(42699);
        let token = std::env::var("OMNES_TEST_BRIDGE_TOKEN").unwrap_or_default();
        let client = TestBridgeClient::new(port, token)?;
        let health = client.health().await?;
        println!("health: {}", serde_json::to_string_pretty(&health)?);
        let errors = client.errors().await?;
        println!("errors: {}", serde_json::to_string_pretty(&errors)?);
        return Ok(());
    }

    // Default mode: MCP JSON-RPC 2.0 over stdio (--mcp).
    mcp::run_mcp_stdio().await
}
