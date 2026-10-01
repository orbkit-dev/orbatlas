# The project file and the store

orbatlas opens a data repository (orbdata, or anybody's) as a **project**. The repository says what
it is in one file at its root, `orbatlas.toml`; the binaries the data was measured from live in the
person's **store**, outside every repository. Both are atlas-project's (ATL-5.2). The store is
ps4-abi's decision-32, carried over with its layout and manifest unchanged; the project file is
ps4-abi's decision-42.

## `orbatlas.toml`

```toml
format = 1

# The orbatlas the data was made with.
[orbatlas]
commit = "<40 lower-case hex>"            # provenance: recorded, not compared
measuring_digest = "<64 lower-case hex>"  # the digest of the measuring code: compared

# Each data directory, relative to the project's root.
[data]
measured = "measured"
external = "external"
names = "names"
annotations = "annotations"
sets = "sets"
hardware = "hardware"

# What the store must hold for the data to be made again. Optional.
[store]
needs = ["ps4/firmware/11.00", "ps4/callers/npxs", "hardware"]

# The inputs other than the store the data was made with, by name. Optional.
[pins.freebsd-11]
source = "https://github.com/freebsd/freebsd-src"
commit = "5ed7eb0d97ba4436218e810f61bd059acba984c2"
note = "stable/11"

[pins.ps4libdoc]
source = "https://github.com/idc/ps4libdoc"
commits = "external/ps4libdoc/source.json"
```

Rules. Opening a project refuses a file that breaks any of them, and says which:

- `format` is `1`, the one this orbatlas reads. A key or a section not listed here is refused, never
  ignored.
- `orbatlas.commit` is 40 lower-case hex digits, `orbatlas.measuring_digest` 64.
- Every `data` role is given, as a relative path inside the project (no `..`, no leading `/`), and no
  two roles name the same directory.
- Each of `store.needs` is a store group: `<platform>/firmware/<fw>`, `<platform>/callers/<id>` or
  `hardware`, where the platform is `ps4` or `ps5`. None is given twice.
- A pin's name is lower-case letters, digits and `-`. It has a `source` and at least one of `commit`
  (40 hex), `sha256` (64 hex, of `file` when a file is named) or `commits` (a file inside the project
  that records several, such as ps4libdoc's one per firmware). `version`, `file` and `note` are free
  text.

⚠ The store's path is not in the project file. It is the person's, and the file is committed.

## Creating, opening, checking

- **Create** (`Project::create(dir, tool)`) writes `orbatlas.toml` naming the running orbatlas, the
  conventional directories, no needs and no pins, and makes each data directory that is not there.
  What is there already is kept, so an existing data tree becomes a project. A directory that holds
  a project file already is refused.
- **Open** (`Project::open(dir)`) reads and validates the file. A directory with no `orbatlas.toml`
  is not a project.
- **Check** (`Project::check(running, locator)`) lists every disagreement; none means the data can be
  made again here:
  - the running orbatlas's measuring digest is not the recorded one (the commit may differ: two
    commits with the same measuring code measure the same);
  - a data directory is missing;
  - a pin's `commits` file is missing;
  - the project needs a store and none is located;
  - the store lacks a needed group;
  - the store and its manifest disagree (as `store verify`).

  The store is located and verified only when `store.needs` is not empty.

## The store

One directory, outside every repository, found through `ORBATLAS_STORE`, else `store = "<path>"` in
`~/.config/orbatlas/config.toml`. (ps4-abi's were `PS4ABI_STORE` and `~/.config/ps4-abi/config.toml`;
a store ps4-abi filled opens unchanged, and only the configuration names it anew.)

```
<store>/ps4/firmware/<fw>/system/common/lib/…, system/priv/lib/…
<store>/ps4/callers/npxs/NPXS…/…
<store>/ps4/callers/cusa-<id>/eboot.bin, sce_module/*.prx, sce_sys/param.sfo
<store>/ps5/firmware/<fw>/…, <store>/ps5/callers/ppsa-<id>/…
<store>/hardware/<run>.log        raw captures of the console's log, never published
<store>/MANIFEST.tsv              path, sha256, bytes, where it was copied from
```

`MANIFEST.tsv` starts with the line `path\tsha256\tbytes\tfrom`, then one row per file,
written as soon as the file is copied, so a copy that stops halfway leaves no unlisted file.

The commands, each a function of `Store`:

- **init** `<dir>`: an empty or new directory becomes a store with a manifest of its header alone.
  A store, or a directory holding anything, is refused. `Locator::configure` then names it in the
  configuration file, keeping what else the file holds; a file that names another store is refused.
- **add-firmware** `<dump> <platform> <fw>`: a dump laid out as on the console (it holds `system/`),
  into `<platform>/firmware/<fw>/`. Every ELF and SELF in it, recognised by its first four bytes, is
  copied at the path it has on the console; everything else is returned as skipped, largest first.
  A firmware already there, a platform other than `ps4`/`ps5`, a firmware not `digits.digits`, a dump
  without `system/` and one without an executable are refused.
- **add-callers** `<dir> [id] [platform]`: a caller corpus into `<platform>/callers/<id>/`, its ELF
  and SELF files and `sce_sys/param.sfo`. The id is the param.sfo's `TITLE_ID` (`CUSA03173` becomes
  `cusa-03173`); a directory with no param.sfo, such as Sony's applications, needs one given (`npxs`),
  and a given id must agree with the param.sfo. A `ppsa-` title goes to `ps5` unless the platform
  is given.
- **add-hardware** `<log>`: a raw capture into `hardware/` under its own name. The same bytes again
  are no change; other bytes under that name are refused.
- **verify**: every file listed and missing, of another size or sha256, listed twice, or present and
  not listed.
- **list**: one line per firmware, corpus and the captures, with files and bytes.

`add_firmware_watched` and `add_callers_watched` tell a watch how far the copy is before each file;
answered false, they remove what they copied and put the manifest back as it was (the desktop's
Cancel, ATL-12).

A firmware or corpus is added once. To replace one, remove its directory and its rows from the
manifest by hand, then add it again.

## Opening a project

`orbatlas [<project>] [--library <name>]` opens the project over the located store in a window
(`--no-window` prints what it would show first and exits). Given no project, it opens the one
`project = "<path>"` names in `~/.config/orbatlas/config.toml`, beside `store` (ATL-10); a given one
wins, an empty string is unset and a value that is not a string is refused. Opened, the project
becomes the working directory, so nothing it shows names where it lies. What `Project::check` finds is printed as a
note and does not stop it. atlas-cli's `measure`, `check`, `generate`, `manuals`, `libc-report`,
`site`, `validate` and `store` are ps4-abi's commands of those names (`measure` was `ingest`), run
in the project as ps4-abi's ran in its repository. In a project, `measure --library <name>` finds
a library's inputs in `store.needs`, the pins and the store, and `measure --all` regenerates
measured/ (docs/measure.md).

A project can be made from ps4-abi's committed data: `cargo xtask ps4-abi-project [--out <dir>]`
extracts its data directories at b2e04c4 with `git archive` (never the working tree) into the
temporary directory and writes an orbatlas.toml recording that commit and the measuring digest
its measured/ names (`atlas_app::commands::project::import_ps4_abi`).

## Tests

`crates/atlas-project/tests/` builds every input itself: an ELF header, a file with a SELF's magic, a
param.sfo. Each test has its own scratch home and passes its own `Locator`, so no test reads the
person's configuration or store.
