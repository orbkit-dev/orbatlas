---
id: decision-6
title: 'xtask may depend on atlas-app: the recorder asks it over tiny.c'
date: '2026-09-30 21:30'
status: accepted
---
## Context

atlas-fake's committed recording (crates/atlas-fake/recordings/tiny.json) was translated from
ps4-abi's serve fixtures (`cargo xtask record-tiny`). With the Atlas trait implemented by atlas-app
(ATL-5.10b), the recording is made from atlas-app itself, as docs/architecture.md's order of work
foresaw: `cargo xtask record` builds tiny.c's modules with atlas-testkit, lays out the synthetic
project (`atlas_app::tiny`), finds the questions by asking atlas-app, and asks them again of a fresh
one (`atlas_fake::replay`). The fences allowed atlas-app only to the front ends' binaries.

## Decision

- xtask may depend on atlas-app: `FENCES` in xtask/src/deps.rs and deny.toml's `[bans] deny` gain it
  as a wrapper of atlas-app, in the same commit.
- atlas-app may hold atlas-fake as a dev-dependency (atlas-fake is not fenced): its test
  (crates/atlas-app/tests/atlas.rs) asks the committed recording's questions of atlas-app and holds
  the answers equal, with a perturbed answer as the control.
- The synthetic project's builder is atlas-app's `tiny` module: it takes the modules built by the
  caller, so atlas-app still compiles nothing and holds no test support.

## Alternatives

- The recorder as an example of atlas-app, run by `cargo xtask record` through cargo: no new edge,
  but a second binary and a subprocess for what one function call does, and the recorder would sit
  in a product crate's tree.
- The recording kept from ps4-abi's serve fixtures: no new edge, but the recording would no longer
  be what the application answers, which is the contract the fake stands for.

## Consequences

- xtask builds the whole domain. Its tests (check-deps, deny, bootstrap) compile slower.
- Reversed if the recorder moves out of xtask (to a crate of its own that only xtask runs).
