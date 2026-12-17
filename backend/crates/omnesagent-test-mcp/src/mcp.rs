//! Stdio JSON-RPC 2.0 MCP server exposing OmnesAgent E2E control & inspection tools.

use crate::bridge_client::{TestBridgeClient, WidgetNode};
use crate::pixeldiff::{contrast_ratio, diff_png_bytes};
use anyhow::{Context, Result};
use base64::Engine;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{Duration, sleep};

/// Live E2E session state managed by the MCP server.
pub struct E2eSession {
    pub bridge_port: u16,
    pub gateway_port: u16,
    pub token: String,
    pub gateway_child: Option<Child>,
    pub app_child: Option<Child>,
    pub sandbox_dir: Option<PathBuf>,
}

impl E2eSession {
    fn new() -> Self {
        Self {
            bridge_port: 42699,
            gateway_port: 42619,
            token: String::new(),
            gateway_child: None,
            app_child: None,
            sandbox_dir: None,
        }
    }

    /// Terminate spawned child processes and clean up temporary sandbox directory.
    pub async fn shutdown(&mut self) {
        if let Some(mut app) = self.app_child.take() {
            let _ = app.kill().await;
        }
        if let Some(mut gw) = self.gateway_child.take() {
            let _ = gw.kill().await;
        }
        if let Some(dir) = self.sandbox_dir.take() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// Return the MCP tool catalog exposed by `omnesagent-test-mcp`.
#[must_use]
pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "omnes_e2e_launch",
            "description": "Launch isolated sandbox OmnesAgent gateway and Flutter Desktop/Web client with OmnesTestBridge enabled.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "target": { "type": "string", "enum": ["desktop", "web"], "default": "desktop" },
                    "bridge_port": { "type": "integer", "default": 42699 },
                    "gateway_port": { "type": "integer", "default": 42619 },
                    "desktop_exe": { "type": "string", "description": "Optional path to prebuilt omnes_desktop.exe" },
                    "gateway_exe": { "type": "string", "description": "Optional path to prebuilt omnesagent.exe" },
                    "attach_only": { "type": "boolean", "default": false, "description": "Attach to an already running OmnesTestBridge instead of spawning processes" }
                }
            }
        },
        {
            "name": "omnes_e2e_tap",
            "description": "Tap a widget by OmnesTestKeys key or exact visible text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "text": { "type": "string" }
                }
            }
        },
        {
            "name": "omnes_e2e_type",
            "description": "Type text into an EditableText/TextField widget.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["text"]
            }
        },
        {
            "name": "omnes_e2e_set_theme",
            "description": "Switch active UI theme between light and dark.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "mode": { "type": "string", "enum": ["light", "dark"] }
                },
                "required": ["mode"]
            }
        },
        {
            "name": "omnes_e2e_inspect",
            "description": "Inspect visible keyed widgets, bounding rects (debug_bounds), and text colors.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "key": { "type": "string" }
                }
            }
        },
        {
            "name": "omnes_e2e_screenshot",
            "description": "Capture a PNG screenshot of the app and optionally run pixeldiff against a baseline PNG.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "output_path": { "type": "string" },
                    "baseline_path": { "type": "string" },
                    "max_channel_delta": { "type": "integer", "default": 2 }
                }
            }
        },
        {
            "name": "omnes_e2e_check_ui_health",
            "description": "Check zero Flutter runtime errors and verify WCAG AA contrast for visible text widgets.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "min_contrast": { "type": "number", "default": 3.0 }
                }
            }
        },
        {
            "name": "omnes_e2e_shutdown",
            "description": "Terminate spawned OmnesAgent E2E processes and clean up temporary sandbox state.",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

async fn handle_tool_call(
    name: &str,
    args: &Value,
    session: &Arc<Mutex<E2eSession>>,
) -> Result<Value> {
    match name {
        "omnes_e2e_launch" => {
            let bridge_port = args
                .get("bridge_port")
                .and_then(Value::as_u64)
                .unwrap_or(42699) as u16;
            let gateway_port = args
                .get("gateway_port")
                .and_then(Value::as_u64)
                .unwrap_or(42619) as u16;
            let attach_only = args
                .get("attach_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let mut guard = session.lock().await;
            guard.bridge_port = bridge_port;
            guard.gateway_port = gateway_port;

            if !attach_only {
                let sandbox = std::env::temp_dir()
                    .join(format!("omnes_e2e_{}", std::process::id()));
                std::fs::create_dir_all(&sandbox)?;
                guard.sandbox_dir = Some(sandbox.clone());

                if let Some(gw_exe) = args.get("gateway_exe").and_then(Value::as_str) {
                    let child = Command::new(gw_exe)
                        .args(["gateway", "--port", &gateway_port.to_string()])
                        .env("OMNES_E2E_SANDBOX", "1")
                        .env("OMNES_DATA_DIR", &sandbox)
                        .spawn()
                        .with_context(|| format!("spawn gateway {gw_exe}"))?;
                    guard.gateway_child = Some(child);
                }

                if let Some(app_exe) = args.get("desktop_exe").and_then(Value::as_str) {
                    let child = Command::new(app_exe)
                        .env("OMNES_TEST_BRIDGE_PORT", bridge_port.to_string())
                        .env("OMNES_GATEWAY_URL", format!("http://127.0.0.1:{gateway_port}"))
                        .spawn()
                        .with_context(|| format!("spawn desktop app {app_exe}"))?;
                    guard.app_child = Some(child);
                }
            }

            let client = TestBridgeClient::new(bridge_port, &guard.token)?;
            drop(guard);

            // Wait briefly for OmnesTestBridge /health when launching or attaching.
            let mut last_err = String::new();
            for _ in 0..20 {
                match client.health().await {
                    Ok(health) => {
                        return Ok(json!({
                            "ok": true,
                            "bridge_port": bridge_port,
                            "gateway_port": gateway_port,
                            "health": health,
                        }));
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        sleep(Duration::from_millis(250)).await;
                    }
                }
            }
            Ok(json!({
                "ok": false,
                "bridge_port": bridge_port,
                "error": format!("bridge did not become ready: {last_err}")
            }))
        }
        "omnes_e2e_tap" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            client
                .tap(
                    args.get("key").and_then(Value::as_str),
                    args.get("text").and_then(Value::as_str),
                )
                .await
        }
        "omnes_e2e_type" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            let text = args.get("text").and_then(Value::as_str).unwrap_or("");
            client
                .type_text(args.get("key").and_then(Value::as_str), text)
                .await
        }
        "omnes_e2e_set_theme" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            let mode = args.get("mode").and_then(Value::as_str).unwrap_or("light");
            client.set_theme(mode).await
        }
        "omnes_e2e_inspect" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            client.widgets(args.get("key").and_then(Value::as_str)).await
        }
        "omnes_e2e_screenshot" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            let out_path = args.get("output_path").and_then(Value::as_str);
            let mut resp = client.screenshot(out_path).await?;

            if let Some(baseline) = args.get("baseline_path").and_then(Value::as_str) {
                let delta = args
                    .get("max_channel_delta")
                    .and_then(Value::as_u64)
                    .unwrap_or(2) as u8;
                let current_bytes = if let Some(p) = out_path {
                    std::fs::read(p)?
                } else if let Some(b64) = resp.get("png_base64").and_then(Value::as_str) {
                    base64::engine::general_purpose::STANDARD.decode(b64)?
                } else {
                    anyhow::bail!("screenshot response contained neither path nor png_base64");
                };
                let baseline_bytes = std::fs::read(baseline)
                    .with_context(|| format!("read baseline PNG {baseline}"))?;
                let diff = diff_png_bytes(&baseline_bytes, &current_bytes, delta)?;
                if let Some(obj) = resp.as_object_mut() {
                    obj.insert("pixeldiff".to_string(), serde_json::to_value(diff)?);
                }
            }
            Ok(resp)
        }
        "omnes_e2e_check_ui_health" => {
            let guard = session.lock().await;
            let client = TestBridgeClient::new(guard.bridge_port, &guard.token)?;
            drop(guard);
            let min_contrast = args
                .get("min_contrast")
                .and_then(Value::as_f64)
                .unwrap_or(3.0);
            let errors = client.errors().await?;
            let widgets_resp = client.widgets(None).await?;
            let theme = widgets_resp
                .get("theme")
                .and_then(Value::as_str)
                .unwrap_or("dark");
            let bg_hex = if theme == "light" { "#FFFFFFFF" } else { "#FF111827" };

            let mut low_contrast = Vec::new();
            if let Some(list) = widgets_resp.get("widgets").and_then(Value::as_array) {
                for item in list {
                    if let Ok(node) = serde_json::from_value::<WidgetNode>(item.clone())
                        && let (Some(text), Some(color)) = (node.text, node.color)
                        && let Some(ratio) = contrast_ratio(&color, bg_hex)
                        && ratio < min_contrast
                    {
                        low_contrast.push(json!({
                            "text": text,
                            "color": color,
                            "bg": bg_hex,
                            "ratio": (ratio * 100.0).round() / 100.0,
                        }));
                    }
                }
            }

            let error_count = errors
                .get("errors")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);

            Ok(json!({
                "ok": error_count == 0 && low_contrast.is_empty(),
                "theme": theme,
                "error_count": error_count,
                "errors": errors.get("errors").cloned().unwrap_or(json!([])),
                "low_contrast_count": low_contrast.len(),
                "low_contrast": low_contrast,
            }))
        }
        "omnes_e2e_shutdown" => {
            let mut guard = session.lock().await;
            guard.shutdown().await;
            Ok(json!({ "ok": true }))
        }
        other => anyhow::bail!("unknown MCP tool: {other}"),
    }
}

/// Run the JSON-RPC 2.0 MCP server loop over stdin/stdout.
pub async fn run_mcp_stdio() -> Result<()> {
    let session = Arc::new(Mutex::new(E2eSession::new()));
    let stdin = BufReader::new(tokio::io::stdin());
    let mut stdout = tokio::io::stdout();
    let mut lines = stdin.lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("parse error: {e}") }
                });
                stdout.write_all(err_resp.to_string().as_bytes()).await?;
                stdout.write_all(b"\n").await?;
                stdout.flush().await?;
                continue;
            }
        };

        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");

        // Notifications have no id and expect no reply.
        if req.get("id").is_none() {
            continue;
        }

        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": {
                        "name": "omnesagent-test-mcp",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": tool_definitions() }
            }),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or(json!({}));
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let tool_args = params.get("arguments").cloned().unwrap_or(json!({}));
                match handle_tool_call(tool_name, &tool_args, &session).await {
                    Ok(val) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val)? }]
                        }
                    }),
                    Err(e) => json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "isError": true,
                            "content": [{ "type": "text", "text": format!("error: {e}") }]
                        }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("method not found: {method}") }
            }),
        };

        stdout.write_all(response.to_string().as_bytes()).await?;
        stdout.write_all(b"\n").await?;
        stdout.flush().await?;
    }

    session.lock().await.shutdown().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_catalog_lists_all_core_e2e_tools() {
        let defs = tool_definitions();
        let names: Vec<&str> = defs
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.get("name").and_then(Value::as_str))
            .collect();
        for required in [
            "omnes_e2e_launch",
            "omnes_e2e_tap",
            "omnes_e2e_type",
            "omnes_e2e_set_theme",
            "omnes_e2e_inspect",
            "omnes_e2e_screenshot",
            "omnes_e2e_check_ui_health",
            "omnes_e2e_shutdown",
        ] {
            assert!(names.contains(&required), "missing MCP tool {required}");
        }
    }
}
