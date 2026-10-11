---
id: decision-19
title: Constants and exported objects reach the headers
date: '2026-10-11 10:50'
status: accepted
---
## Context

Spec 11.2 and 11.3 (docs/ui/redesign.md) left two outputs to decisions of their own: the person's
constants (decision-41's families, ps4-abi) and exported data objects (ATL-16 keeps them out of the
headers). decision-17 put the first constants, Sony's kernel errors, into orbis/kernel_error.h. The
Constants board also has a person sign off an argument's values as ready, and leave a value a
number by choice. The owner settled these, 2026-10-11 (docs/ui/differences.md B22-B24).

## Decision

- **Constants in the headers.** A family's names of the person's own are written as `#define` in
  the library's header, in a section after the prototypes, each with its provenance; a family that
  is FreeBSD's is reached by including FreeBSD's header, not copied. A name that clashes with one
  FreeBSD's pinned headers define is refused by check.
- **Exported objects.** An exported data object is declared `extern <type> <name>;` in its
  library's header when its size is measured and equals its type's size; otherwise it stays out,
  as ATL-16 has it. This amends ATL-16's rule.
- **A person's ready and a value left a number.** names/ records, per argument, the person's ready
  for its values and each value the person leaves a number by choice; Constants' ready step is the
  person's, not computed.

## Consequences

- The generated headers change: outputs.sha256 is recorded again with this decision named.
- ATL-59.22, 59.23 and 59.24 are unblocked.
