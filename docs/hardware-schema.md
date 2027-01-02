# `measured/<platform>/hardware/<lib>.json`: what orbatlas adds to the format

The format of a console's runs (`hardware/<run>.json` and `.klog`, or a directory a run was recorded
in) and of the file `atlas-cli ingest-klog` makes of them, schema `ps4-abi-hw/1`, came from ps4-abi,
whose `docs/hardware-schema.md` describes it as it was when orbatlas took it over: the runs, their
controls, the extents, the floors, the void results and the stepped runs. This page says what changed
since. The executable form is atlas-measure's `hardware`, which reads the runs, and atlas-format's
`hardware` and `validate::hardware`, which both compute and refuse by.

## The platform of a run

A run is of one platform (atl-107.120). A PS4's lies in `hardware/`, and its record may leave
`platform` out. A PS5's lies in `hardware/ps5/`, and its record says `"platform": "ps5"`; a record
whose platform is not the directory's is refused, and so are two runs of one name, on whatever
platforms. What the runs give lies apart:

| a run on | goes to |
|---|---|
| a PS4 at 11.00 | `measured/ps4/hardware/<lib>.json` |
| a PS5 at 13.60 | `measured/ps5/hardware/<lib>.json` |
| another firmware | `measured/<platform>/firmware/<fw>/hardware/<lib>.json` |

The firmware is the record's, and the log has to print the stamp that the firmware table gives for
it (`firmware <version> (<number>), rc 0`). A log that prints another is refused, and a PS5's log
that prints none is too. A PS4's function is held to ps4libdoc's exports. A PS5's is held to
`measured/ps5/<lib>/core.json`, so its library is measured first. A dump of what a PS4's `neo` call
answers names no model of a PS5.

The log of a PS5 puts no tag before a program's line. Its klog has the lines as the program printed
them, without the time that the recorder wrote ([klog-cut.md](klog-cut.md#a-run-on-a-ps5)).

A run backs choices of its own platform and no other. `measured/ps4/hardware` is read for `names/`
and `measured/ps5/hardware` for `names/ps5/`, the header and the evidence name the file they took a
number from, and a source that cites a run of the other platform is refused
(`run-of-another-platform`, [names-schema.md](names-schema.md)).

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

## Numbers beside what a person did or saw

A program can print the number of one field beside what it asked the person at the console to do, or
beside what the person answered that they saw (atl-107.119). The number is the run's. What it means is
the person's: that they held the key they were asked for, or saw what they answered. A flat run's
record reads such lines with `values`, a name of the group → what is read:

```json
"values": {"lamps": {
  "function": "synthReadLamps", "library": "libSceSynth", "module": "/system/common/lib/libSceSynth.sprx",
  "arg": 1, "task": "synth-1", "offset": 8, "bytes": 4, "way": "returned", "word": "state",
  "lines": {"tag": "lamps", "begin": ["round 1, ", "round 2, "]},
  "person": {"after": "asked for", "until": ":"},
  "seen": {"RED": {"tag": "red", "did": "turned the red lamp on"},
           "GREEN": {"tag": "green", "did": "turned the green lamp on"},
           "BROKEN": {"tag": "broken", "did": "turned the broken lamp on"}},
  "left_out": {"BROKEN": "the red lamp came on instead"}}}
```

It reads `synth.lamps  round 1, asked for RED: state 0x00000001`.

- `offset` and `bytes` are the field of what argument `arg` points to, as the program's author gives
  them. `way` is `returned` where the call wrote the number and `given` where the program set it.
- Every line of `lines.tag` that begins with one of `begin` is read, so that none is chosen for
  agreeing. A `begin` that no line has refuses the record.
- The number follows `word`. A line without the word gives none, and the observation is kept.
- The person's part follows `person.after`, up to `person.until` or the end of the line. Each has an
  entry in `seen`: the observation's `tag`, its own in the run, and what the person `did` or `saw`, in
  words of the record. A part without an entry, and an entry no line has, refuse the record.
- `left_out` gives the reason why a part is not counted. It shows nothing, and the file keeps its
  numbers and the reason. Every text about a number of that field names it (below).
- A line of `lines.tag` that no group reads refuses the record, until `unread`, beside `values`, gives
  the reason: `"unread": {"lamps": {"round 3, ": "the lamps were moved"}}`, a tag → what its lines
  begin with → why. An entry that no such line begins with is refused. Such a line that has the word of
  the group is told wherever one that is left out is (below), so nothing is gained by listing it here.
  A line of a tag that no group reads at all is under `context`, as in every record.
- `bytes` is what the program read or set, as its log prints it. The library's field can be narrower:
  the number is compared at the field's own width
  ([names-schema.md](names-schema.md#the-number-of-a-constant-by-a-run-atl-107119)).

A log of a program that does not use the harness's tags names what its own begin with, `"mark":
"ime."`. Its lines are kept as the program printed them, with or without the time and the level, and
the tag is the word after the mark. Such a log is read for `values` alone: the record has no
`targets`, and a row of a dump is refused, because the rule that masks a user id in a dump knows only
the harness's mark. ⚠ In such a log the rules know a user id only by the words `user id` or `userId =`
before it ([klog-cut.md](klog-cut.md)). An `account id 0x…` or an `initial user 0x…` that the program
prints is not found: the author of the record has to look for these before the klog is published. A
line is read up to the harness's dash, `—`, as in every klog, so a word of the person's that a program
prints after one is not read. Its `raw_capture` is that of every record, and the cut drops the time and the
console's tag in front of each line ([klog-cut.md](klog-cut.md#cutting)). Where the capture is not at
hand `raw_capture` is `null`: nothing holds the klog to what the console printed, `ingest-klog --raw`
names these runs, and a review says so.

The control of a run with `values` and no targets is `{"repeats": ["red", "green"], "why": "…"}`:
each observation named was asked for more than once and gave one number. Where that fails the run
yields nothing. An observation that is left out cannot be named. An observation that the control does
not name may rest on one line, which `log_lines` shows, and the record's `custody` says which were seen
once.

`ingest-klog` writes the observations to the library's file, under the key a structure has:

```json
"values": {"libSceSynth:…:arg1": {"from": {…}, "task": "synth-1", "method": "…", "assumes": "…",
  "observations": [{"run": "…", "tag": "red", "group": "lamps", "offset": 8, "bytes": 4,
    "way": "returned", "word": "state", "person": {"did": "turned the red lamp on"}, "heard": "RED",
    "values": ["0x1"], "log_lines": [4, 7]}, …]}}
```

An observation shows its number where the number and the person's part go together and with nothing
else. That is judged over every observation of the same field, the one offset of the one argument, in
all groups and all runs of the library's file, so that no grouping hides a contradiction:

- there is exactly one number;
- the same thing, by the log's words (`heard`) or by the record's (`person`), has no other number.
  "RED" and "red" are the same words;
- no other thing has the number;
- another thing has a number.

Otherwise `why_not` gives the reason. A setting that looks the same for four numbers proves none of
them. What is left out is not compared. The validator computes `why_not` again
(`value-disagrees-with-observations`). The same field reached through another argument is another key,
and is not compared.

`unread`, beside `observations`, names the lines with the field's word that no group over the field
reads, with their numbers and the reason: the record's, or `read for <group>` where a group of another
field reads the line. The whole line is searched for the word, whatever the record says that the line
begins with. Lines of one reason and the same numbers are one entry, and `values` is empty where the
word is there and no number follows it. The `hardware` check of a review gives a line for each entry
and for each observation that is left out.

⚠ The record decides which words name a thing, by `begin`, `until`, `seen` and its tags, and which tags
are `context`. So a record can give two things one name, or one thing two, and no rule knows what the
words mean. That is for who reviews the run. The `hardware` check shows, for a run that is added or
changed, each observation with its number, what the person did or saw, and every line of the log that it
rests on, in the log's words. It also shows each line of the tags that no group reads, and each line of
any other tag that has a group's word, with the number that follows it.

A model cites an observation for the number of a constant
([names-schema.md](names-schema.md#the-number-of-a-constant-by-a-run-atl-107119)). Such an observation
does not show where a field begins or how wide it is.
