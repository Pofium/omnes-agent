---
name: omnes-providers-guard
description: Use when editing, reviewing, or extending model-provider integration code in the OmnesAgent Rust backend, including the omnesagent-providers crate, its ModelProvider trait, provider dispatch and routing, auth resolution, streaming, pricing and catalog, and provider error semantics. Use before changing any provider implementation so the change honors the in-repo contract and is checked against current upstream documentation instead of training data.
---

# OMnes Providers Guard

## Overview

Guardrail skill for the `omnesagent-providers` crate and the `ModelProvider`
contract it implements. That crate is the single source of truth for
model-provider integration in the backend. This skill pins the in-repo contract
and forces a documentation check before provider code changes, so a provider
edit cannot silently drift from the current upstream API.

## When to Use

- Adding, editing, or reviewing a provider implementation under
  `backend/crates/omnesagent-providers`.
- Changing provider dispatch, routing, auth resolution, streaming, pricing, or
  catalog code.
- Migrating a provider off a legacy endpoint, model name, or SDK.
- Reviewing any change that touches an external model API (Gemini, OpenAI,
  Anthropic, and the rest).

## Common Rationalizations

- "I already know the current model names and endpoints" — training data is
  stale; fetch the provider's current documentation first.
- "This is just an internal refactor" — a provider edit changes wire behavior;
  treat it as an external-surface change.
- "The legacy REST path still works" — working is not current; the known legacy
  drift is tracked below.
- "One `unwrap()` here is fine" — provider responses are external input; return
  the error instead.

## Red Flags

- A new provider enum, model list, or pricing table that duplicates the
  canonical catalog instead of resolving from it.
- Endpoint, model, or SDK strings written from memory with no matching
  documentation check.
- A provider failure marked retryable when it cannot succeed on retry.
- `unwrap()` / `expect()` on provider responses in a production path.

## The In-Repo Contract

- The `ModelProvider` trait is defined in `omnesagent_api::model_provider` and
  re-exported by `omnesagent-providers::traits`. Implement the trait — never a
  parallel interface.
- Required async methods: `chat_with_system`, `chat_with_history`, `chat`,
  `chat_with_tools`. Optional: `warmup`, `list_models`,
  `list_models_with_pricing`, `simple_chat`.
- Capability and default accessors: `capabilities`, `capabilities_for_model`,
  `has_stable_request_identity`, `default_base_url`, `default_wire_api`,
  `default_temperature`, `default_max_tokens`.
- Wire types: `ChatMessage`, `ChatRequest`, `ChatResponse`,
  `ConversationMessage`, `StreamEvent`, `StreamError`, `TokenUsage`,
  `ToolsPayload`.
- Errors: return `anyhow::Result`; wrap non-retryable failures in
  `NonRetryableProviderError` (`backend/crates/omnesagent-providers/src/lib.rs`)
  so the shared retry policy stops fast.
- Wiring: providers are constructed in `factory.rs`, dispatched through
  `dispatch.rs` and `router.rs`, and their model and pricing surface lives in
  `catalog.rs` and `pricing.rs`. Resolve model facts from the catalog, never
  from a local copy.

## Known Drift

- `gemini.rs` still targets the legacy REST path (`BASE_URL =
  https://generativelanguage.googleapis.com/v1beta`, `{model}:generateContent`).
  The migration target and the current model and SDK names are owned by the
  `gemini-api-dev` guard skill; consult it instead of guessing.
- Gemini auth resolution order is explicit API key (`x-goog-api-key`), then
  Gemini CLI OAuth (`Authorization: Bearer`), then managed auth-profiles via
  `AuthService`. Keep that order when touching auth.

## Verification

- `cargo check -p omnesagent-providers` and `cargo test -p
  omnesagent-providers` pass after the change.
- The change implements `ModelProvider` rather than introducing a parallel
  interface.
- Every changed endpoint, model name, or SDK version is confirmed against
  current upstream documentation, not training data.
- `references/migration.md` was updated when a legacy path or model was
  migrated.
