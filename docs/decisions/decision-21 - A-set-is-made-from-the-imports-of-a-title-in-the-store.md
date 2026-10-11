---
id: decision-21
title: A set is made from the imports of a title in the store
date: '2026-10-11 10:50'
status: accepted
---
## Context

The Project board offers "A new set from an application…": a set (the functions one application
needs) made from what a program imports. Nothing reads a program's imports into a set today
(ATL-59.25). The owner settled the source, 2026-10-11 (docs/ui/differences.md B25).

## Decision

- A set is made from a title already in the store (`<store>/<platform>/callers/<title>/`): the
  imports of its executables, read from their images, are the set's members, each with the image
  it was read from as its source. A file outside the store is added to the store first.

## Consequences

- ATL-59.25 is unblocked; the set's members change only when the title's images do.
