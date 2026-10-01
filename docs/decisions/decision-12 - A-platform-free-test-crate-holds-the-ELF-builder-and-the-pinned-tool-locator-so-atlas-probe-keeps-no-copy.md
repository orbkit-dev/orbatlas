---
id: decision-12
title: >-
  A platform-free test crate holds the ELF builder and the pinned-tool locator,
  so atlas-probe keeps no copy
date: '2026-09-30 21:25'
status: accepted
---
## Context

decision-2 forbids atlas-probe a dependency on atlas-testkit (which holds platform knowledge), so atlas-probe keeps its own copies of the ELF builder and the objdump pin layout, held equal to atlas-testkit's by #[path] tests.

## Decision

A test crate with no platform knowledge (atlas-elftest) holds the ELF builder and the pinned-tool locator; atlas-probe and atlas-testkit dev-depend on it, and the copies and their equality tests go.

## Alternatives

- Keep the copies held equal by tests (decision-2's choice).

## Consequences

- One more dev crate; fences and deny.toml change together.
- Reversed if the builder needs platform knowledge; then it goes back to atlas-testkit and atlas-probe keeps a minimal builder of its own.

## Amendment (ATL-7.8, 2026-10-01)

- atlas-elftest holds `elf` (the builder), `imports` (the application-shaped caller, a layout
  passed in) and `objdump` (`LLVM_OBJDUMP`, or the llvm-objdump of pins.toml's `[llvm] version`
  under the cache, read by the crate itself since it depends on nothing of ours).
- Its fence is atlas-probe, atlas-testkit, atlas-image and atlas-measure, all as dev-dependencies:
  atlas-image's and atlas-measure's tests used atlas-testkit's copy, and import from the owning crate
  (ATL-7.1's rule) rather than through a re-export. atlas-testkit no longer holds the builder.
  check-deps refuses a normal dependency on it, any dependency of it on a crate of ours, and atlas-probe
  on anything else of ours; `FENCES` and deny.toml list the four.
- atlas-testkit's tests/probe_objdump.rs still holds `objdump::pinned` to `pins` (the layout is
  written in atlas-project and here, since neither may depend on the other), now as a dependency, not
  a `#[path]` include; the builder's equality test is gone with the copy. atlas-image's store test
  uses `atlas_elftest::objdump` instead of `#[path]`-including atlas-probe's copy.
- atlas-probe's tests/platform_free.rs holds atlas-elftest free of platform words too, with its
  control. A dev-dependency is not hashed (decision-7 amended): the measuring digest stays ab67f45a.
