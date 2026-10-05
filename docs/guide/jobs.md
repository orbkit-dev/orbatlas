# Jobs

Some work takes minutes: adding a firmware to the store, measuring a library, regenerating the
whole of measured/. The window runs these as **jobs**, on a thread of their own, each with its
progress and **Cancel**. Each job runs the same code as its atlas-cli command. You pick a job's
inputs; you never type a number. One job runs at a time. A measuring job is refused while the
session has unsaved edits, so save first.

A refused job says why at the field it is about, and nothing starts. For example: a firmware the
store already holds, a platform that is not `ps4` or `ps5`, or a corpus id that is not a title id.

## Store > Add firmware… and Add title…

![Store > Add firmware…: a dump laid out as on the console](img/store-add-firmware.png)

- **Add firmware…** (`atlas-cli store add-firmware`) takes a dump laid out as on the console
  (it holds `system/`), the platform, and the firmware (`digits.digits`). It copies every
  executable at the path it has on the console.
- **Add title…** (`atlas-cli store add-callers`) takes a title's directory, and a corpus id where
  the title's `param.sfo` gives none.

Cancel stops before the next file, removes what was copied, and puts the manifest back as it was.

## Library > Measure…

**Library > Measure…** (`atlas-cli measure --library`) measures a library of the store into
measured/. It finds the library's image and its other inputs in `orbatlas.toml` and the store. A
library the store exports that the project has not measured shows **Measure** in the
[Project](project.md) tab's table, and that button starts the same job.

![Measuring libSceTinyCaller: its inputs, its result, done](img/measure.png)

The job's lines are atlas-cli's. Paths on your machine are shown the way the project names them
(`measured/…`, `<store>/…`, `~/…`). What the job makes is written beside the data and moved into
measured/ only when the job finishes successfully. A job that fails, or that you cancel, changes
nothing.

## Regenerate

When measured/ was made with another measuring digest than the one this orbatlas has, a note under
the menu bar says so, and offers **Regenerate**:

![The digest note and its Regenerate](img/digest-note.png)

Regenerate (`atlas-cli measure --all`) makes every file of measured/ again, from the store, and
counts the files as it goes. When every file has been made, measured/ is swapped for the new one,
and this orbatlas's measuring digest is recorded in `orbatlas.toml`. The note then goes. A run that
fails leaves measured/ and `orbatlas.toml` as they were, and the note stays.

[measure.md](../measure.md) has the rules: which image, which callers, which firmware.
