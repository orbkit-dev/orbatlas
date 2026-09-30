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
