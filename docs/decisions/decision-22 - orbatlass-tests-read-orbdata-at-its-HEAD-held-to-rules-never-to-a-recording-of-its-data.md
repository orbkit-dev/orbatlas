---
id: decision-22
title: >-
  orbatlas's tests read orbdata at its HEAD, held to rules, never to a recording
  of its data
date: '2026-10-11 18:48'
status: accepted
---
## Context

orbatlas's tests read the reference data, orbdata at the commit pins.toml's `[reference]` pins
(decision-2, ATL-9.6): parity holds the outputs generated from it to `outputs.sha256`, store tests
hold `measure --all --check` to its measured/, tests assert facts of its entries (sceKernelRename's
arity), the spike recording and the timing tests are made over it. Every data commit the tests
should see is a re-pin, a change of the measuring code cannot merge until orbdata is regenerated
and re-pinned, and a rewrite of orbdata's history (2026-10-11) is a re-pin too. The owner,
2026-10-11: drop the pin; a test that goes red on the data means a bug to fix; and recording
anything per orbdata commit makes no sense.

## Decision

- **No pin.** The tests read orbdata at its HEAD (the clone at `[reference] path`, committed state,
  never the working tree). `[reference]` keeps where orbdata is, not a commit.
- **Recordings only of synthetic data.** `outputs.sha256`, atlas-fake's recordings, the gallery's and
  the guide's images are made from tiny and the testkit's modules, in this repository; they change
  only when code changes. Nothing recorded is made from orbdata.
- **On orbdata, rules only.** check passes on every file; every file reads in orbatlas's schemas;
  measured/'s digest is this code's; `measure --all --check` from the store gives HEAD's measured/
  (a store test); generating include/, man/ and the site from it succeeds, is the same twice and
  its headers compile. A test asserting one entry's content moves to tiny.
- **orbabi's freshness is orbabi's.** Whether orbabi's committed outputs are what orbdata's HEAD
  generates is `atlas-cli generate --check` (and manuals, site) run when orbabi is regenerated, not a
  test of orbatlas.
- **The spike** is recorded from HEAD when the spike tests need it and is never a reference.
- **Reproduce checks of every kind live in store-tests** (`cargo xtask store-tests`), never in `cargo
  xtask test`: measured/ at this code's digest, `measure --all --check`, and external/ and
  measured/hardware/ being what the pinned inputs and hardware/ give (2026-10-11, ATL-67).
- **What goes red, and is meant to:** a data change that breaks a rule (a bug in the data or the
  code); a change of the measuring code, until orbdata is regenerated at the new digest (main may be
  red on that store test until then, a regeneration being rare). An older orbatlas commit may fail
  on a newer orbdata; that is accepted.
- CLAUDE.md's paragraph on the reference data is rewritten to this.

## Consequences

- ATL-67 does it. Parity's real-data recording goes; its tiny recording stays.
- A digest change no longer waits on a pin: the branch merges, then orbdata is regenerated.
