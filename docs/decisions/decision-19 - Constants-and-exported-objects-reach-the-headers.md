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

## Amendment (ATL-59.24, 2026-10-11)

- **Where an object's size comes from.** measured/ records each data object the library exports
  (`objects`, by NID): its address and, as its size, the `st_size` the image's dynamic symbol
  table gives its symbol, with that method and its assumption (the linker's word for it; nothing
  reads or runs the object). An `st_size` of 0 leaves the size not established, and the record
  says so; no type is ever measured. The header declares an object `extern` where names/ types it
  and that size is its type's; the generator says how many stay out. An imported object is its own
  library's to declare. measured/'s schema grows that key; the measuring digest moves with
  decision-18's change, once.

## Amendment (decision-24, 2026-10-13)

- **A set is a type.** A set of names/ is also declared `typedef <base> <set>;` before the
  prototypes, its values the `#define`s above; its base, the set's name sized as a type and a
  binding to a type reaching what a function returns are decision-24's.
