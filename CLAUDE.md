# orbatlas

The tool half of ps4-abi (decision-42 there): it measures, shows, names and generates. Its data lives
in orbdata and its output in orbabi. **Read `docs/architecture.md` first**: the layers, what may
depend on what, and the order of work.

- The front end talks to `atlas-api` only. `xtask check-deps` holds the dependency rules, and a
  change that breaks one is wrong, whatever it fixes.
- The front end must run and be tested without a backend, over `atlas-fake`.
- No console binary and no data of anybody's enters this repository. Tests build their inputs.
- Every check is paired with a control that shows it failing when what it tests is taken away.
- ps4-abi's working rules (measurement vs choice, report do not infer, provenance, pinned inputs)
  hold here too. They are carried over as the domain crates move.

## Hard rules at commit time (ATL-3)

- `cargo xtask setup` once per clone: it installs the pinned prek and cargo-deny
  (`[workspace.metadata.tools]` in Cargo.toml, `cargo install --locked` under `.tools/`) and prek's
  hooks. pre-commit runs `cargo xtask check-deps`, `cargo xtask deny` (cargo-deny's bans), `cargo fmt
  --check` and clippy `-D warnings`; pre-push runs `cargo test`. `.pre-commit-config.yaml` holds them.
- ⚠ **Never commit or push with `--no-verify`**, and never edit `.git/hooks` by hand. A hook that
  refuses is right until shown otherwise; fix the code, not the hook.
- `cargo xtask check-deps` and the tests fail when the hooks are not prek's shims of the pinned prek,
  so a clone without hooks is caught by its first test run.
- ⚠ **The allowed dependencies change only with a decision.** They are written twice, on purpose:
  `FENCES` in `xtask/src/deps.rs` and the `wrappers` of `deny.toml`'s `[bans] deny` (each fenced crate
  names the only crates that may depend on it directly). check-deps and a test hold the two lists
  equal; change both in one commit, with the decision that allows it.
- A pin is bumped by editing Cargo.toml and running `cargo xtask setup`. prek 0.4.14 is the last on
  Rust 1.95.

## Task tracking

Backlog.md in `.backlog`, prefix `ATL`, tracked. Work through the CLI. `--notes` replaces the notes
and `--append-notes` appends; `--dep` replaces the whole list. A status change rides with the commit
that does the work.
