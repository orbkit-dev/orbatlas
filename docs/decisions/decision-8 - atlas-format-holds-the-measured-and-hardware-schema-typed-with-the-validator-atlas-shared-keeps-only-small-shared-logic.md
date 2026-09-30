---
id: decision-8
title: >-
  atlas-format holds the measured/ and hardware schema, typed, with the
  validator; atlas-shared keeps only small shared logic
date: '2026-09-30 21:25'
status: accepted
---
## Context

atlas-shared (decision-3) grew past its own reversing condition: it holds serde_json, measured/'s conventions, run manifests, the firmware table and the roots. measured/ records and hardware facts travel as serde_json::Value through ~470 function signatures.

## Decision

A crate atlas-format holds the measured/ and hardware schema as typed read models (a function record, floors and ceilings with their bases kept apart, layouts, gates, callers, runs), the validator (moved from atlas-measure) and the conventions now in atlas-shared::measured. Readers are typed first; the writer keeps producing byte-identical output (struct → Value → string with sorted keys) until a later decision. atlas-shared keeps the small shared logic (nid, sha256, type sizes, ioccom).

## Alternatives

- Keep Value everywhere: no work, and every reader keeps parsing by hand.
- Put the types in atlas-shared: one crate fewer, but atlas-shared becomes the format crate under another name.

## Consequences

- Fences change: atlas-format is below measure, choices, generate, decomp and app; above none of ours but atlas-shared.
- Touches hashed modules: done inside the one digest batch (ATL-7.7).
- Reversed if the typed models cannot represent measured/ without loss; the parity tests show it.
