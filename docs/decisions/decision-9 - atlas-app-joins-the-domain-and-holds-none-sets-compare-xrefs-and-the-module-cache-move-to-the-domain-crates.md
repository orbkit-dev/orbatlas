---
id: decision-9
title: >-
  atlas-app joins the domain and holds none: sets, compare, xrefs and the module
  cache move to the domain crates
date: '2026-09-30 21:25'
status: accepted
---
## Context

docs/architecture.md: atlas-app is the only crate that joins the domain crates. After ATL-5.10, atlas-app/src/domain/ holds domain logic: sets (a person's file format, like names/), compare (facts across versions), xrefs (its own cache) and module_cache (reads the store).

## Decision

sets moves to atlas-choices; compare to atlas-format's facts; xrefs and module_cache to atlas-measure or atlas-image, the store paths passed in. atlas-app keeps only the joining and the editing model.

## Alternatives

- Leave them in atlas-app: less churn, but the layer rule holds only by name.

## Consequences

- Fences may change for the modules' new homes; each change is recorded here as an amendment.
- Reversed if a module turns out to need the session's state; then it belongs to atlas-app and says so.
