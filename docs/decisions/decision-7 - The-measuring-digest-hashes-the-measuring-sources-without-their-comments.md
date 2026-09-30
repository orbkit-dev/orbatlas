---
id: decision-7
title: The measuring digest hashes the measuring sources without their comments
date: '2026-09-30 21:25'
status: accepted
---
## Context

Every edit of a measuring source moves the measuring digest, comments included (atlas-measure/build.rs hashes whole files), so a doc-only cleanup forces a full regeneration of measured/. The review of 2026-09-30 found ~2000 stale ps4-abi references in comments, many in hashed files.

## Decision

build.rs hashes each measuring source with its comments (line and block, outside strings) stripped and whitespace runs collapsed, plus the pinned dependency versions and the rustc version, as now. A test holds that a comment-only edit keeps the digest and a code edit moves it, each with its control.

## Alternatives

- Keep whole-file hashing: the strictest, but every comment fix costs a regeneration.
- Hash the compiled crate: stable across comments, but depends on build flags and is opaque.

## Consequences

- The digest changes once, at the switch; measured/ is regenerated once (only tools[].revision changes).
- Reversed if a change hidden in a comment ever changes behaviour (e.g. a doc-test or a macro reading comments), which would show as outputs changing under an unchanged digest.
