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

## Amendment (ATL-7.1, 2026-10-01)

- `atlas_app::tiny` is behind a feature, `tiny`, so no front end's build carries the synthetic
  project: xtask turns it on (its `record`), and atlas-app's own tests through a dev-dependency of
  atlas-app on itself (`[dev-dependencies] atlas-app = { path = ".", features = ["tiny"] }`).
- That self-edge is an edge to `cargo metadata` and cargo-deny, so atlas-app's fence gains
  atlas-app (`FENCES` and deny.toml's `[bans] deny`, in the same commit). check-deps refuses a
  crate on itself as anything but a dev-dependency, and `tiny` turned on by anything but xtask and
  atlas-app's own tests, each with its control.
- Alternatives: `required-features` on the test, which `cargo test -p atlas-app` would skip
  silently; the recording's test moved into xtask, which would take atlas-app's trait tests with
  it. Reversed if the synthetic project moves to a crate of its own.

## Amendment (ATL-107.9, 2026-12-06)

The describe-loop task explicitly requires atlas-cli's scripted transport tests
against `atlas_app::tiny`. Atlas-cli's **dev-dependency** on atlas-app may enable
`tiny`; its normal dependency still cannot. Check-deps keeps the normal CLI edge
as a refusing control. The synthetic builder remains outside product builds.
Decision-2 records the corresponding testkit-only dependency for those fixtures.
