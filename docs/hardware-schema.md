# `measured/ps4/hardware/<lib>.json`: what orbatlas adds to the format

The format of a console's runs (`hardware/<run>.json` and `.klog`, or a directory a run was recorded
in) and of the file `atlas-cli ingest-klog` makes of them, schema `ps4-abi-hw/1`, came from ps4-abi,
whose `docs/hardware-schema.md` describes it as it was when orbatlas took it over: the runs, their
controls, the extents, the floors, the void results and the stepped runs. This page says what changed
since. The executable form is atlas-measure's `hardware`, which reads the runs, and atlas-format's
`hardware` and `validate::hardware`, which both compute and refuse by.

## A size with an input

Some calls want a value in the structure before they are made, mostly its own size at +0. The
program leaves those bytes out of its fills, so the two fills cannot say whether the call writes
them. The record declares them:

```json
"input": {"offset": 0, "bytes": 8, "why": "the size the call wants", "value": "60 01 00 00 00 00 00 00"}
```

`value` is optional: what the program set, as many bytes as the input has.

The structure has a size where every observation's calls returned 0 and wrote the same bytes, and
all end at one place. Where no input is declared, what was written begins at +0. Where one is, it
begins at +0 and what was written begins exactly where it ends: one byte between the two is of
neither, so such a run gives no size. Runs whose inputs differ, or of which one alone has an input,
give no size either: they do not agree on what the call writes. The file says which bytes
are the input's:

```json
"size": {"bytes": 352, "input": {"bytes": 8, "after": "cleared"}, …}
```

`after` is what the dump after the call holds there: `kept` as the program set it, `cleared` to 0,
or `changed`. It is left out where no run declares a `value`, or where the runs differ. `written`
lists what the call wrote, so it begins after the input. The validator computes `size.input` from
the observations again (`input-disagrees-with-observation`).

The input is a field of the structure: a field may begin at +0 and where the writes begin, and none
lies across that line (`field-across-the-input`).
