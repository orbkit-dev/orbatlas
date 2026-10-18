---
id: decision-27
title: >-
  Stage 3 of the kernel interface scan reads the arguments of a hand-written
  watched table, path by path, and refuses what it cannot read whole
date: '2026-10-18 06:46'
status: accepted
---
## Context

ATL-88 maps the kernel interfaces that Sony's system libraries use: syscalls, ioctls, device paths,
sysctls and IPC names. The sibling project openprospero needs this map. Stages 1 and 2 are on main.
Stage 2 is the kernel kind of decision-26: the stubs, the stub calls and the imports of each image.

Stage 3 reads the arguments given at each call to a watched function, for example open's path,
ioctl's command or a sysctl's MIB. The plan (`.research/kernel-interfaces-plan.md`, sections 4 and
5) left decisions D3–D10 to the owner. D1 (where the summary lies) was settled in stage 1. D3 and D4
(where the kernel records lie) were settled by decision-26, and by the owner's note on ATL-88 of
2026-10-18, which puts the images that no measured library reads in
`measured/<platform>/images/<image>/kernel.json`.

The owner took every remaining recommendation on 2026-10-18.

## Decision

1. **D5, string prefixes.** K3i lists every string of an image that starts with a listed prefix,
   with the instructions and data words that refer to it. The list is `/dev/` only for now. A new
   prefix is one line of the table and moves only the `kernel` digest.
2. **D6, the watched table.** The table is the one in section 4.6 of the plan, written by hand in
   `crates/atlas-measure/src/kernel/watched.rs`:
   - The libc rows take their argument positions from FreeBSD's manual pages at the pinned
     `freebsd-11` commit, and each row names its page: `open`, `_open`, `openat`, `ioctl`, `sysctl`,
     `sysctlbyname`, `sysctlnametomib`, `mmap`, `mprotect`, `shm_open`, `shm_unlink`, `sem_open`,
     `sem_unlink` and `socket`.
   - The `sceKernel*` and `scePthread*` rows read positions 0–5 as whatever is established
     (`Any`). They never write a prototype that nobody measured into measured/.
3. **D6b, forwarders.** A measured forwarder (sceKernelX whose measured callee is `x`) never adds a
   row by itself. Rows are added to the table by hand. A forwarder may be shown as a candidate.
4. **D7, indirect jumps.** A function with any indirect jump is not read
   (`not_read: indirect-jump` at it), because its paths cannot be said to be all of them. The
   summary counts these sites, so the gap shows.
5. **D8, paths.** At most `PATH_LIMIT` = 64 paths are read from the function's entry to the site,
   else `not_read: too-many-paths`. No loop is gone around. The limit is revisited after the first
   scan, from the count of refused sites.
6. **D9, a store wider than an entry.** When an int-array reading finds a slot that is wider than
   one entry and covers whole entries, the slot is split into its entries, little-endian. An example
   is clang's single 64-bit store of a two-entry MIB. The bytes are known, so this is a measurement.
   A slot that covers part of an entry stays `entry-not-stored`.
7. **D10, a constant where a call's result is expected.** A `from-call` position that holds a
   constant is recorded as that constant (an `integer` value at the position's width), not as not
   established. An example is mmap's fd -1.
8. **One successor rule.** `values/walk.rs` keeps its own successor rules in stage 3. Moving it onto
   `form::flow` changes values.json, so it is a separate task after stage 3, with its own
   regeneration.
9. **PS5.** The same table holds on both platforms. On PS5 the section's `assumes` says that the
   prototype is FreeBSD's as expected and not established (decision-20).
10. **Who.** Every piece of stage 3, including those the plan marks `model`, is built by Claude
    agents. No local-model contracts are written for it.

## Consequences

- ATL-88.15 is done by this decision.
- ATL-88.20 finishes the plan, pieces K3e to K3l, with D9 and D10 written into K3e's rules. K3a–K3d
  may start.
- Stage 3 is one batch with one regeneration of measured/, and moves only the `kernel` digest unless
  a base module has to change.
- A task for moving `walk.rs` onto `form::flow` is created when stage 3 is merged.
