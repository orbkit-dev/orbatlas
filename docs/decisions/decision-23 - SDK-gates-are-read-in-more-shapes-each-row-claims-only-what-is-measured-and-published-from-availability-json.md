---
id: decision-23
title: >-
  SDK gates are read in more shapes, each row claims only what is measured, and they are published
  from availability.json
date: '2026-10-12 09:30'
status: accepted
---
## Context

ATL-60's survey (2026-10-11, ~/src/orbkit-dev/.research/atl-60-sdk-branches.md) found 846 call
sites of sceKernelGetCompiledSdkVersion in the 11.00 store. Only 98 of them are in the one shape
gates.rs reads (`lea rdi,[slot]; call; cmp [slot],imm; jcc`), and measured/ holds 8 gated exports.
The owner settled each proposal, 2026-10-12 (E1–E8 in
~/src/orbkit-dev/.ui-design/decisions-2026-10-12.md).

## Decision

- **Shapes, in stages.** First a gate reached through a tail jump and at more than one call level
  (closing libSceAppContent, AudioOut's Open*, MsgDialogOpen). Then setcc/cmov, an instruction
  between the load, the cmp and the jcc, and the pointer kept in a register. Last, the value cached
  in a global and compared later, and the switch.
- **A row claims only what is measured.** Each row states its reading kind and, for an arm the
  probe never ran, "not run". It never claims behaviour. Each arm carries only the measured facts:
  floor, syscalls, stub_calls, end.
- **A gate whose arms differ in nothing measured keeps its callers** (owner, 2026-10-12): each
  site counts toward every arm, and the record's ceilings are made from all of them. Where the arms
  differ in a measured fact (sceKernelGetModuleList), ps4-abi ABI-121's rule stays: a site counts
  only toward the arm its image's SDK selects. The depth bound of six calls, and reading a gate from
  the code whether or not the run reaches it (ATL-60.1), are the owner's too (2026-10-12).
- **A statically linked copy is one entry** (sce::Json in libSceJson2 and 15 images): the code is
  listed once, with every image that carries it.
- **A gate reached by no export** is listed apart, as unreachable from an export, never on a
  function's page.
- **Firmware and console-model checks** (sceKernelGetSystemSwVersion, sceKernelIsNeoMode) use the
  same schema with a kind field, in their own lists.
- **Publishing.** availability.json, extended with kind, how reached, the condition and the upper
  arm, is the source. The site has an "SDK gates" page per platform linked from each function; the
  man page has one sentence; the header has at most a comment pointing at the site.
- **Row.gated** reaches atlas-api: a "gated" filter in the queue and a line on the step card.
- **Console runs at a chosen SDK** are in scope, built through orbsdk and run by the owner: a
  payload just below and at the threshold. The first list is sceKernelGetModuleList (the control),
  sceSaveDataInitialize*/Terminate, sceNetCtlGetInfo, sceSystemServiceParamGetInt,
  sceAppContentInitialize and sceMsgDialogOpen/ProgressBarSetMsg. The same runs settle which of
  PS5's process-param words is the SDK (decision-20).

## Consequences

- Each stage of shapes moves the measuring digest; measured/ is generated again after each.
- ATL-60 is split into tasks per point.
