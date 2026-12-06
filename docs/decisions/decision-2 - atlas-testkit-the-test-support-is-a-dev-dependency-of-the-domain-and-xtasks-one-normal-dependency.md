---
id: decision-2
title: >-
  atlas-testkit: the test support is a dev-dependency of the domain, and xtask's
  one normal dependency
date: '2026-09-30 14:03'
status: accepted
---
## Context

The domain crates' tests move from ps4-abi (ATL-5), and most of them build their inputs: SCE modules
compiled from synthetic C (tiny.c and its siblings) with the pinned LLVM, and the pinned FreeBSD
trees, mandoc and Ghidra's decompiler read from where `cargo xtask bootstrap` put them. In ps4-abi
that support was `abi-core/tests/support/sce_module.rs`, pulled into each test by `mod support`,
and `abi_core::pins`, which located every input. Here the domain is split into crates, so the
support has to be reachable from each of them, and the paths bootstrap fills and the paths the tests
read must be one code path, not two that drift (the owner's "reuse, one path").

## Decision

- A crate `atlas-testkit` holds the test support: `pins` (pins.toml read, and where each input
  lives), `sce` (a synthetic source built into an SCE module), `nid` and `sha256`. It depends on
  nothing of ours.
- It is a **dev-dependency only**, of atlas-app and every domain crate but atlas-probe, which
  depends on nothing of ours and holds no platform knowledge (NIDs and the SCE layout are platform
  knowledge).
- **xtask** is the one normal dependent: its `bootstrap` fills exactly the paths `pins` names.
- The fence is written twice, as the others are: `FENCES` in `xtask/src/deps.rs` and deny.toml's
  `[bans] deny`, with the wrappers xtask, atlas-app, atlas-project, atlas-measure, atlas-choices,
  atlas-decomp, atlas-generate, atlas-external and atlas-image. `check-deps` also refuses any normal
  dependency on it but xtask's, and any dependency of it on a crate of ours.

## Alternatives

- ps4-abi's way, a `tests/support` module copied or `#[path]`-included into each crate's tests: no
  new crate, but a copy per crate, or paths reaching across crates, and nothing holds them to one
  version.
- The pins reader in xtask alone, with the tests locating inputs themselves: xtask stays free of a
  test crate, but the layout of the cache is then written twice.
- A separate runtime crate for the pins beside a test-only builder: cleaner if a product crate needs
  the pinned tools' paths at run time, which none does yet.

## Consequences

- One new crate and three external dependencies (sha1 for NIDs, sha2, toml), none of them in a
  product binary.
- Reversed, or split, when a product crate needs a pinned tool at run time (atlas-decomp running
  decomp, atlas-generate running mandoc): the `pins` module then moves to a crate a product may
  depend on, and atlas-testkit keeps the builder.
- atlas-probe's tests, which in ps4-abi ran the pinned llvm-objdump, cannot use it; ATL-5.3 settles
  how they find the LLVM.

## Amendment (ATL-5.10, 2026-09-30)

- The reversal this decision foresaw: atlas-app reads the pinned tools at run time (Ghidra's
  decomp for the C, mandoc for the manual pages, the FreeBSD trees and the pinned clang for the
  pages, headers and constant families). `pins` (pins.toml read, and where bootstrap puts each input)
  moves to **atlas-project**, the crate of the project, the store and the pins, which depends on
  nothing of ours; atlas-testkit re-exports it as `atlas_testkit::pins`, so the tests and xtask's
  bootstrap keep one path. `Pins::built()` is pins.toml as the running orbatlas was built with it,
  held equal to the workspace's by a test.
- atlas-testkit may depend on atlas-project (normal) as on atlas-shared, and atlas-project's fence
  gains atlas-testkit (`FENCES` and deny.toml, with a test and its controls).
- atlas-app's `settings` locates the tools from those pins in the cache under `$HOME`; the domain
  crates are still handed every path and look nothing up.

## Amendment (ATL-107.9, 2026-12-06)

The describe-loop task explicitly requires tests over `atlas_app::tiny`, unique
`atlas_testkit::temp::TempDir` fixtures and `atlas_testkit::git` with GIT_* cleared.
Atlas-cli may therefore hold atlas-testkit as a **dev-dependency only**. Both
`FENCES` and deny.toml add atlas-cli to its wrappers together. The normal-dependency
control still refuses it; atlas-ui and atlas-api gain no testkit dependency.
This adds no test support to a product build. See decision-6's matching tiny amendment.
