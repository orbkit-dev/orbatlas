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

## Known values

A dump says which bytes a call wrote. It does not say where one field ends and the next begins. A
value that somebody knew without reading the dump does: where the dump holds it, a field begins. A
run's record gives such values in two lists.

`corroboration` names one value of one observation each:

```json
{"tag": "mod1", "offset": 264, "bytes": "00 40 1a 00 00 00 00 00", "reads_as": "0x1a4000",
 "matches": "where the kernel says the mapping begins", "source": {"dump": "query", "offset": 0}}
```

`source` has one of these forms, and `ingest-klog` holds the value to it:

| form | the value is known from |
|---|---|
| `raw_line`, `text` | the line `text` of the raw log, which holds the value as a whole word |
| `klog_line`, `words`, `minus` | what line `klog_line` of the run's klog says after `words`, less what it says after `minus` |
| `dump`, `offset`, `width`, `minus` | `width` bytes at `offset` of the dump of another function's call, less those at `minus` |
| `image`, `sha256`, `reads` | the file a module was loaded from: `file_name`, `segment_size[k]` (in whole pages), `segment_count` or `dynamic_data` |
| `harness` | what the program's author says. It is shown and proves nothing |

`minus` is optional, and so is `width`, which is that of `bytes` where it is left out. A line that is
quoted is one of text: a row of a dump, an extent or a fault is the result itself, of whatever call,
and is refused. The time and the level that a line begins with are not what it says. A line printed after the call may repeat the dump, so such a source carries `after_the_call`. The file of a
module is the owner's and is never published: the record has its path, its sha256 and the value, and
`ingest-klog --raw` holds them to the file in the store.

`expected` names a word of the lines `<tag>: expected: …` that a program prints before its calls. It
is read for every valid call of the function, so that none is chosen for agreeing:

```json
{"function": "synthQuery", "arg": 1, "word": "start", "plus": "length", "offset": 8, "bytes": 8}
```

`bytes` is the width of a number and `text: true` stands for text, which ends at a comma or a
semicolon. `plus` adds the number after another word. The value follows the word after a space, `=`
or `:`. A line without the word expects nothing, and the observation lists the word in
`expected_not_said`, so that a reader sees which calls it was not read for. A line that has it and
disagrees with the dump refuses the record, unless `except` gives the tag and a
reason; the observation then says so in `expected_left_out`.

### `known` of a structure

`ingest-klog` writes what the values show, by offset, and the validator computes it again from the
observations (`known-disagrees-with-observation`):

```json
"known": [{"offset": 0, "values": [{"run": "…", "tag": "…", "kind": "integer", "bytes": "03 00 00 00",
            "reads_as": "0x3", "source": {…}}, …],
           "proved": {"values": 2}, "widths": {"integer": [1, 2, 4]}}]
```

`proved` says why a field begins there. One of these is enough:

- `values`: that many different values, none of them 0, are known at the offset. Two are different
  where a byte that both hold differs. A number written once with 2 bytes and once with 1 is one
  value, and so is one seen in two calls.
- `stretch`: at least two known values of one observation touch each other, and together have at
  least 3 bytes that are not 0. A value that is itself 0 ends a stretch, and a value refused for
  another reason below is of none.

Where a value ends is what its record says. A number that ends in zeros reads the same with fewer
bytes, so it may touch the next value only by the width that a person gave it. `given_widths` of a
stretch lists such values where the proof needs them, and every text about the field says that it
rests on them.

Without `proved`, `why_not` gives the reason. Two values of which one begins inside the other show no
field, nor do values of two kinds, nor integers that no one width reads. A value of a void observation, of a run whose control failed, or of a masked user id is no
known value.

`widths` are those the field may have. For an integer they are the widths at which every value known
there reads the same, up to the next field that is shown. For text and bytes, `between` gives the
most bytes a value filled and the most that may still be of the field. Where only one width is left,
the width is shown too; otherwise only the begin is.

### What a known value lets a person do

An offset with `proved` is one where a field may begin, beside those where an access, a write of the
console or an input begins. `atlas_choices::begins` holds all of them, and `check`, the points an
editor splits at, the progress and the generated header ask it. A named field is refused where:

- nothing shows that a field begins at its offset (`field-not-at-an-access-start`); a value known
  there that proves nothing is named with its reason;
- another field is shown to begin inside it (`known-value-inside-a-field`);
- its width is none of `widths` (`width-against-a-known-value`);
- a known value alone shows its begin, and an access of the code crosses it
  (`access-across-a-known-value`). A clear and a piece of a copy cross no field.

Every text about a known value says that the call returned it. None says that the library's code
accesses the field.
