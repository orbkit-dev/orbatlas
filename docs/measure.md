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

atlas-cli's store test holds `--all --check` to the reference's measured/, renamed by decision-11,
on the owner's store. It replaced atlas-measure's tests/parity.rs.
