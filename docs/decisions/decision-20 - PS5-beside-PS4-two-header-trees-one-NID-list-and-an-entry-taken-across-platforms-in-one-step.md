---
id: decision-20
title: >-
  PS5 beside PS4: two header trees, one NID list, and an entry taken across
  platforms in one step
date: '2026-10-11 10:50'
status: accepted
---
## Context

The owner dumps PS5 firmware (2026-10-11) and orbabi will serve both consoles. ps4-abi settled the
data's shape in decision-29 (platform, firmware and caller SDK as dimensions of the data;
`measured/ps5/`, `names/ps5/` with `from: "ps4"`, `include/prospero/`, one generator run per
platform, no platform guards) and decision-31 (PS5 titles are callers of PS5 modules only); neither
was carried into orbatlas, and the code is PS4-only (survey of 2026-10-11). The owner, 2026-10-11:
most basic headers will be the same on both, so an entry must move from PS4 to PS5 easily, and the
other way: "Jeżeli coś sprawdzę na ps5 to powinienem móc to przyjąć też na ps4 jednym klikiem".

## Decision

- **ps4-abi decision-29 and decision-31 hold in orbatlas,** with what follows.
- **Two trees.** `include/orbis/` and `include/prospero/`, each with its own `availability.json`,
  `types.h` and `kernel_error.h`; nothing of PS5 includes `orbis/`, and nothing is inherited without
  a measurement or a person's choice. Man pages are two trees, `man/orbis/` and `man/prospero/`. The
  site has one page per function, with a section per platform where the NID is on both.
- **One NID list.** PS5 hashes names into NIDs as PS4 does: the PS4 list (ps4libdoc and names/) names
  a PS5 NID. A PS5 NID no list names is the person's to find; guessing one is a later task.
  zecoxao/sce_symbols (pinned in pins.toml at a commit, as ps4libdoc is) is a second list for both
  platforms: a name from it is proposed only where its hash is a NID the image exports, with the
  commit and the hash as its source; the list itself is never redistributed (it carries no
  licence), only the names that hash to an export. Owner, 2026-10-11. This
  is checked on the first dump: a name of the list hashing to a NID the PS5 image exports.
- **An entry taken across platforms in one step.** An entry settled on one platform (prototype,
  documentation, structures) is offered on the other where the same NID is exported; the person
  takes it in one step, and it is recorded as taken from the other platform (decision-29's
  `from: "ps4"`, and its mirror from PS5 to PS4), its sources kept. A measurement on the platform
  that takes it that disagrees refuses it, as any measurement refuses a choice.
- **One project, both platforms.** A project holds PS4 and PS5 side by side (one orbdata: measured/ps5/,
  names/ps5/, annotations/ps5/). The top bar's context line switches the platform; a function opens on
  the platform chosen, with its measurements, code and names/; where its NID is on the other
  platform the step card shows that side and offers the take; the queue filters PS4 only, PS5 only,
  both. Each platform's firmware is fixed when it joins the project (spec 11.7); another firmware of
  a platform opens for reading only. The platform last chosen is the viewer's own state (spec 11.8).
  Owner, 2026-10-11.
- **FreeBSD 11 as the PS5 base is expected, not assumed.** Until the dump shows it (the syscall
  table, the kernel errors), PS5 carries no syscall table and no kernel error map.

## Settled after ATL-66 (owner, 2026-10-12)

- **A take is a copy.** `from: "<platform>"` records a whole copy of the other platform's entry,
  taken at that moment. A later change of the source entry never reaches the taking side by
  itself: the taking side says "the other platform's entry changed since it was taken" and offers
  taking it again. `check --ps4-names` stops filling a PS5 entry from PS4's. This replaces ps4-abi
  decision-29 §2b's reference reading.
- **`from` names the other platform** (`bad-from`, replacing `from-outside-ps5`), so a PS4 file
  may carry `from: "ps5"`.
- **What a take carries.** Every key but `ready`, `note`, `when` and `from`, with its sources; the
  taking side's `note` and `when` stay. It is offered for any entry that holds more than its name,
  marked when the entry is not ready on its own platform. One take counts as one unsaved edit.
- **A take sent from this side** (owner, 2026-10-12, ATL-73): where the other platform measures every
  fact the same and holds no entry of its own, this side offers taking the entry there in one click;
  an entry ready here is ready there too, the click being the owner's. Where a fact differs it is
  not offered. A take whose see also names a function the platform taken to does not
  declare yet is refused when it is made, and shows the person which function it depends on, to
  take there first (owner, 2026-10-12: "trzeba odmówić i pokazać userowi od której funkcji
  przeniesienia zależy"); the same of a take from the other side.
- **PS5's syscall numbers** are recorded as a measured fact at the exported NID whose stub makes
  the syscall, with no name and no arity; `kernel_arity` stays not established.
- **PS5's SDK word.** Which process-param word is the SDK (+0x10 or +0x14) stays unknown until a
  console run settles it (decision-23); a PS5 caller's SDK is "unknown" until then.
- **A dump whose words match no firmware row** is added at the firmware the owner typed, with a note
  that the table does not confirm it, shown in Project.
- **The other platform's C** in the PS4-vs-PS5 view is decompiled with this platform's names. A
  difference of a layout alone counts as a difference.

## Consequences

- Work: a PS5 image reader beside the PS4 one, measuring by platform, the platform through projects
  and the generator, the cross-platform take; tasks are made after the first look at the dump.
- The measuring digest moves with the PS5 reader; measured/ is generated again.
