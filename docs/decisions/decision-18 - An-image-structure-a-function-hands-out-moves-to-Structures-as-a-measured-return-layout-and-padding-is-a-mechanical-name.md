---
id: decision-18
title: >-
  An image structure a function hands out moves to Structures as a measured
  return layout, and padding is a mechanical name
date: '2026-10-11 10:50'
status: accepted
---
## Context

The redesign's ModuleState and Ranges boards move an image structure (one orbatlas reads in a
library's own memory, keyed by address in annotations/, decision-38) to Structures when a function
hands it out, so it reaches the header. names/ binds an API structure only to a measured layout key
`<lib>:<nid>:arg<N>` and holds each field to that layout's accesses (ps4-abi decision-21, 22);
measured/ has no layout for what a function returns (ATL-59.20). Padding (ATL-59.21) is proposed by
a measurement, and a measurement may back only a mechanical name, so it came out as
`uint8_t unmeasured52[4]` where the board writes `pad_34`. The owner settled both, 2026-10-11
(docs/ui/differences.md B20, the padding name).

## Decision

- **A measured return layout.** measured/ gains `<lib>:<nid>:ret`: the layout of the range a
  function hands out, built from the accesses of every function to that range, as an argument's
  layout is built from the accesses through it. names/ binds a structure to it as to an argument's
  layout, held to it by the same rules. "Move it to Structures" carries the image structure's
  names and types into names/ under that key, its reading names proposed with their source, and
  sets the function's `returns` to a pointer to it, sourced by the measurement.
- **`pad_<offset>` is a mechanical name.** `pad_` followed by the offset in hex is given by rule,
  like `unmeasured<offset>`, so a measurement may back it; padding is proposed as
  `uint8_t pad_34[4]`.

## Consequences

- measured/'s schema grows a key kind; orbdata's measured/ is generated again (on the owner's
  word) and the measuring digest moves only if the measuring sources change.
- ATL-59.20 is unblocked; the padding proposal of ATL-59.21 is renamed.
