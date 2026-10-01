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

## Amendment (ATL-7.7, 2026-10-01)

- `build::code` is the lexer: line, block (nested) and doc comments go, each run of whitespace
  outside a string or a character literal becomes one space, and a string's (raw, byte, escaped) and
  a literal's text is kept byte for byte. A comment or a string that never ends fails the build.
- Of a whole-hashed crate's Cargo.toml (atlas-probe, atlas-image) only what can change a
  measurement is hashed (`build::manifest`): `[package] edition` and `[dependencies]`, a
  `workspace = true` entry read from the workspace's Cargo.toml, written with sorted keys.
  `[dev-dependencies]` and comments are not; a table it does not know (`[features]`, `[target]`,
  `[build-dependencies]`) is refused, so a new kind of input cannot go unhashed.
- tests/measuring_sources.rs holds it: a comment-only edit and a reindent keep the digest, a code
  edit and an edit inside a string that looks like a comment move it; a dev-dependency or a comment
  added to atlas-probe's Cargo.toml keeps it, a normal dependency or an edition moves it, `[features]`
  is refused.
- Confirmed at the switch: the ps4-abi references prefixed in the hashed files' comments (ATL-7.7,
  as ATL-7.6 did elsewhere) left the digest where the switch put it.
