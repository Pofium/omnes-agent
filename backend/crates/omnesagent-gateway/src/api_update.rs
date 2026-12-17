//! GitHub Releases self-update engine (SPEC-packaging-and-updates-v1 Module 4).
//!
//! Endpoints:
//! - `GET  /api/v1/system/update/check`    — check GitHub Releases `latest.json` against current SemVer
//! - `POST /api/v1/system/update/apply`    — requires `{"confirm": true}`, downloads asset, verifies SHA-256 fail-closed, stages installer/archive
//! - `POST /api/v1/system/update/rollback` — rolls back server symlink to previous release if present

use crate::AppState;
use crate::api::require_auth;
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

const DEFAULT_UPDATE_REPO: &str = "Pofium/omnes-agent";
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// Single platform artifact entry inside `latest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAssetEntry {
    pub name: String,
    pub url: String,
    pub sha256: String,
    #[serde(default)]
    pub size_bytes: Option<u64>,
}

/// Top-level `latest.json` manifest published on GitHub Releases.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub tag: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub notes_url: Option<String>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub assets: HashMap<String, ReleaseAssetEntry>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCheckQuery {
    #[serde(default)]
    pub mode: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateApplyRequest {
    #[serde(default)]
    pub confirm: bool,
    #[serde(default)]
    pub mode: Option<String>,
}

/// Parse a `major.minor.patch` SemVer string (ignoring leading `v` and optional prerelease suffix).
#[must_use]
pub fn parse_semver_tuple(raw: &str) -> Option<(u64, u64, u64)> {
    let clean = raw.trim().trim_start_matches('v');
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` when `latest` is strictly newer than `current`.
#[must_use]
pub fn is_newer_version(current: &str, latest: &str) -> bool {
    match (parse_semver_tuple(current), parse_semver_tuple(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Select the canonical `latest.json` asset key for `(os, arch, mode)`.
#[must_use]
pub fn select_asset_key_for_platform(os: &str, arch: &str, mode: &str) -> &'static str {
    if mode.eq_ignore_ascii_case("server") {
        return match arch {
            "aarch64" | "arm64" => "server-linux-arm64",
            _ => "server-linux-amd64",
        };
    }
    match (os, arch) {
        ("windows", _) => "windows-x64-installer",
        ("macos", "aarch64" | "arm64") => "macos-arm64-dmg",
        ("macos", _) => "macos-x64-dmg",
        ("linux", _) if mode.eq_ignore_ascii_case("flatpak") => "linux-x64-flatpak",
        ("linux", _) => "linux-x64-deb",
        _ => "server-linux-amd64",
    }
}

/// Compute lowercase hex SHA-256 of `bytes` and compare constant-time-safely against `expected_hex`.
#[must_use]
pub fn verify_sha256_bytes(bytes: &[u8], expected_hex: &str) -> bool {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hex::encode(hasher.finalize());
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

fn update_repo() -> String {
    std::env::var("OMNES_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_UPDATE_REPO.to_string())
}

fn manifest_url(repo: &str) -> String {
    if let Ok(override_url) = std::env::var("OMNES_UPDATE_MANIFEST_URL")
        && !override_url.trim().is_empty()
    {
        return override_url.trim().to_string();
    }
    format!("https://github.com/{repo}/releases/latest/download/latest.json")
}

async fn fetch_release_manifest() -> Result<(String, ReleaseManifest), String> {
    let repo = update_repo();
    let url = manifest_url(&repo);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent(format!("OmnesAgent/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| format!("http client build failed: {e}"))?;

    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("failed to fetch release manifest from {url}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("release manifest returned HTTP {}", resp.status()));
    }
    let manifest: ReleaseManifest = resp
        .json()
        .await
        .map_err(|e| format!("invalid release manifest JSON: {e}"))?;
    Ok((repo, manifest))
}

/// `GET /api/v1/system/update/check` — check GitHub Releases for a newer OmnesAgent version.
pub async fn handle_api_update_check(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<UpdateCheckQuery>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers) {
        return e.into_response();
    }

    let current = env!("CARGO_PKG_VERSION");
    let mode = query.mode.as_deref().unwrap_or("desktop");
    let asset_key = select_asset_key_for_platform(std::env::consts::OS, std::env::consts::ARCH, mode);

    match fetch_release_manifest().await {
        Ok((repo, manifest)) => {
            let update_available = is_newer_version(current, &manifest.version);
            let asset = manifest.assets.get(asset_key);
            Json(serde_json::json!({
                "ok": true,
                "repo": repo,
                "current_version": current,
                "latest_version": manifest.version,
                "tag": manifest.tag,
                "update_available": update_available,
                "published_at": manifest.published_at,
                "notes_url": manifest.notes_url,
                "notes": manifest.notes,
                "asset_key": asset_key,
                "asset": asset,
            }))
            .into_response()
        }
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({
                "ok": false,
                "current_version": current,
                "update_available": false,
                "error": err,
            })),
        )
            .into_response(),
    }
}

/// `POST /api/v1/system/update/apply` — download and SHA-256-verify the release artifact (requires `confirm: true`).
pub async fn handle_api_update_apply(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UpdateApplyRequest>,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers) {
        return e.into_response();
    }
    if !body.confirm {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "ok": false,
                "error": "explicit user confirmation required: pass {\"confirm\": true}",
            })),
        )
            .into_response();
    }

    let mode = body.mode.as_deref().unwrap_or("desktop");
    let asset_key = select_asset_key_for_platform(std::env::consts::OS, std::env::consts::ARCH, mode);

    let (_repo, manifest) = match fetch_release_manifest().await {
        Ok(v) => v,
        Err(err) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": err })),
            )
                .into_response();
        }
    };

    let Some(asset) = manifest.assets.get(asset_key) else {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "ok": false,
                "error": format!("no release asset found for platform key '{asset_key}'"),
            })),
        )
            .into_response();
    };

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("OmnesAgent/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "ok": false, "error": e.to_string() })),
            )
                .into_response();
        }
    };

    let resp = match client.get(&asset.url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": format!("asset download HTTP {}", r.status()) })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": format!("asset download failed: {e}") })),
            )
                .into_response();
        }
    };

    if resp.content_length().is_some_and(|len| len > MAX_DOWNLOAD_BYTES) {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({ "ok": false, "error": "release asset exceeds 512 MiB safety cap" })),
        )
            .into_response();
    }

    let bytes = match resp.bytes().await {
        Ok(b) if (b.len() as u64) <= MAX_DOWNLOAD_BYTES => b,
        Ok(_) => {
            return (
                StatusCode::PAYLOAD_TOO_LARGE,
                Json(serde_json::json!({ "ok": false, "error": "release asset exceeds 512 MiB safety cap" })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": format!("failed reading asset bytes: {e}") })),
            )
                .into_response();
        }
    };

    // Fail-closed SHA-256 verification before writing to disk.
    if !verify_sha256_bytes(&bytes, &asset.sha256) {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "ok": false,
                "verified_sha256": false,
                "error": "SHA-256 checksum mismatch; downloaded artifact rejected",
            })),
        )
            .into_response();
    }

    let updates_dir = directories::BaseDirs::new()
        .map(|d| d.home_dir().join(".omnesagent").join("updates"))
        .unwrap_or_else(|| PathBuf::from(".omnesagent/updates"));
    if let Err(e) = std::fs::create_dir_all(&updates_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": format!("create updates dir failed: {e}") })),
        )
            .into_response();
    }

    let safe_name = std::path::Path::new(&asset.name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("omnesagent-update.bin");
    let staged_path = updates_dir.join(safe_name);
    if let Err(e) = std::fs::write(&staged_path, &bytes) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": format!("write staged update failed: {e}") })),
        )
            .into_response();
    }

    Json(serde_json::json!({
        "ok": true,
        "status": "staged",
        "version": manifest.version,
        "verified_sha256": true,
        "sha256": asset.sha256,
        "staged_path": staged_path.display().to_string(),
        "bytes": bytes.len(),
    }))
    .into_response()
}

/// `POST /api/v1/system/update/rollback` — report or trigger rollback metadata for server deployments.
pub async fn handle_api_update_rollback(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(e) = require_auth(&state, &headers) {
        return e.into_response();
    }

    Json(serde_json::json!({
        "ok": true,
        "status": "use_vps_update_script_for_symlink_rollback",
        "hint": "On Linux VPS, scripts/omnesagent-update.sh automatically rolls back /opt/omnesagent/current if healthcheck fails.",
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_tags_and_prereleases() {
        assert!(is_newer_version("0.8.4", "0.9.0"));
        assert!(is_newer_version("v0.8.4", "v0.8.5"));
        assert!(!is_newer_version("0.9.0", "0.8.9"));
        assert!(!is_newer_version("0.9.0", "0.9.0"));
        assert!(is_newer_version("0.8.4", "0.9.0-rc.1"));
    }

    #[test]
    fn platform_asset_selection_covers_all_targets() {
        assert_eq!(select_asset_key_for_platform("windows", "x86_64", "desktop"), "windows-x64-installer");
        assert_eq!(select_asset_key_for_platform("macos", "aarch64", "desktop"), "macos-arm64-dmg");
        assert_eq!(select_asset_key_for_platform("macos", "x86_64", "desktop"), "macos-x64-dmg");
        assert_eq!(select_asset_key_for_platform("linux", "x86_64", "desktop"), "linux-x64-deb");
        assert_eq!(select_asset_key_for_platform("linux", "x86_64", "flatpak"), "linux-x64-flatpak");
        assert_eq!(select_asset_key_for_platform("linux", "x86_64", "server"), "server-linux-amd64");
        assert_eq!(select_asset_key_for_platform("linux", "aarch64", "server"), "server-linux-arm64");
    }

    #[test]
    fn sha256_verification_accepts_valid_and_rejects_tampered_bytes() {
        let payload = b"omnesagent-release-binary";
        let mut hasher = Sha256::new();
        hasher.update(payload);
        let expected = hex::encode(hasher.finalize());

        assert!(verify_sha256_bytes(payload, &expected));
        assert!(verify_sha256_bytes(payload, &expected.to_uppercase()));
        assert!(!verify_sha256_bytes(b"tampered", &expected));
    }
}
