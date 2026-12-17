//! Typed HTTP client for Flutter Desktop `OmnesTestBridge` and popup geometry assertions.

use anyhow::{Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;

/// Screen-space bounding box reported by `OmnesTestBridge` (`GET /widgets`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetNode {
    #[serde(default)]
    pub key: Option<String>,
    pub r#type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
}

/// Geometry check result verifying a popup sits cleanly near its anchor button (DESIGN_SYSTEM.md §4.2).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PopupAnchorCheck {
    pub overlaps: bool,
    pub vertical_gap_px: f64,
    pub within_spec: bool,
}

/// Verify popup rectangle sits 2..12px above or below trigger rectangle without overlapping.
#[must_use]
pub fn check_popup_anchoring(trigger: &WidgetNode, popup: &WidgetNode) -> PopupAnchorCheck {
    let t_bottom = trigger.y + trigger.height;
    let p_bottom = popup.y + popup.height;
    let t_right = trigger.x + trigger.width;
    let p_right = popup.x + popup.width;

    let x_overlap = trigger.x < p_right && popup.x < t_right;
    let y_overlap = trigger.y < p_bottom && popup.y < t_bottom;
    let overlaps = x_overlap && y_overlap;

    let gap = if p_bottom <= trigger.y {
        trigger.y - p_bottom
    } else if popup.y >= t_bottom {
        popup.y - t_bottom
    } else {
        0.0
    };

    PopupAnchorCheck {
        overlaps,
        vertical_gap_px: gap,
        within_spec: !overlaps && (2.0..=12.0).contains(&gap),
    }
}

/// Loopback HTTP client communicating with `OmnesTestBridge`.
#[derive(Clone)]
pub struct TestBridgeClient {
    base_url: String,
    token: String,
    http: Client,
}

impl TestBridgeClient {
    /// Construct a client targeting `http://127.0.0.1:<port>`.
    pub fn new(port: u16, token: impl Into<String>) -> Result<Self> {
        let http = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .context("build reqwest client for OmnesTestBridge")?;
        Ok(Self {
            base_url: format!("http://127.0.0.1:{port}"),
            token: token.into(),
            http,
        })
    }

    fn apply_auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.token.is_empty() {
            req
        } else {
            req.header("x-omnes-test-token", &self.token)
        }
    }

    pub async fn health(&self) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.get(format!("{}/health", self.base_url)))
            .send()
            .await
            .context("GET /health")?;
        Ok(resp.json().await?)
    }

    pub async fn errors(&self) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.get(format!("{}/errors", self.base_url)))
            .send()
            .await
            .context("GET /errors")?;
        Ok(resp.json().await?)
    }

    pub async fn widgets(&self, key: Option<&str>) -> Result<Value> {
        let mut url = format!("{}/widgets", self.base_url);
        if let Some(k) = key {
            url.push_str("?key=");
            url.push_str(k);
        }
        let resp = self.apply_auth(self.http.get(url)).send().await.context("GET /widgets")?;
        Ok(resp.json().await?)
    }

    pub async fn tap(&self, key: Option<&str>, text: Option<&str>) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.post(format!("{}/tap", self.base_url)))
            .json(&json!({ "key": key, "text": text }))
            .send()
            .await
            .context("POST /tap")?;
        Ok(resp.json().await?)
    }

    pub async fn type_text(&self, key: Option<&str>, text: &str) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.post(format!("{}/type", self.base_url)))
            .json(&json!({ "key": key, "text": text }))
            .send()
            .await
            .context("POST /type")?;
        Ok(resp.json().await?)
    }

    pub async fn set_theme(&self, mode: &str) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.post(format!("{}/set_theme", self.base_url)))
            .json(&json!({ "mode": mode }))
            .send()
            .await
            .context("POST /set_theme")?;
        Ok(resp.json().await?)
    }

    pub async fn screenshot(&self, output_path: Option<&str>) -> Result<Value> {
        let resp = self
            .apply_auth(self.http.post(format!("{}/screenshot", self.base_url)))
            .json(&json!({ "output_path": output_path }))
            .send()
            .await
            .context("POST /screenshot")?;
        Ok(resp.json().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_anchor_check_accepts_6px_gap_and_rejects_overlap_or_far_gap() {
        let btn = WidgetNode {
            key: Some("omnes.composer.thought_btn".into()),
            r#type: "InkWell".into(),
            x: 400.0,
            y: 780.0,
            width: 80.0,
            height: 28.0,
            text: None,
            color: None,
        };
        let good_popup = WidgetNode {
            key: None,
            r#type: "Popup".into(),
            x: 400.0,
            y: 662.0,
            width: 160.0,
            height: 112.0,
            text: None,
            color: None,
        };
        assert!(check_popup_anchoring(&btn, &good_popup).within_spec);

        let far_popup = WidgetNode {
            y: 620.0,
            ..good_popup.clone()
        };
        assert!(!check_popup_anchoring(&btn, &far_popup).within_spec);

        let overlapping_popup = WidgetNode {
            y: 700.0,
            ..good_popup
        };
        assert!(check_popup_anchoring(&btn, &overlapping_popup).overlaps);
    }
}
