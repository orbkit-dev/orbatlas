---
id: decision-28
title: >-
  The images no library reads are named by their file, and stage 3 refuses what
  it cannot read as one value
date: '2026-10-18 07:51'
status: accepted
---
## Context

ATL-88 AC #2 gives a kernel record to every image of the store. The images that no measured library
reads go in `measured/<platform>/images/<image>/kernel.json` (owner's note on ATL-88, 2026-10-18).
Building that raised four questions. Finishing stage 3's plan (ATL-88.20) left eight more, Q1–Q8 in
section 8 of `.research/kernel-interfaces-plan.md`. The owner took every recommendation on
2026-10-18.

## Decision

### The images

1. **Names.** An image's directory is its file name (`libSceFoo.sprx/`). Two images of one firmware
   with the same file name are each named by their path below the firmware, with `/` written as `+`.
   orbdata's `.gitignore` excepts `measured/*/images/*/` from its `*.sprx` rule.
2. **Which images.** "No library reads" means that no library's `kernel.json` holds the image's
   record. System images and variants (`libkernel_sys`, `*ForNeoMode`, `*_web`) get their own
   `images/` files when no library's `kernel.json` holds them, even if a library reads them for
   other facts.
3. **An image of the other platform** (PS5 7.00's `store.prx`, a PS4 image) gets no record and is
   noted only. The platform's own dump has its own images.
4. **Order.** The images branch was merged and orbdata was committed before stage 3. Stage 3 has its
   own single regeneration.

### Stage 3

5. **Q1, an address where an integer is expected.** An integer or from-call position that holds an
   image or frame address is not established, with the new reason `an-address` and the address in
   `about`.
6. **Q2, an inline syscall number at or above 0x80000000.** It is not established, with the new
   reason `not-a-number`.
7. **Q3, the positions of an `Any` row in the summary.** The summary shows as many positions as
   names/ declares parameters for the function. When names/ declares none, it shows all six, marked
   "not declared".
8. **Q4, the summary's schema.** Stage 3 moves the summary to `orbatlas-kernel-summary/2`. openprospero
   moves once, together with decision-26's layout.
9. **Q5, K3l (an fd kept in a global).** Not built in stage 3. It is a separate task after stage 3.
   One store into an unexported global is not enough evidence.
10. **Q6, an array copied onto the stack from a constant pool by a vector store.** For now it reads
    `entry-not-stored`. It is revisited if the scan finds many such sites.
11. **Q7, a prefix string that starts inside another string** (merged tails). K3i lists it only when
    something refers to its address.
12. **Q8, a load of part of a wider slot into a register** stays `load`. D9's split (decision-27)
    applies only to an int-array reading.

## Consequences

- ATL-88 AC #2 is done, merged as 8e53657, with orbdata at 36f9d3e.
- ATL-88.22 (K3e), ATL-88.24 (K3h), ATL-88.25 (K3i) and ATL-88.26 (K3j) may start once their
  dependencies are met. Their rules carry points 5–12.
- ATL-88.28 (K3l) waits until after stage 3.
- The owner tells openprospero about `orbatlas/2` (decision-26) and `orbatlas-kernel-summary/2`
  together.
