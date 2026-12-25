---
id: decision-15
title: >-
  A chosen arity with a sourced list of integers and pointers settles the float
  and stack ceilings at 0, and ready refuses an unspecified declaration
date: '2026-10-08 11:23'
status: accepted
---
## Context

ps4-abi decision-39 lets a person choose a function's exact integer arity within the measured
bounds, with a source; the chosen number settles what the integer floor and ceiling leave open,
and nothing else. A fixed parameter list also rests on the float and the stack arguments (ps4-abi
decision-14, ABI-97), and a ceiling of either comes only from a clobbered register a caller
proves (ps4-abi decision-7): where no caller proves one, option D declares the function `f()` for
good. sceKernelRename (libkernel 0x162e0) shows the cost: arity 2 chosen from a reading at
0x162e4, both parameters `const char *` from FreeBSD's rename.2, and still `int
sceKernelRename(...)` / `()`, because no float ceiling was measured. The Workbench's arity step
showed it waiting on a measurement no method could give, with no field for the person, and nothing
said that the header declared other than the list it showed. The owner read the code and saw no
float register used. The owner, 2026-10-08: a chosen arity and a typed, sourced parameter list with
no float type mean there is no float argument.

## Decision

This extends ps4-abi decision-39.

- A function entry whose arity is chosen (decision-39) and whose `params` are that many
  parameters, at least one, each with a `type` a source backs and each type of the integer class,
  settles the float ceiling at 0 and, for an arity of 6 or fewer, the stack ceiling at 0, as a
  person's part, never a measurement. The integer class is what `names::passing` calls Integer: a
  pointer, or a scalar of atlas-shared's sizes table that is not `float` or `double`.
- Conservative: a `float`, a `double`, a `long double` (x87, in memory), a structure, union or
  array passed by value (its members' classes are not worked out here, even where they are
  integers), a type the tool cannot size (an enum's typedef among them), a type no source backs, an
  empty list (`(void)` stays a measurement's claim) and a variadic entry settle nothing.
- The bounds still hold: a measured float floor or stack floor above 0 contradicts such a list, and
  check refuses it (`fewer-floats-than-the-floor`, `fewer-stack-than-the-floor`). A measured
  ceiling is never replaced; the list settles only what the measurement leaves open.
- Nothing is written to names/ for it: the bounds follow the list. Progress counts the float and
  the stack ceilings as a person's elements where no ceiling is measured, settled by that list;
  the exact declaration follows. The header's note and the evidence say the bounds follow the
  chosen parameter list, not a measurement.
- An entry marked `ready: true` that the header declares with unspecified arguments is a fault,
  `ready-but-unspecified`, by the generator's own verdict; the Workbench refuses the mark with why.
  What else a ready entry misses stays listed, not failed (ps4-abi ABI-104).

## Alternatives

- A field for each bound (`float_arity: 0` with a source): a second thing to type for what the
  list already says, and the owner asked for no new field.
- Settle the bounds from any typed list, chosen arity or not: without a chosen arity nothing says
  the list is the whole of the arguments.
- Count a structure of integers passed by value: right for many, but its classes are not worked
  out here, and a wrong one would move every argument after it.

## Consequences

- sceKernelRename is declared `int sceKernelRename(const char *from, const char *to);` with no edit
  to orbdata.
- A step waits only on what a method can still give; one nothing known can settle is to do, with
  what a person can do. The Workbench shows the declaration the header carries under the entry's,
  marked where they differ, with why.
- Reversed if a function whose list settled these bounds is measured passing a float or a stack
  argument: check reports the contradiction as soon as the floor is measured.

## Amendment (ATL-78, owner 2026-10-12): a chosen 0 settles every kind of argument

- An entry whose arity is chosen 0 within the measured bounds, with its source (decision-39), and
  whose `params` are the empty list settles the float ceiling and the stack ceiling at 0, as a
  person's part, never a measurement: the person's reading that the function takes no argument is
  evidence of every kind of argument. The header declares `f(void)` and ready is taken. The bullet
  above that kept an empty list settling nothing holds where no arity is chosen, or one above 0.
- The bounds still hold: a measured float floor or stack floor above 0 contradicts it, and check
  refuses it (`fewer-floats-than-the-floor`, `fewer-stack-than-the-floor`). The app refuses the 0
  (and `(void)` on a count measured 0) where such a floor is measured, naming that floor.
- A measured exact 0 (the integer floor and ceiling) with no arity chosen is unchanged: where the
  float or the stack ceiling is not measured 0, `(void)` waits on it.
- The header's note says the bounds follow the chosen count 0, and the evidence that they follow
  from the argument count chosen, 0, not from a measurement.

## Amendment (ATL-78 follow-up, 2026-10-12): progress counts what check holds the list to

- "Where the measurement leaves it open" is check's own condition (`float-arity-not-exact`,
  `stack-arity-not-exact`): no ceiling, or a ceiling above 0 that no floor meets. Progress counts
  the float and the stack ceilings as a person's elements in both cases, settled by the chosen list
  or the chosen 0; a ceiling above 0 alone no longer counts as established, since the header
  writes no fixed list on it. sceKernelGetDirectMemorySize (libkernel 0x16fd0: callers pass at
  most 0 integer and 0 float arguments, at most 3 on the stack, no floor) showed the cost: its
  argument count was done, "measured 0", with nothing to choose, while the header claimed nothing
  of its arguments.
- A count measured 0 with the float or the stack count so open is the person's to choose: `(void)`
  rests on a measured 0 only where the integer, float and stack ceilings are each 0
  (`names::measured_none`), and otherwise on the chosen 0.

## Amendment (atl-107.57, 2026-12-25): an arity above six counts the stack's too

The owner asked for an arity above six with a source; the rules below, the limit of 22 among them, are
the implementation's.

- The chosen arity counts every integer argument, those on the stack from the seventh on among
  them. The measured integer floor and ceiling count registers, so an integer ceiling below six
  still ends the values, and past six the stack's own bounds hold the choice: at most six and the
  measured stack ceiling. sceKernelMapNamedDirectMemory, with seven parameters, could not be
  written before.
- The parameter list chosen with it settles the stack count at the parameters past the sixth, as it
  settles it at none for six or fewer. A stack floor or ceiling that another number contradicts
  refuses it (`fewer-stack-than-the-floor`, `more-stack-than-the-ceiling`). A list of more than six
  integers beside floats settles the stack too, and never the float count, which the measurement
  must fix.
- Where nothing measured the stack arguments the number rests on its source alone, and the header's
  note, the evidence and the step say so.
- With no stack ceiling at most 16 arguments may be put on the stack, 22 integer ones in all: the
  measurement watches sixteen eightbytes above the return address, so past them no floor or
  ceiling could ever contradict the choice, and the counts offered and a list filled in up to a
  parameter need an end.
