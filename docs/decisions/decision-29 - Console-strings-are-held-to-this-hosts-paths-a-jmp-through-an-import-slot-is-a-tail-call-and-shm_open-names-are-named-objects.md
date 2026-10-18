---
id: decision-29
title: >-
  Console strings are held to this host's paths alone, a jmp through an import's slot is a tail
  call, and shm_open's names are named objects
date: '2026-10-18 18:00'
status: accepted
---
## Context

Stage 3's regeneration (ATL-88.27, K3k) raised three questions that no decision answered. The owner
took every recommendation on 2026-10-18.

- **Q-A.** The site's leak filter (ps4-abi decision-34) refuses a host's path, found by this host's
  own paths and by generic needles such as `/tmp/`, `/home/` and `/Users/`. The kernel summary now
  publishes strings read from console images: device paths, sysctl names and the names of named
  objects. A console's own `/tmp/…` names tripped the generic needles, three on PS4 and six on PS5,
  and every site and parity test that generates from the reference failed.
- **Q-B.** Under decision-27 D7, a function with any indirect jump is not read. A tail call
  through an import's GOT slot (`jmp [rip+slot]`) counted as an indirect jump, although its target
  is the import the slot names.
- **Q-C.** The plan's K3j rule 2 put `shm_open`'s names among the devices. They are also listed
  under named objects.

## Decision

1. **Q-A, console strings.** A string that the kernel summary publishes because it was read from a
   console image is held only to this host's own paths (`host_paths`: the store, the working
   directory, the scratch directory). It is not held to the generic needles, because a console's
   `/tmp/` is Sony's path, not the owner's. Every other text of the site stays under the full
   filter. There is one filter, which is told which needles apply to which text.
2. **Q-B, a tail call through a GOT slot.** A `jmp` through an import's GOT slot, or through a data
   word that its relocation fills, is a tail call. It leaves the function, as a jump to a PLT entry
   does, and it is not an indirect jump under D7. A `jmp` through a register or a computed table
   stays an indirect jump.
3. **Q-C, shm_open's names.** They are named objects only. They are not devices, and the devices
   table and its counts leave them out.

## Consequences

- ATL-88.27 (K3k) builds all three. Point 2 moves the `kernel` digest only, so measured/ is
  regenerated again, its kernel files alone.
- docs/measure.md says what point 2 changes in `not_read`, and docs/kernel-summary-schema.md says
  what point 3 changes in `devices`.
