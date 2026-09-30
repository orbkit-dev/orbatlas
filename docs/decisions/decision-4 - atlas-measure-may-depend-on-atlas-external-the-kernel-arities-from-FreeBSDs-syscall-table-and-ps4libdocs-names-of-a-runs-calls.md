---
id: decision-4
title: >-
  atlas-measure may depend on atlas-external: the kernel arities from FreeBSD's
  syscall table and ps4libdoc's names of a run's calls
date: '2026-09-30 15:48'
status: accepted
---

## Context

The ingest moves from ps4-abi into atlas-measure (ATL-5.7). Two of its inputs are facts somebody else
established, which atlas-external already reads: FreeBSD's `syscalls.master` (`freebsd::parse`,
`kernel_arity`, `export_names`), the argument counts the probe is told for a syscall and every
thin-wrapper verdict compares its floor with (ps4-abi decision-7, -28), and ps4libdoc's names
(`ps4libdoc::known_names`), which `ingest-klog` gives a console run's calls. The fences allowed
atlas-external only to atlas-app, atlas-choices, atlas-decomp and atlas-generate, so atlas-measure
could reach neither without a copy.

## Decision

- atlas-measure may depend on atlas-external: `FENCES` in xtask/src/deps.rs and deny.toml's
  `[bans] deny` gain it as a wrapper of atlas-external, in the same commit.
- The modules the ingest reaches in atlas-external (`freebsd`, `freebsd_man`) are hashed into the
  measuring digest (crates/atlas-measure/build.rs), as ps4-abi hashed them.
- atlas-measure still depends on nothing that holds a person's choice: not atlas-choices.

## Alternatives

- FreeBSD's table parser and ps4libdoc's name reader moved to atlas-shared: no new edge, but two
  readers of pinned external trees in the crate every layer reaches, which decision-3 keeps to small
  pure logic.
- A copy of `freebsd.rs` in atlas-measure, held to atlas-external's by a test: no new edge, but two
  parsers of one file, which the owner's "one path" forbids.

## Consequences

- One more edge in the domain. atlas-external stays a leaf of it (it depends only on atlas-shared),
  so no cycle is possible.
- A change to atlas-external's `freebsd` or `freebsd_man` moves the measuring digest, and measured/
  is regenerated and the digest pinned again.
- Reversed if the syscall table or the names move out of atlas-external (to atlas-image, say), or if
  the ingest stops reading them.
