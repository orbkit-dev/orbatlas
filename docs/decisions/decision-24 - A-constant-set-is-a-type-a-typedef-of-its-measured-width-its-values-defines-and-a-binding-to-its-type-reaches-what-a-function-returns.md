---
id: decision-24
title: >-
  A constant set is a type: a typedef of its measured width, its values defines,
  and a binding to its type reaches what a function returns
date: '2026-10-13 19:25'
status: accepted
---
## Context

decision-19 put a constant set into its library's header as its values' `#define`s, the
parameter keeping the type it had. A set of a person's own (`SceCommonDialogStatus`: 0 none,
1 running, 2 finished) then has no type name in the header, and a user's code that declares
`SceCommonDialogStatus s = sceX();` does not compile. The type a function returns could not be
the set either: `check` sizes only integers, pointers and names/' structures (`unknown-type`), and
the app had no way to bind a set to what a function returns (owner, 2026-10-13). The header's shape
is what an SDK user writes against, so it was settled before the app path. Three shapes were
weighed: `int32_t` and `#define`s (no type name), a typedef of an integer and `#define`s, and a C
`enum` (its underlying type the implementation's until C23, changed by `-fshort-enums` and by a
value above INT_MAX, and in C++ a type an integer or an OR of flags does not convert to).

## Decision

- **A set of names/ is a type** (owner, 2026-10-13, option B): the header writes
  `typedef <base> <set>;` before the prototypes and each value as a `#define`, as decision-19
  writes them. One shape for `enum` and `flags` sets, and the shape FreeBSD's own families have
  (`clockid_t`, `CLOCK_*`). The header writes no C `enum`.
- **Its base is a fixed-width integer** (`int32_t`, `uint32_t`, ...) the set records, each
  binding held to it: a parameter, a field or a return the set is bound to measures that width, or
  `check` refuses the binding. A set whose type a pinned FreeBSD header declares (`clockid_t`) is
  that header's and gets no typedef of ours.
- **The set's name is a type `check` sizes**, by its base, wherever names/ spells a type: a
  parameter, a field, what a function returns.
- **A binding to a type reaches what a function returns**: a function whose `returns` spells the
  set's type has the set's names in its C (`return SCE_COMMON_DIALOG_STATUS_FINISHED;`) and in
  decomp's enum, as its parameters of that type have. Spelling the type is the one way a person
  binds a return in the app; `returns: true` stays readable.
- What a value means is a person's reading or a source's, never a measurement: each value keeps
  its sources, and a value the set does not name stays a number.

## Consequences

- The generator, `check` and the type sizing change; orbabi is generated again.
- A set's base is a new key of `constants:`. Settled by the owner (2026-10-14): a set of a
  person's own always records its base, and none is read from its bindings; `check` refuses a set
  without one (`set-without-base`), except a set whose name a pinned FreeBSD header declares
  (`clockid_t`), which is FreeBSD's type and has no base of ours. Every edit that makes a set
  writes its base, and an edit of its own changes it after, held to the bindings as `check` holds
  them: a parameter's binding is refused only where the base is narrower than the width the
  parameter is used at, a return's where the base is not the width it is established at.
- The app's return type step offers the library's sets as types.
