---
id: decision-30
title: >-
  Stage 3 reads the paths to a site merged by equal states, at most 512 distinct states at an
  instruction, superseding decision-27 D8
date: '2026-10-18 20:00'
status: accepted
---
## Context

ATL-95. Decision-27 D8 read at most 64 paths from a function's entry to a watched site, one by
one, and refused the site with more as `too-many-paths`. Stage 3's regeneration refused 97 sites on
PS4 11.00 and 138 on PS5 7.00 so. Most such functions branch many times without touching the
argument registers, so their paths give few distinct states.

Measured on the owner's store before the change, over every refused site (each distinct image
once):

| | PS4 11.00 | PS5 7.00 |
|---|---|---|
| refused as too-many-paths | 97 | 138 |
| paths 65–128 | 20 | 20 |
| paths 129–1024 | 33 | 52 |
| paths 1025–65536 | 18 | 41 |
| paths 65537–2^24 | 12 | 11 |
| paths over 2^24 | 14 | 14 |
| the most paths | 294107480064 | 9983464078049280 |
| distinct states at the site: 1 / 2–4 / 5–16 / 17–64 / over 64 | 10 / 43 / 34 / 8 / 2 | 23 / 61 / 38 / 15 / 1 |
| read with at most 64 distinct states at any instruction | 92 | 128 |
| … at most 128 | 96 | 133 |
| … at most 256 | 97 | 135 |
| … at most 512 | 97 | 138 |

Each refused site is read in at most about 20 ms at the limit it needs.

The owner accepted the limit of 512 over the task's 64 on 2026-10-18.

## Decision

1. **The walk.** The function is walked once in address order, every edge going forward as
   before (decision-27 D7's edges, one rule for the enumeration and the walk: atlas-probe's
   `paths::Edges`). At each instruction that leads to the site, the distinct states it is reached
   in are kept (K3b and K3c's `State`, compared whole), each with how many paths give it; two paths
   that reach an instruction in equal states go on as one. The site's arguments are read from the
   states that reach it, each value and reason counted by the paths of its states.
2. **The same readings.** Where the enumeration ran, the walk gives the same states with the same
   path counts, so the same values and counts. A test over the synthetic modules (every instruction
   of every function) and a store test (every watched site and syscall the enumeration read) hold
   the two equal; a control that takes every state as one makes them differ.
3. **The limit** is on distinct states at one instruction: `STATE_LIMIT` = 512, the smallest power
   of two that reads every site the measurement found refused, on both platforms. More is
   `not_read: too-many-states` with `limit` 512. The task proposed 64; 64 leaves 5 sites unread on
   PS4 and 10 on PS5, and 512 costs at most about 20 ms a site.
4. **`paths`** counts every path, with no bound but a count's: a site reached by more than
   2^64 − 1 paths is `not_read: too-many-paths` with that `limit`. The validator no longer bounds
   `paths` by 64.
5. **The enumeration** (`paths::paths_to`) stays in atlas-probe as the reference the walk is held
   to, read only by those tests. The scan reads the walk alone.

## Consequences

- Decision-27 D8 is superseded. The `kernel` digest moves, and only it: measured/'s kernel files
  are regenerated once.
- Before and after, the sites not read for their paths (from the regeneration of ATL-95/96/97):
  PS4 11.00 97 → 0, PS5 7.00 138 → 0.
- A site's `paths` may now exceed 2^53, which a reader holding numbers as doubles cannot hold
  exactly.
- docs/measure.md and docs/kernel-summary-schema.md name `too-many-states` and its limit.
