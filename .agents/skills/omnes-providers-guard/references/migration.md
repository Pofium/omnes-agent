# Provider Migration Reference

Migration spravka for the `omnesagent-providers` crate. Use it when a provider
moves off a legacy endpoint, model name, or SDK, or when the crate must track a
new upstream API surface.

## Current known drift

| Provider | Current code | Drift |
|---|---|---|
| Gemini | `backend/crates/omnesagent-providers/src/gemini.rs`, `BASE_URL = https://generativelanguage.googleapis.com/v1beta`, request path `{model}:generateContent` | Legacy REST surface. Target API, current model names, and SDK versions are owned by the `gemini-api-dev` guard skill. OAuth requests go to the Code Assist endpoint (`CLOUDCODE_PA_ENDPOINT`) with `:generateContent`. |

Do not invent endpoint or model names. Confirm every replacement against the
provider's hosted documentation before editing wire code.

## Migration checklist

1. Name the canonical source of truth for the fact (catalog entry, factory
   registration, or the provider module).
2. Fetch the provider's current documentation and record the exact endpoint,
   model identifiers, and SDK version being adopted.
3. Change the provider implementation behind the existing `ModelProvider`
   trait. Do not add a parallel interface or a second model registry.
4. Update `catalog.rs` and `pricing.rs` if the model set or costs changed.
5. Wrap non-retryable failures in `NonRetryableProviderError`.
6. Add a test at the provider boundary and run
   `cargo test -p omnesagent-providers`.
7. Update this file with the resolved migration and its date.

## Verification

- `cargo check -p omnesagent-providers` and `cargo test -p
  omnesagent-providers` pass.
- No legacy endpoint, model name, or SDK remains in the migrated provider.
- This reference lists the migration that was actually applied.
