---
id: decision-31
title: >-
  Functions are identified by their code across images: the same code measured
  in a kind of its own, similar code only proposed
date: '2026-10-19 08:50'
status: accepted
---
## Context

The owner asked on 2026-10-18 for known functions to be recognised as parts of other, unrelated
code. libkernel's `scePthreadMutexLock` calls an internal function with no export, and the same
libc and libthr code is linked statically into many images. The plan
(`.research/function-identity-plan.md`, local) splits the work into levels:

- **Level 0:** an internal alias in one image.
- **Level 1:** a whole function copied into another image.
- **Level 2:** the same function compiled differently.
- **Level 3:** a function inlined into another.

The plan's measurement, which masked relocations, rel8/rel32 and RIP displacements in each
`.eh_frame` extent, is the go:

- Functions of 64 bytes or more whose body equals an export of another module:
  - PS4: 5,494 (3,607 also equal in their named callees), 3,186 distinct exports.
  - PS5: 8,195 (5,621), 4,808.
- About 80% of all matches are bodies under 16 bytes.
- The case that started it, `fn_31b40` against `pthread_mutex_lock`, is level 2 (a score of 0.888,
  with the next candidate at 0.858), not a copy.

The owner took every recommendation of the plan's section 9 on 2026-10-19.

## Decision

1. **Q1, where it lives.** A new kind `identity`, one file per library and one per image (the
   shape of decision-26 and decision-28), with its own digest group. It records relations between
   functions, never fingerprints. Its size is measured before the regeneration and the layout is
   revisited only if it is far above the plan's estimate.

   **Revised on 2026-10-19 (layout (e)).** A3 measured the files at about 900 MB on PS4 and 168 MB
   on PS5, because each member of a template or stub family repeated the whole family. The owner
   took layout (e):
   - Each class is written once per platform, in `measured/<platform>/identity/classes.json`: the
     class id, its members (image, address, NIDs) by level against the class's first member.
   - Each library's and image's `identity.json` gives, per function, its class id, and its level
     and `differs` against the class's first member where it is not identical.
   - Differences between two other members are not written; the app derives them when needed.
   - `same-instructions` stays. Measured size: PS4 13.8 MB in 413 image files plus a 1.9 MB class
     file, PS5 12.1 MB plus 2.0 MB.
   - The class file is a new file of measured/ beside decision-26's layout. It is part of the
     identity kind and carries its digest.
2. **Q2, the floor.** Functions of at least 16 bytes and 4 instructions are listed. Shorter ones
   are counted by bucket. The floor is a constant named in the method text.
3. **Q3, names.** A match never backs a name by itself. A name comes from the person's `reading`,
   and the match is shown as evidence. A `same-code` source kind is a later decision, if labelling
   static copies by hand proves slow, and never for a match below `identical`.
4. **Q4, data references.** Strings compare by content, in memory, never written. Any other data
   reference keeps a match at `same-references`, with the offsets listed. A global is never the
   same across images.
5. **Q5, caller corpora.** Firmware images first. The corpora (titles, npxs) come later as a
   corpus kind, after the PS4 callers' exports with no `.eh_frame` extent are looked at.
6. **Q6, static copies in the gates.** ATL-60.4 reads the identity kind for decision-23's one entry
   per static copy, at `identical` only. Copies at `same-references` stay separate entries, with a
   note.
7. **Q7, PS4 and PS5.** Equal code on both platforms is shown only in the take across platforms
   (decision-20), computed by the app, and never written to measured/. A take stays a person's
   step. Since atl-107.73 (approved by the owner on 2026-12-27) the read-only MCP tool `code_pairs`
   shows it too: it writes nothing, and a take stays a person's step.
8. **Q8, level 2.** Candidates are not measured. Their code is in no digest group, and they are
   never presented as a measurement.
9. **Q9, level 3.** No code before level 2 is built. A scratch study on synthetic pairs and one
   count over the store come first, then a decision.
10. **Q10, Mono AOT.** Mono's AOT images, whose exports have no `.eh_frame` extent, are left out of
    the export index. Reading Mono's method table is a research task of its own.

## Consequences

- Stage A of the plan (A0–A7) may be built. A8, a label from a match, waits on point 3's later
  decision.
- Stage B (level 2 candidates) follows A, and stage C (level 3) is a scratch study after B.
- Its tasks are created when the owner says so.
