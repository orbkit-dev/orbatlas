# Measuring in a project

`atlas-cli measure` takes one of three forms. The first works anywhere. The other two run in a
project, with the project's directory as the working directory, over the store
(docs/project-file.md).

```sh
atlas-cli measure --image <elf> --library <name> [inputs...]   # one image, every input a flag
atlas-cli measure --library <name> [--firmware <fw>] [--out <file> | --stdout] [--check]
atlas-cli measure --all [--out <dir>] [--check]
```

## `--library`: the inputs, found

`measure --library <name>` finds a library's inputs in `orbatlas.toml` and the store. It then
measures them through the per-image form's own code, so the file it writes is byte for byte the one
the per-image form writes with those inputs. It prints that per-image command line as `inputs:`
before it starts. By default it writes `measured/<name>.json`, or `measured/firmware/<fw>/<name>.json`
for a firmware other than the reference (11.00). The rules:

- **The firmware** is `--firmware`, by default the reference. `store.needs` must name
  `ps4/firmware/<fw>`, and the store must hold that group.
- **The images looked in** are `<store>/ps4/firmware/<fw>/system/common/lib`. A library that no image
  there exports is refused, and the refusal names that directory.
- **The image** is `<name>.sprx` when it exports the library. When no such image does, the image is
  the one named after the module that the exporting images share. libkernel_devtoollog is that case:
  only libkernel_sys.sprx exports it, so its image is libkernel.sprx.
- **Other images of the library**, among those exporting it with the same module:
  - `<stem>_sys.sprx` is measured as a system image (`--system-image`);
  - `<stem>ForNeoMode.sprx` is measured as a variant (`--other-image`);
  - any other image (libkernel_web.sprx) is named in a note and not measured, as ps4-abi measured
    none.
- **FreeBSD's syscall table** is used for a library of libkernel's module. It is read at the
  project's `freebsd-11` pin, in the tree `cargo xtask bootstrap` fetches. A project without that pin
  is refused.
- **The callers** are the system modules of that directory, named
  `system modules, /system/common/lib, firmware <fw>`.

`--check` compares the result with the file instead of writing it.

## `--all`: measured/ regenerated

`measure --all` regenerates every file of measured/, the way ps4-abi's ingest regenerated its own:

- every `<lib>.json`, at the reference firmware, with its inputs found as `--library` finds them;
- every `firmware/<fw>/<lib>.json`, at its own firmware;
- every `callers/<id>/<lib>.json`, from the store's corpus `ps4/callers/<id>`, using the corpus name
  and budget the file itself records (ps4-abi's `ingest-callers --regenerate`);
- `hardware/` and each `firmware/<fw>/hardware/`, from the project's hardware/ and
  external/ps4libdoc, exactly as `ingest-klog` writes them. The raw captures are checked by
  `ingest-klog --raw`, not here.

Into the project's own measured/ (no `--out`, no `--check`), it runs as the desktop's Regenerate
does (below): the files are made beside measured/, which is swapped for them only once every one
was made, and this orbatlas's measuring digest is then recorded in orbatlas.toml. A failed run
leaves measured/ and orbatlas.toml as they were.

Which libraries and corpora are regenerated is decided by the files measured/ holds. A file there
that nothing regenerates is reported and never removed. `README.md` is exempt, because a person
wrote it. Every file is validated. `--out <dir>` writes into another directory in place of
measured/. `--check` compares every file with what is there, reports each difference and writes
nothing. Either way the exit code is 0 only when nothing differs or fails.

Every caller sweep resumes from the sweep cache (`$ORBATLAS_SWEEP_CACHE`, else
`~/.cache/ps4-abi-sweep`), which is keyed by the measuring digest. `--no-cache` turns the cache off.
The reference's measured/ (22 libraries, 63 corpus files, 6 hardware files) regenerates in about
half a minute on the owner's machine when the sweep cache is warm. After a change to the measuring
code the cache is cold, and the run takes about 45 minutes.

atlas-cli's store test holds `--all --check` to the reference's measured/ at its HEAD (decision-22),
renamed by decision-11, on the owner's store, and another holds HEAD's measured/ to this orbatlas's
measuring digest; both are red after a change to the measuring code until orbdata is regenerated. It replaced atlas-measure's tests/parity.rs.

## From the desktop

The desktop runs the same paths as atlas-api's **jobs** (ATL-12), each in the row of Project it
belongs to (ATL-55.10): a firmware dump and a title from their panels (`store add-firmware`, `store
add-callers`; also the palette's Add a firmware dump to the store… and Add a title to the
store…), Measure in the row of a library the store exports with no measured/ file (`measure
--library`; also the palette's Measure this library, for the library looked at)
and the measurements' card's Regenerate measurements (`measure --all`). Each is also in the
command palette. A person picks a job's inputs, never a number.

- A job is started against the project's revision and refused, naming the field of its form
  (`dump`, `platform`, `firmware`, `dir`, `id`, `library`), before it runs. One runs at a time, and
  a measuring job is refused while the session has unsaved edits.
- It runs on a thread of its own. Its lines are atlas-cli's, with the host's paths shown as the
  project names them (`measured/…`, `<store>/…`, `~/…`), and Regenerate counts its files.
- What it makes for measured/ is written into `.orbatlas-job-<pid>-<n>/` beside the data and moved
  into place only when the job is **finished** after it succeeded: Measure's file is renamed into
  measured/; Regenerate renames measured/ aside, renames the new one in, records this orbatlas's
  measuring digest in orbatlas.toml (the commit is left as it was) and removes the old one, putting
  both back where either step fails. The digest's note and its card then go. A failed or cancelled run leaves
  measured/ and orbatlas.toml as they were, and its directory is removed.
- **Cancel** is seen between two files. A measuring job is Cancelled at once; the file it was
  measuring may run on unseen, and its output is never applied. A store add stops before its next
  file, removes what it copied and puts the manifest back as it was.
