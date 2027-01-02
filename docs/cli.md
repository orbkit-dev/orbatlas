# The command line

`atlas-cli` measures, checks and generates without the window. With no arguments it prints every
command and its options; this page says what each is for.

## atlas-cli

The command line runs in the project's directory, over the same store:

```sh
cd <orbdata>
cargo run --release --manifest-path <orbatlas>/Cargo.toml -p atlas-cli -- <command>
```

- `check <names/lib.yaml>`: hold a names file (or an annotations file) to the measurement.
- `generate [--library <name>]... [--check]`: the headers, each console's and the
  [common ones](guide/generated.md#the-common-headers) that a program includes
  (`<orbabi/<library>.h>`); `manuals` the manual pages, `site` the
  site, `libc-report` the libc report. `--check` compares with what is there instead of writing.
  The site offers the whole `include/` as `orbis-headers.tar.gz`: `--include`'s `orbis/` (the
  headers and availability.json) and libc-report.md as `libc-report` writes it. The same files
  give the same bytes on every host: paths in order, mtime 0, uid and gid 0, no user names, gzip
  with no timestamp.
- `measure --library <name>`: measure a library of the project, its image and every other input
  found in `orbatlas.toml` and the store; `measure --all` regenerates every file of `measured/`
  (`--check` compares instead of writing), and with `--kind reach` every library's `reach.json`
  alone. `measure --image <elf> --library <name>` measures one
  image with every input given, without a project. [measure.md](measure.md) has the rules.
- `ingest-klog [--raw <dir>] [--cut-from <dir>]`: `measured/<platform>/hardware/` from the console's runs;
  `--raw` holds each klog to its raw capture, `--cut-from` cuts it again from it with the user id
  masked ([klog-cut.md](klog-cut.md)). `<dir>` is the store's `hardware/`: a value known from a
  module's file ([hardware-schema.md](hardware-schema.md#known-values)) is held to the file in that
  store.
- `resave`: every file a person wrote (names/, annotations/, sets/, the runs' records) written again
  under orbatlas's schema names; names/ and annotations/ through the desktop's save.
- `fill-reading-fingerprints [--platform <p>] [--library <name>] [--dry-run]`: the saved reasons of
  variables that have no fingerprint given theirs from the current C, once
  ([mcp.md](mcp.md#variable-reasons-and-changed-c)).
- `names-report <firmware dir>`: every export of every image of one firmware of the store, counted
  by the list that names it (names/, ps4libdoc, ps5rs, sce_symbols, none); counts only.
- `notes [--library <name>] [--json]`: every function with a note of yours, read only.
- `identity [--library <name>]`: the functions whose code is the same in other images, read only.
- `kernel --syscall <nr>`: the stubs and call sites of a system call, and their callers.
- `mcp --project <dir> [--rw]`: the [MCP server](mcp.md).
- `describe`: describe a library with a hosted model ([describe.md](describe.md)).
- `external-ps4libdoc`, `external-freebsd-man`: `external/` from its pinned sources.
- `external-ps5rs [--check]`: `external/ps5rs/`, the names ps5rs's pinned list gives exports of
  measured/ that ps4libdoc does not name, each hashing to its NID. Run it again after a library is
  added. It says how many lines it left out, and why.
- `migrate-structure-ids`: give the structures of a file written before structure ids their ids.
- `validate`, `hints` and `store`.

## The configuration and the store

`~/.config/orbatlas/config.toml` names your store and the project to open by default;
`ORBATLAS_STORE` names the store in place of the file
([Getting started](guide/getting-started.md#the-configuration-file)). Make a store and fill it:

```sh
cargo run --release -p atlas-cli -- store init <store>     # also names it in config.toml
cargo run --release -p atlas-cli -- store add-firmware <dump> --platform ps4 --firmware 11.00
cargo run --release -p atlas-cli -- store add-callers <dir> --id <id>
cargo run --release -p atlas-cli -- store add-hardware <log>
cargo run --release -p atlas-cli -- store list
cargo run --release -p atlas-cli -- store verify
cargo run --release -p atlas-cli -- store path
```

[project-file.md](project-file.md#the-store) has the store's layout and the rules of each command.
