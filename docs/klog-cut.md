# The klog cut, and the console's user id

A console run's klog (`hardware/<run>.klog`, ps4-abi decision-9) is cut from the raw capture the
owner's klog client saved: the lines `first..=last` of the capture that carry the harness's mark
(`<118>sce.`, `<118>stamp `, `<118>run.`), byte for byte, **but for the console's user id**, which
the cut replaces with the token `<user>` (ps4-abi ABI-167: the data is public, and the id is the
owner's). `atlas_measure::hardware::cut` is the cut; `verify_raw` holds every klog to it, so a klog
is what its capture holds under this rule, byte for byte.

## The rule

Two forms, as the harness prints the id, and nothing else:

1. **Decimal.** The number right after the words `user id ` (scePadInit's line:
   `scePadInit rc 0x00000000, user id 1592597760, handle …`). A negative number (-1, no user) is not
   an id, and no other number on the line (a handle, an rc) is touched, whatever its digits.
2. **The login list.** A dump row (`<4 hex digits>: <bytes>`) of a tag whose target in the run's
   record is `sceUserServiceGetLoginUserIdList`: each int32 at an offset that is a multiple of 4,
   inside the extent the tag's last `wrote [first, end)` line states (the whole row where none was
   stated), that is neither `ff ff ff ff` (-1, no user) nor a fill (`aa aa aa aa`, `55 55 55 55`).
   Its four bytes become one `<user>`.

A klog already masked is its own mask. The rule never reads the id's value, so it masks another
console's id as it masks this one's.

## What it does not do yet

- The ingest of a masked klog: a `<user>` in a dump row is not a byte, so `ingest-klog` refuses such
  a klog, and a facts file does not yet say where an id was masked. ps4-abi's klogs predate the rule
  and are ingested as they are; masking them changes `log_sha256` and the list's `first_fill_dump`
  in `measured/hardware/`, and the run records a person wrote (`hardware/<run>.json`) quote the id
  in `corroboration`. Both are orbdata's to change (ATL-5.7's notes).
