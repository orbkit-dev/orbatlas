---
id: decision-3
title: >-
  atlas-shared: one small crate for the logic more than one layer needs, below
  the API and never atlas-probe's
date: '2026-09-30 14:56'
status: accepted
---
## Context

The domain moves from ps4-abi one crate at a time (ATL-5), and some of its logic is needed by more
than one layer: a symbol's NID (SHA-1 of the name with a fixed suffix, in Sony's base64 alphabet) by
atlas-image (reading an image's exports), atlas-external (a ps4libdoc name is kept only when it hashes
to its NID), atlas-choices and atlas-generate after them, and by atlas-testkit (building the synthetic
modules); a sha256 in hex by atlas-testkit (pins) and atlas-external (a carried paragraph's id). By
ATL-5.5 there were already two copies of the NID, in atlas-image's `sce` and atlas-testkit, and
atlas-external would have made a third. The owner's call (2026-09-30): a small utils crate for that
shared logic, "ugly, but better than keeping copies".

## Decision

- A crate `atlas-shared` holds it: today `nid`, `SCE_ALPHABET`, `sha256` and `sha256_file`. It
  depends on nothing of ours.
- Who may depend on it is fenced as the others are (`FENCES` in xtask/src/deps.rs and deny.toml's
  `[bans] deny`, held equal): atlas-testkit, atlas-app, atlas-measure, atlas-choices, atlas-decomp,
  atlas-generate, atlas-external and atlas-image. **atlas-probe never**: it holds no platform
  knowledge, and a NID is platform knowledge. The front end and atlas-api do not either.
- atlas-testkit keeps depending on nothing of ours but atlas-shared (decision-2 amended), and
  re-exports `nid` and `sha256` for the tests.
- What goes in is logic with more than one user below the API, pure and small. What only one crate
  uses stays in that crate.

## Alternatives

- Copies, one per crate, held equal by tests (a NID computed by each compared on known names): no new
  crate and no new edge in the graph, but every copy must be found and tested, and a change made to
  one is made to all by hand.
- The NID in atlas-image, the platform crate, for the others to depend on: one copy, but
  atlas-external and atlas-testkit would then hold the whole image reader.

## Consequences

- One more crate that every layer below the API may reach, which is exactly what the fences otherwise
  keep small: it must stay small, and hold nothing that knows about a layer above it.
- atlas-image and atlas-testkit lose their copies, and their own dependencies on sha1 and sha2.
- atlas-project keeps its own streamed sha256 (it also counts the length, and depends on nothing of
  ours, ATL-5.2); it may move onto atlas-shared by amending this decision.
- Reversed if atlas-shared grows into a second domain crate (logic with one user, or knowledge of a
  layer), or if its users shrink to one: then it goes back into that crate.

## Amendment (ATL-5.6, 2026-09-30)

- `types` joins it: the table of the C spellings' sizes (`SIZES`), `type_size`, `array` and their
  helpers, from ps4-abi's names.rs. atlas-choices holds a names file's types to it, and
  atlas-external's freebsd_layout sizes the fixed-width spelling of a FreeBSD member by it, so its
  own size column (`spelling_size`) is gone and one table exists.

## Amendment (ATL-5.8, 2026-09-30)

- `ioccom` joins it: an ioctl command decoded by FreeBSD's `sys/sys/ioccom.h`, from ps4-abi's
  ioccom.rs (without its serde derive, which nothing used). The measurement reads it (ps4-abi's
  flows and ingest: a pointer's length at an ioctl call, ATL-5.7) and the C comments each ioctl
  command with it (atlas-decomp); atlas-measure may not hold atlas-external, where FreeBSD's
  knowledge otherwise lives, so the one copy is here. atlas-decomp's tests hold its constants to
  the pinned tree's header.

## Amendment (ATL-5.7, 2026-09-30)

- `measured` joins it: the conventions measured/ is written in, which atlas-measure writes by and
  atlas-choices reads by (`REFERENCE`, `DEFAULT_PLATFORM`, `is_firmware`, `measured_differ`, `hex32`,
  `corroborated_floor`, `is_retail`, `rank`). They move out of atlas-choices' `measured`, which
  re-exports them; atlas-measure's `gates`, `corpus`, `ingest` and `firmware` re-export them where
  ps4-abi defined them.
- `facts` joins it, moved from atlas-choices (which re-exports it): what is compared of a function
  or a layout between two measurements, which atlas-choices' scopes and atlas-measure's images
  (ABI-149) both hold to.
- `firmware` (the firmware table: `Row`, `ROWS`, the stamp and record readers), `roots` (the
  platforms a file may name, firmwares compared, `firmware_dirs`), `images` (an other image's
  `Role` and the verdicts a measured file records) and `runs` (a console's runs under hardware/:
  the manifests, `run_ids`, `run_calls`) join it: atlas-measure writes by them and atlas-generate
  reads by them, and each was a copy in both. atlas-generate's `firmware`, `roots`, `images` and
  `inputs` re-export them; its `ioccom` copy is gone for ATL-5.8's.
- atlas-shared now depends on serde_json, since all of these work on measured/'s JSON.

## Amendment (ATL-7.7, 2026-10-01)

- `measured`, `facts`, `firmware`, `roots`, `images` and `runs` leave for atlas-format
  (decision-8): `measured` as `atlas_format::conventions`, the others under their names. atlas-shared
  no longer depends on serde_json.
- `sce` joins it: the SCE values of an ELF's header, program headers and dynamic tags, which
  atlas-image reads an image by, atlas-measure finds a caller's process param by and atlas-testkit
  builds the synthetic modules with (one copy; the testkit's own reader keeps its values, so a wrong
  one is not read back as right).
- `git` joins it, from atlas-project (which used none of it): git without the GIT_* variables, for
  atlas-app, atlas-external's ps4libdoc clone, xtask and the tests (through atlas-testkit).
- `syscall_export_names` joins it, from atlas-external's `freebsd::export_names` and atlas-format's
  copy: the export names a FreeBSD syscall goes by, which the syscall table and the validator hold
  a kernel-table floor's corroboration to.

## Amendment (ATL-7.10, 2026-10-01)

- `platforms` joins it: `PLATFORMS` and `is_platform`, the platforms a store holds and a measured
  file may name. They were two lists, atlas-project's store and atlas-format's roots, held equal by
  a test in atlas-app, since neither crate could hold the other; now there is one.
- **atlas-project may depend on atlas-shared**, and on nothing else of ours (`FENCES` in
  xtask/src/deps.rs and deny.toml's `[bans] deny` together; check-deps' rule for atlas-project).
  The alternative was keeping the two lists and their equality test. The cost: atlas-project no
  longer sits on nothing of ours, and atlas-shared's lib.rs, which the measuring digest hashes,
  gained a `mod` line, so the digest moved (pins.toml). Reversed if atlas-project must again be
  readable with nothing of ours beside it; the list then goes back to two copies and their test.
- atlas-project keeps its own streamed sha256 (it counts the length too).
