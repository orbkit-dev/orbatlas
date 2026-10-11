<img src="assets/orbkit-256.png" width="128" height="128" alt="OrbKit">

# orbatlas

orbatlas measures a platform's API from its own binaries, lets a person name what a measurement
cannot give, with the evidence beside every field, and generates the headers. Today the platform is
the PlayStation 4. The data it works on is a **project**: a data repository with an `orbatlas.toml`
at its root, such as [orbdata](https://github.com/orbkit-dev/orbdata). The binaries that data was
measured from live in your **store**, outside every repository. orbatlas is the tool half of ps4-abi,
split out of it.

**[The user's guide](docs/guide/README.md)** takes you through it step by step, one panel at a
time, with screenshots the tests draw: [getting started](docs/guide/getting-started.md), then the
project, the functions, the steps, the code, the evidence, the manual, the header and its live
preview, structures and module state, constants, globals, jobs, saving, and what is generated.

## What it needs

- [rustup](https://rustup.rs). `rust-toolchain.toml` pins the compiler, and rustup installs it on
  the first build.
- The pinned inputs that are not Rust crates (LLVM, Ghidra's decompiler, mandoc, the FreeBSD trees,
  ps4libdoc, sce_symbols), fetched, built and verified by

  ```sh
  cargo xtask bootstrap            # --verify checks them and fetches nothing
  ```

- A clone of [orbdata](https://github.com/orbkit-dev/orbdata) at `~/src/orbkit-dev/orbdata` (or
  wherever `ORBATLAS_REFERENCE` names): the tests read it there with git, at the commit its HEAD
  is and never its working tree, and hold it to rules, never to a recording of it (decision-22).
- The commit hooks and the pinned tools they run (prek, cargo-deny, cargo-nextest), once per
  clone:

  ```sh
  cargo xtask setup
  ```

`cargo xtask test` runs every test, with the cargo-nextest `cargo xtask setup` installed (each
test a process, the test binaries side by side), and then the doc tests; arguments after it go to
`cargo nextest run`. `cargo test --workspace` runs the same tests one binary after another, more
slowly. A missing input fails a test; it is never skipped. The tests that read your store are run
by `ORBATLAS_STORE=<store> cargo xtask store-tests`. `cargo xtask screenshots` draws the user's
guide's images again (docs/guide/img/); every other run holds them to what the tests draw. `cargo xtask
icon` renders OrbKit's logo (assets/README.md) to the window's icon and the site's favicon.

## The configuration file

`~/.config/orbatlas/config.toml` names your store and, if you like, the project orbatlas opens when
given none:

```toml
store = "<store>"      # the store's directory, absolute
project = "<orbdata>"  # a project's directory, absolute
```

Both are optional, and an empty string is the same as leaving the key out. `ORBATLAS_STORE` names the
store in place of the file.

## The store

A store is one directory holding the console's modules, caller corpora and raw log captures, with a
manifest of every file. Make one and fill it with atlas-cli:

```sh
cargo run --release -p atlas-cli -- store init <store>     # also names it in config.toml
cargo run --release -p atlas-cli -- store add-firmware <dump> --platform ps4 --firmware 11.00
cargo run --release -p atlas-cli -- store add-callers <dir> [--id <id>]
cargo run --release -p atlas-cli -- store add-hardware <log>
cargo run --release -p atlas-cli -- store list | verify | path
```

[docs/project-file.md](docs/project-file.md) has its layout and the rules of each command.

## The desktop application

```sh
cargo run --release -p orbatlas                        # the configured project
cargo run --release -p orbatlas -- <orbdata>           # this one; a given project wins
cargo run --release -p orbatlas -- <orbdata> --library libkernel
```

`--library <name>` chooses the library open first (else the first one `names/` names);
`--no-window` prints what the window would show first and exits. [The user's
guide](docs/guide/README.md) shows every panel. Project adds a firmware's
dump or a title to the store, **Measure this library** measures a library of the store, and a note that
measured/ was made with another measuring digest offers Regenerate, each with its progress and
Cancel ([docs/measure.md](docs/measure.md)). Each runs in the project as atlas-cli runs it.

The Header and Manual views show the outputs generated from the names as they are now, unsaved
edits included, and **Preview in browser** (in Project) serves the site the same way from
`http://127.0.0.1:<port>/` (a port the system picks; GET only, loopback only), reloading each page
when the names change. Nothing is written. [docs/preview.md](docs/preview.md).

## atlas-cli

The command line runs in the project's directory, over the same store:

```sh
cd <orbdata>
cargo run --release --manifest-path <orbatlas>/Cargo.toml -p atlas-cli -- <command>
```

- `check <names/lib.yaml> [<measured/lib.json>]`: hold a names file (or an annotations file) to the
  measurement.
- `generate [--library <name>]... [--check]`: the headers; `manuals` the manual pages, `site` the
  site, `libc-report` the libc report. `--check` compares with what is there instead of writing.
  The site offers the whole `include/` as `orbis-headers.tar.gz`: `--include`'s `orbis/` (the
  headers and availability.json) and libc-report.md as `libc-report` writes it. The same files
  give the same bytes on every host: paths in order, mtime 0, uid and gid 0, no user names, gzip
  with no timestamp.
- `measure --library <name>`: measure a library of the project, its image and every other input
  found in `orbatlas.toml` and the store; `measure --all` regenerates every file of `measured/`
  (`--check` compares instead of writing). `measure --image <elf> --library <name>` measures one
  image with every input given, without a project. [docs/measure.md](docs/measure.md) has the rules.
- `ingest-klog [--raw <dir>] [--cut-from <dir>]`: measured/hardware/ from the console's runs;
  `--raw` holds each klog to its raw capture, `--cut-from` cuts it again from it with the user id
  masked ([docs/klog-cut.md](docs/klog-cut.md)).
- `resave`: every file a person wrote (names/, annotations/, sets/, the runs' records) written again
  under orbatlas's schema names; names/ and annotations/ through the desktop's save.
- `names-report <firmware dir>`: every export of every image of one firmware of the store, counted
  by the list that names it (names/, ps4libdoc, sce_symbols, none); counts only.
- `validate`, `external-ps4libdoc`, `external-freebsd-man`, `hints` and `store`.

`atlas-cli` with no arguments prints every command and its options.

## The front end over recorded answers

The desktop front end runs without a backend over recorded answers:

```sh
ORBATLAS_SPIKE_DIR=<dir holding recording.json> cargo run -p atlas-ui --example spike
```

`ORBATLAS_SPIKE_DIR` defaults to `~/.cache/orbatlas-spike`. `ORBATLAS_STORE=<store> cargo xtask
record-spike` records them from the reference data at its HEAD over a store; that recording holds the
console's code and never leaves your machine. `cargo xtask record` makes atlas-fake's committed
recordings from atlas-app over the synthetic project built from tiny.c (`--check` compares), and
the tests and the guide's screenshots run over those.

## Documentation

- [docs/guide/](docs/guide/README.md): the user's guide.
- [docs/architecture.md](docs/architecture.md): the layers, what may depend on what, the API and the
  front end.
- [docs/project-file.md](docs/project-file.md): `orbatlas.toml`, the store and opening a project.
- [docs/](docs/): the rest.
