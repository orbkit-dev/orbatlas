# Jobs

Some work takes minutes: adding a firmware to the store, measuring a library, regenerating the
whole of measured/, reviewing a pull request. The window runs these as **jobs**, on a thread of
their own, each in the row it belongs to, with its progress and **Cancel** beside it. No window
opens for a job, and you can keep working while it runs. Each job runs the same code as its
atlas-cli command. You pick a job's inputs; you never type a number. One job runs at a time. A
measuring job is refused while the session has unsaved edits, so save first.

A refused job says why at the field it is about, or in its row, and nothing starts. For example: a
firmware the store already holds, a dump whose images are another platform's, or a corpus id that
is not a title id.

## Adding a firmware dump or a title

![Add a firmware dump, in Project's result column](img/store-add-firmware.png)

**Add a firmware dump…** in [Project](project.md) (also **Add a firmware dump to the store…** in the palette) opens its panel
in the result column's place:

- **Add a firmware dump** (`atlas-cli store add-firmware`) takes a dump laid out as on the console
  (it holds `system/`). The dump is read as you name it, before anything is copied: **Read from the
  dump** says the platform its images are laid out for, the firmware, how many files it copies and
  their size. The firmware is the one the firmware table states for what its images carry in their
  param; where the table states none, you say which it is (`digits.digits`). The add is refused
  where the dump says another platform or firmware than the one it is added as. It copies every
  executable at the path it has on the console, and names an image that does not read.
- **Add a title…** (also **Add a title to the store…** in the palette, `atlas-cli store add-callers`) takes a title's
  directory, and a corpus id where the title's `param.sfo` (a PS5 title's `param.json`) gives none. A
  `.esbak` beside a file is not copied; the result says what it is.

**Copy it into the store** starts it, and its row under the store says how far it is (`3 of 4
files copied`), with Cancel, then what it did. Cancel stops before the next file, removes what was
copied, and puts the manifest back as it was.

## Measuring a library

A library the store exports that the project has not measured yet says so in its row of
[Project](project.md)'s libraries, with **Measure** (`atlas-cli measure --library`). The job runs in
that row: *Measuring…*, with **Cancel** beside it, then *Measured just now. Ready to open.*, with
**Open**. **Measure this library**, in the palette, measures the library you are looking at the same way.

![Measuring libSceTinyCaller in its row, Cancel beside it](img/measure.png)

What the job makes is written beside the data and moved into measured/ only when the job finishes
successfully. A job that fails, or that you cancel, changes nothing, and its row says so. Paths on
your machine are shown the way the project names them (`measured/…`, `<store>/…`, `~/…`).

## Regenerate measurements

When measured/ was made with another measuring digest than the one this orbatlas has, a card at the
top of [Project](project.md) says so, and offers **Regenerate measurements**:

![The measurements' card and its Regenerate measurements](img/digest-note.png)

Regenerate (`atlas-cli measure --all`) makes again, from the store, every file of measured/ whose
kind of fact this orbatlas measures with other code (each file records the digest it was made at;
the rest are kept byte for byte), and counts the files as it goes, in the card, with Cancel. When
every file has been made or kept, measured/ is
swapped for the new one, and this orbatlas's measuring digest is recorded in `orbatlas.toml`; the
card then says the measurements are current. A run that fails leaves measured/ and `orbatlas.toml`
as they were: the card says why, and Regenerate stays. Outside Project, what opening noticed is a strip with **Open Project**,
which leads to this card.

[measure.md](../measure.md) has the rules: which image, which callers, which firmware.
