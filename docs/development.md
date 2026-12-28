# Development

How to run the tests and what a commit must pass. What the crates are and what may depend on what is
in [architecture.md](architecture.md).

## Setting up

[Installing](guide/installing.md) builds the tools. `cargo xtask setup` also installs the commit
hooks, once per clone. The tests need a clone of [orbdata](https://github.com/orbkit-dev/orbdata) at
`~/src/orbkit-dev/orbdata`, or wherever `ORBATLAS_REFERENCE` names. They read its committed HEAD
through git, never its working tree, and hold it to rules, never to a recording of it (decision-22).

## The tests

```sh
cargo xtask test                                    # every test
ORBATLAS_STORE=<store> cargo xtask store-tests      # the tests that read your store
cargo xtask screenshots                             # the guide's images, drawn again
cargo xtask record                                  # atlas-fake's recordings, made again
cargo xtask icon                                    # the window's icon and the site's favicon
```

- `cargo xtask test` runs every test with the pinned cargo-nextest, each test a process, and then the
  doc tests. Arguments after it go to `cargo nextest run`. `cargo test --workspace` runs the same
  tests one binary after another, more slowly.
- A missing input fails a test; it is never skipped. The tests that read your store are ignored
  there, and `cargo xtask store-tests` runs them.
- Every check has a control: a test that shows it failing when what it checks is taken away.
- No console binary, no line of a console's log and no real identifier may enter this repository. The
  tests build their inputs from source.
- After a change of what the window shows, draw the guide's images again and commit them with it.

[ci.md](ci.md) describes the test workflow on GitHub.

## A commit

The pre-commit hook runs `cargo xtask check-deps`, `cargo xtask deny`, rustfmt's check
and clippy with warnings denied. Do not go around it with `--no-verify`. The dependencies a crate may
have are fenced on purpose; changing them takes a [decision](decisions/).

## The front end over recorded answers

The desktop front end runs without a backend over recorded answers:

```sh
ORBATLAS_SPIKE_DIR=<recording-dir> cargo run -p atlas-ui --example spike
```

`<recording-dir>` holds `recording.json`. `ORBATLAS_SPIKE_DIR` defaults to
`~/.cache/orbatlas-spike`. `ORBATLAS_STORE=<store> cargo xtask
record-spike` records them from the reference data at its HEAD over a store; that recording holds the
console's code and never leaves your machine. `cargo xtask record` makes atlas-fake's committed
recordings from atlas-app over the synthetic project built from tiny.c (`--check` compares), and
the tests and the guide's screenshots run over those.
