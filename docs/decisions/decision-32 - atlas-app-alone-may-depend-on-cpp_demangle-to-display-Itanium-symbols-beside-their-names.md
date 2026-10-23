---
id: decision-32
title: >-
  atlas-app alone may depend on cpp_demangle to display Itanium symbols beside
  their names
date: '2026-10-23 09:56'
status: accepted
---
## Context

ATL-82 asks for an Itanium C++ symbol's readable spelling beside its unchanged name.
The owner accepted cpp_demangle as atlas-app's direct dependency alone on 2026-10-23,
before implementation.

## Decision

Allow cpp_demangle 0.5.1 (MIT OR Apache-2.0) as a direct dependency of atlas-app only.
Pin it in the workspace Cargo.toml and fence it in both xtask's FENCES and deny.toml's
wrappers. atlas-app computes an optional demangled string; atlas-api carries it,
atlas-fake replays it, and atlas-ui displays it and searches the answered list.

## Consequences

C and assembly retain the symbol. Failed demangling adds no text. The UI never
parses mangled names and acquires no demangler dependency. No stored data schema changes.
deny.toml currently checks bans only and sets no licence restrictions; the crate's
MIT OR Apache-2.0 licence adds no exception.
