//! Terminal WebSocket bridge for OmnesAgent Web ADE.
//! Provides bidirectional streaming for interactive shell sessions over WebSocket.

use super::AppState;
use axum::{
    extract::{
        Path, State, WebSocketUpgrade,
        ws::{Message, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

/// Shell integration events decoded from OSC 133 / OSC 633 escape sequences (R7 from rokartur/rscode).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OscShellEvent {
    PromptStart,
    CommandStart,
    CommandExecuted,
    CommandFinished { exit_code: Option<i32> },
}

/// Scan a terminal output chunk for OSC 133 / 633 shell-integration markers (BEL or ST terminated).
#[must_use]
pub fn scan_osc_shell_events(chunk: &str) -> Vec<OscShellEvent> {
    let mut events = Vec::new();
    let bytes = chunk.as_bytes();
    let mut i = 0;

    while i + 2 < bytes.len() {
        if bytes[i] == 0x1b && bytes[i + 1] == b']' {
            let start = i + 2;
            let mut end = start;
            let mut next_i = bytes.len();
            while end < bytes.len() {
                if bytes[end] == 0x07 {
                    next_i = end + 1;
                    break;
                }
                if bytes[end] == 0x1b && end + 1 < bytes.len() && bytes[end + 1] == b'\\' {
                    next_i = end + 2;
                    break;
                }
                end += 1;
            }

            if next_i <= bytes.len() && end > start {
                if let Ok(body) = std::str::from_utf8(&bytes[start..end]) {
                    let payload = body
                        .strip_prefix("133;")
                        .or_else(|| body.strip_prefix("633;"));
                    if let Some(p) = payload {
                        let mut parts = p.split(';');
                        match parts.next() {
                            Some("A") => events.push(OscShellEvent::PromptStart),
                            Some("B") => events.push(OscShellEvent::CommandStart),
                            Some("C") => events.push(OscShellEvent::CommandExecuted),
                            Some("D") => {
                                let exit_code = parts.next().and_then(|s| s.parse::<i32>().ok());
                                events.push(OscShellEvent::CommandFinished { exit_code });
                            }
                            _ => {}
                        }
                    }
                }
                i = next_i;
                continue;
            }
        }
        i += 1;
    }

    events
}

/// WS /ws/terminal/:id — terminal WebSocket connection.
pub async fn handle_ws_terminal(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> impl IntoResponse {
    // Auth check matching gateway pairing pattern
    if state.pairing.require_pairing() {
        let token = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|auth| auth.strip_prefix("Bearer "))
            .or_else(|| {
                headers
                    .get("sec-websocket-protocol")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|protos| {
                        protos
                            .split(',')
                            .map(|p| p.trim())
                            .find_map(|p| p.strip_prefix("bearer."))
                    })
            });

        let authorized = match token {
            Some(t) => state.pairing.is_authenticated(t),
            None => false,
        };

        if !authorized {
            return (
                StatusCode::UNAUTHORIZED,
                [("WWW-Authenticate", "Bearer")],
                "Unauthorized WebSocket request",
            )
                .into_response();
        }
    }

    ws.on_upgrade(move |socket| handle_terminal_socket(socket, id))
        .into_response()
}

async fn handle_terminal_socket(socket: WebSocket, session_id: String) {
    eprintln!("[ws_terminal] Terminal WebSocket connected: session_id={}", session_id);

    let (mut ws_sender, mut ws_receiver) = socket.split();
    let (tx, mut rx) = mpsc::channel::<String>(128);

    // Initial banner
    let welcome = serde_json::json!({
        "type": "stdout",
        "data": format!("OmnesAgent Gateway Terminal Session [{}]\r\n", session_id),
    });
    let _ = tx.send(welcome.to_string()).await;

    #[cfg(windows)]
    let mut cmd = Command::new("powershell.exe");
    #[cfg(windows)]
    cmd.arg("-NoLogo");

    #[cfg(not(windows))]
    let mut cmd = Command::new("/bin/sh");

    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            let err_msg = serde_json::json!({
                "type": "stdout",
                "data": format!("Failed to spawn shell: {}\r\n", e),
            });
            let _ = ws_sender.send(Message::Text(err_msg.to_string().into())).await;
            return;
        }
    };

    let mut stdin = child.stdin.take().expect("stdin piped");
    let stdout = child.stdout.take().expect("stdout piped");
    let stderr = child.stderr.take().expect("stderr piped");

    // Task 1: Pump messages from mpsc channel -> WebSocket
    let ws_pump_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_sender.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });

    // Task 2: Read stdout -> mpsc (with R7 OSC 133/633 shell integration scanning)
    let tx_stdout = tx.clone();
    let stdout_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            for ev in scan_osc_shell_events(&line) {
                let ev_msg = serde_json::json!({
                    "type": "shell_event",
                    "event": ev,
                });
                let _ = tx_stdout.send(ev_msg.to_string()).await;
            }
            let msg = serde_json::json!({
                "type": "stdout",
                "data": format!("{}\r\n", line),
            });
            if tx_stdout.send(msg.to_string()).await.is_err() {
                break;
            }
        }
    });

    // Task 3: Read stderr -> mpsc
    let tx_stderr = tx.clone();
    let stderr_task = tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let msg = serde_json::json!({
                "type": "stdout",
                "data": format!("{}\r\n", line),
            });
            if tx_stderr.send(msg.to_string()).await.is_err() {
                break;
            }
        }
    });

    // Main loop: Read WS messages -> write to stdin
    while let Some(Ok(msg)) = ws_receiver.next().await {
        match msg {
            Message::Text(text) => {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(cmd_data) = json.get("data").and_then(|d| d.as_str()) {
                        let _ = stdin.write_all(cmd_data.as_bytes()).await;
                        let _ = stdin.flush().await;
                    }
                } else {
                    let _ = stdin.write_all(text.as_bytes()).await;
                    let _ = stdin.flush().await;
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    let _ = child.kill().await;
    let exit_code = child.wait().await.ok().and_then(|s| s.code());
    // R7 (from rokartur/rscode): drain remaining stdout/stderr up to 200ms before sending Exit
    // so the exit notification never overtakes the final output chunk.
    let _ = tokio::time::timeout(Duration::from_millis(200), async {
        let _ = stdout_task.await;
        let _ = stderr_task.await;
    })
    .await;
    let exit_msg = serde_json::json!({
        "type": "exit",
        "code": exit_code,
    });
    let _ = tx.send(exit_msg.to_string()).await;
    drop(tx);
    let _ = tokio::time::timeout(Duration::from_millis(100), ws_pump_task).await;
    eprintln!("[ws_terminal] Terminal WebSocket closed: session_id={}", session_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc_scanner_parses_133_and_633_lifecycle_with_exit_code() {
        let stream = "\x1b]133;A\x07$ echo hi\x1b]133;B\x07\x1b]633;C\x07hi\x1b]633;D;0\x1b\\";
        let events = scan_osc_shell_events(stream);
        assert_eq!(
            events,
            vec![
                OscShellEvent::PromptStart,
                OscShellEvent::CommandStart,
                OscShellEvent::CommandExecuted,
                OscShellEvent::CommandFinished { exit_code: Some(0) },
            ]
        );
    }

    #[test]
    fn osc_scanner_handles_nonzero_exit_and_plain_text() {
        assert!(scan_osc_shell_events("plain terminal output").is_empty());
        let events = scan_osc_shell_events("\x1b]133;D;127\x07");
        assert_eq!(
            events,
            vec![OscShellEvent::CommandFinished {
                exit_code: Some(127)
            }]
        );
    }
}
