---
id: decision-14
title: >-
  A console's user id is masked in the cut, in a run's record and in
  measured/hardware; a masked dump group ingests as four written bytes of
  unknown value
date: '2026-10-01 19:13'
status: accepted
---
## Context

orbdata is to be published, and its run records and klogs held the owner's console's user id: the
decimal scePadInit prints, the int32s of sceUserServiceGetLoginUserIdList's list, and the shell's
`ActiveUserChanged ... userId = <hex>` line that six records quote as corroboration, with `bytes`
and `reads_as` that spell the id. ps4-abi ABI-167 and ATL-5.7 wrote the cut's rule
(docs/klog-cut.md), but a masked dump did not ingest, and the records were left as they were. On
2026-10-01 the owner delegated the choice ("Zrób tak żeby było dobrze"), and the coordinator made
it as below.

## Decision

- **A masked dump group ingests.** In a dump, `<user>` stands for four bytes written by the call
  whose value is not kept: the extents are the harness's own and unchanged, a hole is never one of
  them, and a dump the files write (`first_fill_dump`) keeps `<user>` in their place. A fill
  comparison holds `<user>` equal only to `<user>`. The hardware schema and atlas-format's validator
  accept exactly that token, and refuse any other word that is not two hex digits. A stepped dump
  holds none.
- **Mask, do not drop.** A person's corroboration keeps its claim with its value masked:
  `bytes: "<user>"`, `reads_as: "user id <user>"`, and the quoted shell line with
  `userId = <user>`. The cut's text rules gain that third form (the hex after `userId = `) and the
  `0x` spelling of the first (`user id 0x…`); `verify_raw` holds a quote to the capture's line with
  the same rules applied.
- **Nothing holds an id unmasked.** The ingest refuses a record that quotes one, a klog that is not
  its own mask, and a `<user>` in a dump whose tag is not the login list; the validator refuses a
  measured/hardware file with one in any string. So nothing generated from the data (headers,
  manuals, the site) can carry one.
- `atlas-cli ingest-klog --cut-from <raw dir>` writes every klog as the cut makes it from the raw
  capture its record names. The raw captures stay in the store, never in a repository.

## Alternatives

- Drop the six corroborations: no id left, but the runs lose the evidence that the list's first
  int32 is the active user.
- Keep the ids unmasked and never publish hardware/: orbdata could not be public whole.

## Consequences

- The published data cannot check the id's value, only that the masked bytes are where the shell's
  user is claimed to be: whoever holds the store can (`ingest-klog --raw`), nobody else.
- Masking changes `log_sha256` and `first_fill_dump` in measured/hardware; every extent, floor and
  hole stays as it was.
- Until orbatlas's reference pin moves to orbdata (ATL-9.6), the tests that read ps4-abi's klogs
  and records mask them as the cut does first.
- Reversed if the owner chooses to publish raw ids.
