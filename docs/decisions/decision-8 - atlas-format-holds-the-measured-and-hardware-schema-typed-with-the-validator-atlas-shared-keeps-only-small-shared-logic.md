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

## Amendment (ATL-7.5, 2026-10-01)

- The fence, in `FENCES` and deny.toml's `[bans] deny` together: atlas-format may be held by
  atlas-measure, atlas-choices, atlas-generate, atlas-decomp and atlas-app; it holds atlas-shared
  (normal) and atlas-testkit (dev, its tests read the reference data) and nothing else of ours, so
  atlas-shared's and atlas-testkit's fences gain it. atlas-app holds it, as it holds every domain
  crate; atlas-decomp may, and does not yet.
- Done before the digest batch, without touching a hashed file: the validator (atlas-measure's
  `validate` and `hardware`'s validator, with the stepped record's comparison and the bytes'
  spellings the writer computes by), the typed read models, and the readers of atlas-choices and
  atlas-generate that move to them. What the validator shares with the writer's hashed modules
  (the schemas, the corpus id rule, the retail decision, the errno function, the usage window, an
  ioctl's direction, the arms rule, a syscall's export names) is written twice until ATL-7.7, each
  copy held equal to atlas-format's by atlas-measure's tests/format.rs, with a control.
  atlas-shared's `measured` and `runs` are re-exported from atlas-format until ATL-7.7 moves their
  source.

## Amendment (ATL-7.7, 2026-10-01)

- Done in the digest batch: atlas-shared's `measured` (as `conventions`), `facts`, `firmware`,
  `roots`, `images` and `runs` are atlas-format's, and every caller names them there. The writer's
  copies are gone: atlas-measure writes by `schema`'s MEASURED, CALLERS, RETAIL_DECISION,
  `valid_corpus_id`, ERRNO_FUNCTION, USAGE_WINDOW, `direction_name`, `arms_differ` and ARM_FACTS,
  and tests/format.rs, which held the copies equal, is gone. `conventions::address` is the one
  reader of a `0x` address.
- The atlas-format modules the ingest and the sweep reach (`conventions`, `schema`, `images`,
  `facts`) are in the measuring digest (build.rs' MODULES, derived by tests/measuring_sources.rs).
- A measured record that does not read as its model is reported, never read as an empty record:
  `measured::unreadable` names each; the checker reports `unreadable-record` and checks nothing
  more against that measurement, and the generator refuses the library.
