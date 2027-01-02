---
id: decision-25
title: >-
  Sony's error code names are published one by one, for the codes a function returns, sourced from
  Sony's image, as defines in the library's header
date: '2026-10-16 18:00'
status: accepted
---
## Context

ATL-90 gives the decompiler Sony's error codes by name. The names come from the enum
`Sce.Vsh.Common.ErrorCode` in the shell's assembly `Sce.Vsh.dll`, which is read from the person's
store: PS4 11.00 names 12479 codes and PS5 7.00 names 15300, e.g. 0x80BC0107
SCE_IME_DIALOG_ERROR_NOT_IN_USE. Its part 2 publishes them on the header, the man page and the
site, and so needs a rule first.

A single name and its value are identifiers and facts of the interface, as the function names
already published are. A wholesale copy of Sony's table is a different thing: the EU's sui
generis database right (directive 96/9/EC) can cover it. The owner settled the points one by one
on 2026-10-16.

## Decision

1. **Per code, never the table.** A name read from Sony's image is published only for a code that
   a function of that library returns. The whole table is never published, and no list of names
   enters a repository.
2. **Its source** is a new source kind, a name in Sony's image. It records the image
   (`Sce.Vsh.dll`), the platform and firmware, and the value. Anyone with their own dump can check
   it. A psdevwiki reference may be added beside it.
3. **Its form** is a `#define NAME 0x…` in the header of the library whose functions return the
   code.
4. **Which codes.** A code enters only when the measurement shows a function returning it
   (ATL-86's `returned_values`), or when the person lists it in that function's errors. Each code
   carries a source that ties it to the function.
5. **Display codes (CE-…)** are not published for now.
6. **PS4 and PS5.** Each platform's header uses the name from its own platform's `Sce.Vsh.dll`. When
   the two names differ for the same value, the evidence says so, and the header does not.
7. **The person takes the name.** The Errors and Returns steps propose a name for each such code,
   and the person takes it as any other choice. Nothing is written automatically.

## Consequences

- ATL-90 part 2 may start: the new source kind in names/ (with check codes and controls), the
  proposals in the Errors and Returns steps, and the defines in the generator, with each code's
  value checked against the store's table at check time.
- The decompiler's use of the table (ATL-90 part 1) is unaffected. It stays a reading aid, read
  from the store at run time.

## Amendment (ATL-58, 2026-10-23)

### Context

ATL-58 lets a person name an error from a reading of the C, including codes Sony's error table
does not hold. The owner chose the hybrid on 2026-10-23.

### Decision

- Where Sony's error table in the platform's image holds a code, Sony's name remains its only
  name, with its `sony-name` provenance. A different person's name is refused with Sony's name
  in the message.
- Where the table does not hold the code, a person's name backed by a `reading` of the C,
  with its line's instruction address and image, is allowed. The header carries that provenance.
- The existing rules still hold: one name per value and one value per name, per code taken by
  the person, never the whole table. A named code is shown by name and proposed wherever another
  function returns it.

### Consequences

The source validator accepts a reading for an error's name; the app holds it to Sony's table
where available, and check reports an unavailable table as unverified. The generator writes the
reading beside the define. No measured format or orbdata schema changes.

## Amendment (atl-107.111, 2026-12-31)

### Context

About 1400 functions of the two platforms list error codes by value alone, so no header defines
them. Point 7 lets only a person take a name of Sony's image. The name is not a judgement: Sony's
table gives it, and the store shows whether it is right. The owner decided on 2026-12-31 that a model
may take these names.

### Decision

- **The code stands first.** A model takes a name for a code that is already in that function's
  errors, with its value. A submission that adds the code and the name together brings the code's own
  source, as before. The name alone ties no code to a function.
- **The name is the table's.** Name, enum and assembly are exactly those of the table of the entry's
  own platform, at the firmware the source names, read from the store at submission. Without a store
  or without that table the submission is refused, not recorded as unverified.
- **The entry says who took it.** The `sony-name` source carries the model's id as `model`; a source
  without it was taken by a person. Review, evidence, the header and `check` show it; the header, which
  writes a name once, says "taken by several" where the functions' takers differ. A model neither
  replaces nor removes a name that a person gave.
- **The owner accepts by merging** the pull request that carries the names.
- The other points stand: per code, never the table; the form of the define; no display codes; each
  platform by its own table.

### Consequences

The schema gains one optional key; files written before read unchanged. The tool `function_steps` of
the mcp server shows, for one function, the table's name of each of its codes. It lists nothing else
of the table.

## Amendment (atl-107.93, 2027-01-01)

### Context

Sony's own files hold names of constants too, with their numbers: a user id, a button, the modes of a
dialog. Point 1 and the amendments before this one speak of error codes alone. The owner decided on
2027-01-01 that names of constants may be taken as well.

### Decision

- **A model may take names of constants from the system's own files**: the .NET files, and native
  libraries such as libwebrtc.
- **One by one, never a list.**
- **A search answers with 20 at most.**
- **The number is always proved by code.**
- **No exception for range tests.**

### Consequences

names/ gains a source kind for the name of a set's value
([names-schema.md](../names-schema.md#the-name-of-a-constant-in-the-systems-own-files-decision-25)).
It reads the .NET files. The reading of native libraries is not built yet.

The rules of the implementation:

- The file is of the platform and of the firmware that the names file is measured at, and never a
  game's.
- The source names the model that took the name.
- The source of the number is an instruction that was read, or a run on a console that shows the number
  beside what a person did or saw (atl-107.119).
- The owner accepts the names by merging the pull request that carries them, as in the amendments
  before this one.
- A name that is recorded without such a source stays valid.
- Error codes keep their own source and their own rules. The search does not answer with them, and no
  value of a set takes the name of one.
- The limit of a search is for one answer. It is no wall: who asks many questions gets many names, and
  a list that is gathered so is against the decision.
