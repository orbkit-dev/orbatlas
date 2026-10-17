---
id: decision-26
title: >-
  measured/ is split per platform and library into a file per kind of fact, each with its own
  digest
date: '2026-10-17 12:00'
status: accepted
---
## Context

ATL-89. Today one measuring digest covers every file of measured/, which makes two problems:

- Any change to the measuring code makes all of measured/ stale, and each regeneration rewrites
  every file whole. ATL-86 cost about 77 minutes and added a new 50 MB libkernel.json to orbdata's
  history.
- PS4's files sit at the root of measured/, while PS5's sit under `measured/ps5/`.

ATL-88's stage 2 adds a new family of files, and the sibling project openprospero reads measured/
(its `docs/architecture/11-kontrakty.md`). The owner accepted the layout on 2026-10-17: "move PS4,
and make the platforms alike".

## Decision

1. **Layout.**
   - Every platform has its own directory, PS4 included: `measured/<platform>/<library>/`.
   - That directory holds one file per kind of fact:
     - `core.json`: the image, arity, parameters, widths, returns, variadic, uses, assumptions;
     - `values.json`: the values a result takes (ATL-86);
     - `gates.json`: the SDK gates;
     - `globals.json`;
     - `structures.json`;
     - `kernel.json`: ATL-88's stage 2.
   - The callers go in `measured/<platform>/callers/<corpus>/<library>/`, with one file per kind
     (the result's use, the constants compared, and so on).
   - Hardware runs go in `measured/<platform>/hardware/`.
   - The exact list of kinds is settled while ATL-89 is built; each kind's file is named after it.
2. **A digest per file.**
   - Each file carries the digest of the code that makes it.
   - When a file is made from another file's output, or from the shared caller sweep, its digest
     also covers what it reads. So nothing is ever read stale.
   - `crates/atlas-measure/build.rs` lists the modules of each kind, and pins.toml pins each kind's
     digest.
3. **Regeneration.** `measure --all` makes again only the files whose digest changed, and
   `--check` holds each file to its own digest. A change to one kind's code leaves every other
   file byte for byte as it was.
4. **Text written once.** The method and assumes text is written once per file, in a `methods`
   table; each record refers to it by id.
5. **Readers.**
   - atlas-format assembles a library's files into the same model in memory as today, so only the
     loader changes.
   - The validator, measure --check, the store tests and pins.toml read the new layout.
6. **Schema.** The schema becomes `orbatlas/2`, and the old layout is not kept. A consumer that
   reads measured/ directly, such as openprospero, moves to the new layout; the owner tells them.
7. **Migration.** orbdata is regenerated in full once.

## Consequences

- ATL-89 builds this. ATL-88's stage 2 (ATL-88.9 onward) writes `kernel.json` in this layout.
- Every path to measured/ in the code and the docs changes: generate, site, app and testkit.
- names/ and annotations/ are not moved by this decision. annotations/ is already per platform
  and firmware; names/ keeps PS4 at its root, with `names/ps5/` beside it. Making names/ alike is
  a question for later.
