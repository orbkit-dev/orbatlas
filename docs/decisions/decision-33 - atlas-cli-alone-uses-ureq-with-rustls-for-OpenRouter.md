---
id: decision-33
title: atlas-cli alone uses blocking ureq with rustls for OpenRouter
date: '2026-12-03'
status: accepted
---

## Context

atl-107.8 sends one function's assembled context to a hosted model. The owner
allowed hosted models on 2026-12-02 and selected OpenRouter and blocking ureq
with rustls on 2026-12-03. No benchmark is required.

## Decision

Allow ureq 3.3.0 (MIT OR Apache-2.0) directly in atlas-cli alone, with default
features disabled and rustls and JSON enabled. Its webpki-roots Mozilla CA data
uses CDLA-Permissive-2.0; allow that transitive data license in deny.toml. Fence the dependency together in
xtask/src/deps.rs's FENCES and deny.toml's wrappers. The CLI uses OpenRouter's
OpenAI-compatible chat completions endpoint. OPENROUTER_API_KEY is read from the
environment into memory only; it is never read from or written to a file or log.

The transport is behind a trait; tests substitute a fake and never call a
network. Dry-run reads the project with persistent caches disabled, parses a
typed answer, reports token and cache-read counts, and writes no project data.

## Consequences

No domain crate, application crate or desktop acquires HTTP transport. TLS uses
rustls; no async runtime is needed. Provider failures are reported without their
body or request headers, so credentials cannot be reflected into diagnostics.
Mapping the answer through submit_function awaits atl-107.1 and atl-107.4.

References: [ureq](https://docs.rs/ureq/3.3.0/ureq/),
[OpenRouter cache usage](https://openrouter.ai/docs/guides/best-practices/prompt-caching).
