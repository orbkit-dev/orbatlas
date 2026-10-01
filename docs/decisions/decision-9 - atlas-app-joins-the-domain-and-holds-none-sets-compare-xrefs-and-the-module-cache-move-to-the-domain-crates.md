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

## Amendment (ATL-7.3, 2026-10-01)

- The homes, each over an edge the fences already allowed, so `FENCES` and deny.toml are unchanged:
  - `sets/<name>.list` (the format, `Exports`, `resolve`, `members`) is atlas-choices' `sets`;
    `Exports::load` is handed the measured libraries. The join with a library's progress (the
    layouts a set's members reach) stays in atlas-app's `sets`, since it reads atlas-generate.
  - The comparison of two measurements (`functions`, `layouts`, by atlas-shared's `facts`, whose
    file is hashed and stays) is atlas-format's `compare`; the alignment of two listings or two
    readings of C (`normalized`, `align`, `listings`, `range`, `gate_lines`) is atlas-decomp's
    `compare`, beside the listing it aligns.
  - `module_cache` and `xrefs` are atlas-measure's, every path passed in: not atlas-image's, which
    is hashed whole into the measuring digest. `xrefs::run_files` is handed the corpora (atlas-app
    reads them with atlas-generate's `inputs::read_corpora`), and `caller_listing`, which lists
    through atlas-decomp, is atlas-app's.
- `crates/atlas-app/src/domain` is gone.
