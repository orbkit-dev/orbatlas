# Getting started

## What to install

1. [rustup](https://rustup.rs). `rust-toolchain.toml` pins the compiler, and rustup installs it on
   the first build. There is no binary release: you build orbatlas from source.
2. The pinned inputs that are not Rust crates: LLVM, Ghidra's decompiler, mandoc, the FreeBSD
   trees, ps4libdoc and sce_symbols. One command fetches, builds and verifies them, under
   `~/.cache/ps4-abi-*`:

   ```sh
   cargo xtask bootstrap            # --verify checks them and fetches nothing
   ```

   It takes a while the first time. Running it again checks what is there and fetches only what
   is missing. `pins.toml` names every input and its version.
3. The commit hooks and the tools they run, once per clone:

   ```sh
   cargo xtask setup
   ```

   This installs the pinned prek, cargo-deny and cargo-nextest under the main checkout's `.tools/`
   (every worktree shares them) and puts prek's hooks in place. pre-commit checks the dependency
   rules, cargo-deny's bans, `cargo fmt` and clippy; pre-push runs the tests.
4. A clone of [orbdata](https://github.com/orbkit-dev/orbdata), the data orbatlas works on, at
   `~/src/orbkit-dev/orbdata`. The tests also read it there (or wherever `ORBATLAS_REFERENCE`
   names), at the commit its HEAD is, through git, never from its working tree.

## The configuration file

`~/.config/orbatlas/config.toml` names your store and, if you like, the project orbatlas opens when
you give it none:

```toml
store = "/Users/you/ps4-abi-store"          # the store's directory, absolute
project = "/Users/you/src/orbkit-dev/orbdata" # a project's directory, absolute
```

Both keys are optional, and an empty string is the same as leaving a key out. `ORBATLAS_STORE`
names the store in place of the file. `atlas-cli store init` writes the `store` line for you.

## Opening a project

A **project** is a data repository with an `orbatlas.toml` at its root, such as orbdata
([project-file.md](../project-file.md) describes the file). Open one with:

```sh
cargo run --release -p orbatlas                       # the project config.toml names
cargo run --release -p orbatlas -- <project>          # this one; a project you give wins
cargo run --release -p orbatlas -- <project> --library <name>
```

Given no project and with none configured, the window opens with no project open: Project offers to
open one or start a new one ([Project](project.md)).

`--library` chooses the library shown first. Otherwise it is the first one `names/` names.
`--no-window` prints what the window would show first, then exits. The project becomes the working
directory, so paths in the window are relative to it (`names/…`, `measured/…`), and the store
shows as `<store>/…`.

Opening checks the project: that this orbatlas measures as the data was measured (the measuring
digest), that the data directories are there, and that the store holds what the project needs. A
disagreement does not stop the window opening. It shows as a strip, *Opening the project noticed:
…*, where the confirmation strip is, with **Open Project**; in [Project](project.md) it is a card
of its own, and the digest's card offers Regenerate measurements ([Jobs](jobs.md)).

**Open a project…** and **Start a new project…**, in the palette, open another project, or make one with its
store and the firmware its names are for, from [Project](project.md)'s dialog in its result column. The project you leave asks about unsaved edits first
([Saving and quitting](saving.md)).

## The store

The store is a directory outside every repository. It holds the console's modules, the caller
corpora and the raw log captures, with a manifest (`MANIFEST.tsv`) of every file. orbatlas reads
the store and never writes to it, except when you add something. The data in a project is measured
from it, and none of it is ever published.

```sh
cargo run --release -p atlas-cli -- store init <store>     # also names it in config.toml
cargo run --release -p atlas-cli -- store add-firmware <dump> --platform ps4 --firmware 11.00
cargo run --release -p atlas-cli -- store add-callers <dir> [--id <id>]
cargo run --release -p atlas-cli -- store add-hardware <log>
cargo run --release -p atlas-cli -- store list | verify | path
```

In the window, **Add a firmware dump to the store…** and **Add a title to the store…** (in
Project, or the palette) do the same as `add-firmware`
and `add-callers`, with their progress and Cancel ([Jobs](jobs.md)). [Project](project.md)
shows the store's contents, and you can point the window at another store from there.
[project-file.md](../project-file.md#the-store) gives the store's layout and the rules of each
command.

## atlas-cli

Every command the window runs is also on the command line. atlas-cli runs in the project's
directory:

```sh
cd <project>
cargo run --release --manifest-path <orbatlas>/Cargo.toml -p atlas-cli -- <command>
```

`atlas-cli` with no arguments prints every command. The ones used most:

- `measure --library <name>`, `measure --all`: measure ([measure.md](../measure.md));
- `check <names/lib.yaml>`: holds a names file to the measurement;
- `generate`, `manuals`, `site`, `libc-report`: the outputs ([What is generated](generated.md));
  `--check` compares them with what is there and writes nothing.
- `notes [--library <name>] [--json]`: every function with a note of yours, ready or not, read
  only ([Your note](steps.md#your-note)).

## The tests

```sh
cargo xtask test                                    # every test, about two minutes
ORBATLAS_STORE=<store> cargo xtask store-tests      # the tests that read your store
cargo xtask screenshots                             # this guide's images, drawn again
```

`cargo xtask test` runs every test with the pinned cargo-nextest, then the doc tests. Arguments
after `test` go to `cargo nextest run`. When an input is missing, the test fails; it is never
skipped. The tests that read your store are ignored by `cargo test` and run only by `cargo xtask
store-tests`, which needs `ORBATLAS_STORE` set. They read the store and never write to it.

`cargo xtask screenshots` draws this guide's images again with atlas-ui's `tests/guide.rs` and
writes them into `docs/guide/img/`. Every other test run compares the committed images with what
the tests draw, pixel for pixel. So after you change something the window shows, run the command
and commit the images with the change. The same test fails if a page shows an image that is not
there, or if an image is shown by no page. It also scans this guide's text for any NID, address or
`sce` function that tiny does not hold.
