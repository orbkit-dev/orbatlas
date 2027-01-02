# The klog cut, and the console's user id

A console run's klog (`hardware/<run>.klog`, ps4-abi decision-9) is cut from the raw capture the
owner's klog client saved: the lines `first..=last` of the capture that carry the harness's mark
(`<118>sce.`, `<118>stamp `, `<118>run.`), byte for byte, **but for the console's user id**, which
the cut replaces with the token `<user>` (ps4-abi ABI-167: the data is public, and the id is the
owner's). `atlas_measure::hardware::cut` is the cut; `verify_raw` holds every klog to it, so a klog
is what its capture holds under this rule, byte for byte.

## The rule

Three forms, as the harness and the console's shell print the id, and nothing else (decision-14):

1. **Decimal, or `0x` hex.** The number right after the words `user id ` (scePadInit's line:
   `scePadInit rc 0x00000000, user id 1592597760, handle …`, or a record's `reads_as: "user id
   0x…"`). A negative number (-1, no user) is not an id, and no other number on the line (a handle,
   an rc) is touched, whatever its digits.
2. **The shell's line.** The hex digits right after `userId = ` (`ActiveUserChanged : From :
   [BLUE(userId = …)]`), which a record quotes as corroboration.
3. **The login list.** A dump row (`<4 hex digits>: <bytes>`) of a tag whose target in the run's
   record is `sceUserServiceGetLoginUserIdList`: each int32 at an offset that is a multiple of 4,
   inside the extent the tag's last `wrote [first, end)` line states (the whole row where none was
   stated), that is neither `ff ff ff ff` (-1, no user) nor a fill (`aa aa aa aa`, `55 55 55 55`).
   Its four bytes become one `<user>`.

Forms 1 and 2 are `atlas_format::hardware::mask_text`, applied to every line of the cut; form 3 is
`atlas_measure::hardware::mask_user_ids`'s, for the dumps. A klog already masked is its own mask.
The rule never reads the id's value, so it masks another console's id as it masks this one's.

## The records and the ingest

- A person's record (`hardware/<run>.json`) writes the id as the cut does: a corroboration keeps its
  claim, its `bytes` `<user>`, its `reads_as` `user id <user>`, and its quoted shell line with
  `userId = <user>`. `verify_raw` holds a quote to the capture's line with forms 1 and 2 applied.
- In a dump, `<user>` stands for four bytes the call wrote whose value is not kept. The extents are
  the harness's own lines and do not change; a masked byte is never a hole, and is equal only to a
  masked byte (a corroboration's `<user>` matches the dump's `<user>`). `first_fill_dump` in
  measured/<platform>/hardware keeps `<user>` in their place. A stepped dump holds none.
- The ingest refuses a record that holds an id unmasked, a klog that is not its own mask, and a
  `<user>` in the dump of a tag that is not the login list. The validator refuses a
  measured/<platform>/hardware file with an id in any string, and a dump with any word that is neither two hex
  digits nor `<user>`.

## Cutting

`atlas-cli ingest-klog --cut-from <dir of raw captures>` cuts every klog under hardware/ again from
the capture its record's `raw_capture` names (held to its sha256 first), writes it beside the record,
holds it to the capture as `--raw` does, and ingests. Before it writes the first klog, every record
has to say the platform whose directory it lies in, and every cut has to parse. Where one does not,
nothing is written, the klogs that were there stay, and the message gives the line's number in the
capture without its text, because the line may be another process's. The raw captures live in the store
(`<store>/hardware/`) and are never published or copied into a repository.

A log with a mark of its own (`mark` in its record,
[hardware-schema.md](hardware-schema.md#numbers-beside-what-a-person-did-or-saw)) is cut the
same way, with that mark in place of the harness's: the lines `first..=last` that carry `<118>` and the
mark, or `<118>stamp `. Its klog has the lines as the program printed them, so this cut drops two
things in front of each, and only there: the time the recorder wrote (`08:00:01 ` or
`08:00:01.000 `), and the tag `<118>`. Nothing after them is dropped. A line that has the tag and the
mark behind anything else is kept whole, and such a klog does not parse, so it is not written. Forms 1
and 2 are applied to every line, and the log has no dump, so form 3 has nothing to do.

### A run on a PS5

The log of a PS5 has no tag `<118>`: a program's line stands right after the time that the recorder
wrote. Where the record says `"platform": "ps5"`, the cut keeps the lines `first..=last` that begin
with `sce.`, `run.` or `stamp ` after that time, and drops the time alone. A line that holds one of
them further on is the console's, not the program's, and is left out. On a PS5 the tag `<118>` stands
before the lines of other processes, so a klog of a PS5 that has it anywhere is refused. The three
forms above hold for it unchanged.

Another program whose own lines begin with one of these words is not told apart by the cut. Read a
new klog before it is published.

Where a record with a mark of its own has a `raw_capture` that is `null`, `--raw` and `--cut-from`
leave its klog alone and name it.
