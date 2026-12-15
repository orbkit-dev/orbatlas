# orbatlas

The tool half of ps4-abi (ps4-abi decision-42): it measures, shows, names and generates. Its data lives
in orbdata and its output in orbabi. **Read `docs/architecture.md` first**: the layers, what may
depend on what, and the order of work.

- The front end talks to `atlas-api` only. `xtask check-deps` holds the dependency rules, and a
  change that breaks one is wrong, whatever it fixes.
- The front end must run and be tested without a backend, over `atlas-fake`.
- No console binary and no data of anybody's enters this repository. Tests build their inputs.
- ⚠ Tests never carry a real console's id (a user id, an account id, a serial) or a line copied from
  a console's log; they use invented values of the same shape (ATL-9.11).
- Every check is paired with a control that shows it failing when what it tests is taken away.
- ps4-abi's working rules (measurement vs choice, report do not infer, provenance, pinned inputs)
  hold here too. They are carried over as the domain crates move.
- Every input that is not a Rust crate is pinned in `pins.toml` and fetched, built and verified by
  `cargo xtask bootstrap` (`--verify` fetches nothing) where ps4-abi's scripts put it
  (`~/.cache/ps4-abi-*`), so their cache is reused. Nothing of that cache is ever deleted. Tests
  find the inputs through `atlas-testkit` (decision-2), a dev-dependency, and fail, never skip,
  when one is missing.
- ⚠ **The reference data** (decision-22): the tests read orbdata at its clone's HEAD, committed
  state only, never the working tree, through `atlas_testkit::reference` (`[reference]` in
  pins.toml says where the clone is and pins no commit). They hold it to rules, never to a
  recording of it: check passes on every names and annotations file, every file reads in the
  schemas, generation succeeds, is the same twice and its headers compile; each rule with a
  control, a planted broken copy. A test about one entry's content runs over synthetic data
  (`atlas_app::tiny`, the testkit's modules and fixtures). Recordings (atlas-fake's, atlas-app's
  `tiny-outputs.sha256`, the images) are of synthetic data only and change only with code. A test
  red on the data is a bug, in the data or the code. Every check that HEAD reproduces (measured/
  at this code's digest, `measure --all --check`, external/ and measured/hardware/ from the pinned
  inputs) is a store test (`cargo xtask store-tests`): red after a change of the code that writes
  it until orbdata is regenerated. orbabi's freshness is orbabi's: `atlas-cli
  generate/manuals/libc-report/site --check` when orbabi is regenerated.
- **Running the tests** (ATL-26): `cargo xtask test` runs every test with the pinned cargo-nextest
  (each test a process, the binaries side by side; extra arguments go to `nextest run`, e.g.
  `cargo xtask test -E 'binary(parity)'`) and then the doc tests. No hook runs it: GitHub Actions
  (`.github/workflows/test.yml`) runs six Linux partitions and Linux doctests ([CI and its controls](docs/ci.md)).
  UI and Ghidra consumers are tested on the owner's Mac by the coordinator's full `cargo xtask test`
  before a branch is pushed (owner, 2026-12-15, atl-108.14). The merge gate is the Linux `test`
  workflow green on the branch's tip plus that local run.
  `cargo test --workspace` runs the same tests one binary after another, several times slower.
  The tests build optimised (`[profile.dev]` in Cargo.toml), debug assertions on.
- ⚠ The outputs generated from the whole reference (include/, man/) are made once per run for every
  binary, under `target/tmp`, by `atlas_testkit::shared::dir`, keyed by the reference's HEAD commit
  and the digest of the generating code (`shared::code_digest`): a changed generator or reference is
  generated again, never read stale. A test that must generate from the whole reference itself does
  so only to check it; one that checks a single property generates from a small input (atlas-cli's
  `small` project, `atlas_app::tiny`).
- ⚠ A test that reads the owner's store (the console's modules) lives in its crate's
  `tests/store.rs`, `#[ignore = "reads the store: cargo xtask store-tests"]`, so `cargo test
  --workspace` needs no store. `cargo xtask store-tests` runs every one with `ORBATLAS_STORE` set
  (required: without it they fail, never skip). The store is read only.

## Hard rules at commit time (ATL-3)

- `cargo xtask setup` once per clone: it installs the pinned prek, cargo-deny and cargo-nextest
  (`[workspace.metadata.tools]` in Cargo.toml, `cargo install --locked` under the main checkout's
  `.tools/`, shared by every worktree, ATL-4) and prek's hooks. pre-commit runs `cargo xtask check-deps`, `cargo xtask deny` (cargo-deny's bans and licences), `cargo fmt
  --check` and clippy `-D warnings`; pre-push runs nothing (the coordinator runs the full tests before pushing,
  atl-108.14). `.pre-commit-config.yaml` holds them.
- ⚠ **Never commit or push with `--no-verify`**, and never edit `.git/hooks` by hand. A hook that
  refuses is right until shown otherwise; fix the code, not the hook.
- `cargo xtask check-deps` and the tests fail when the hooks are not prek's shims of the shared pinned
  prek, or that prek does not exist, so a clone without hooks is caught by its first test run.
  check-deps also refuses a repository with core.bare = true or core.worktree set (ATL-4).
- ⚠ A test that runs git or prek runs it in a temporary directory with every GIT_* variable cleared
  (`atlas_shared::git`, re-exported as `atlas_testkit::git`); a hook's GIT_DIR once reinitialised this repository as bare.
- A test that runs Cargo, nextest, rustc or rustdoc clears inherited tool configuration through
  `atlas_testkit::process` (xtask's `tools::command` does this in test builds): `NEXTEST_*`,
  `CARGO_*`, compiler flags/wrappers and `GIT_*`. Fixture-specific overrides are set afterwards.
  A CI runner's nextest profile must never select a standalone fixture's profile.
- ⚠ **The allowed dependencies change only with a decision.** They are written twice, on purpose:
  `FENCES` in `xtask/src/deps.rs` and the `wrappers` of `deny.toml`'s `[bans] deny` (each fenced crate
  names the only crates that may depend on it directly). check-deps and a test hold the two lists
  equal; change both in one commit, with the decision that allows it.
- A pin is bumped by editing Cargo.toml and running `cargo xtask setup`. prek 0.4.14 is the last on
  Rust 1.95.

## Task tracking

Beads (`bd`, prefix `atl`), since 2026-12-02 (owner), set up as x86jit's: embedded Dolt, no server, no
jsonl export, no bd git hooks (prek owns the hooks). The database lives in the main checkout's
`.beads/` and is gitignored; only `.beads/{.gitignore,README.md,config.yaml,metadata.json}` are
tracked. The database is public: it is pushed to orbatlas's `origin` (`refs/dolt/data`) with
`bd dolt push --no-adopt` after each batch of changes. ⚠ A bd setup command may commit by itself:
check `git log -1` after one, and never let it move `main`.

- The Backlog.md tasks were imported with their ids (`ATL-59.13` is `atl-59.13`) and
  `external_ref` `backlog:ATL-59.13`. Decisions are committed markdown in `docs/decisions/`
  (`decision-N`), not beads.
- One epic per theme; every task under one (`bd create --parent <epic> --no-inherit-labels`).
  Statuses open / in_progress / closed; blocked comes from deps (`bd dep add <blocked> <blocker>`);
  work found along the way gets `--deps discovered-from:<id>`. Priorities P0-P4.
- Pick work with `bd ready --exclude-type epic`; claim it (`bd update <id> --claim`) before code is
  written. Only the coordinator in the main checkout touches beads; agents in worktrees report to
  it. A commit says `Refs: atl-…`; the task is closed after the branch is merged to `main`, with
  `--reason "<sha>: <what landed>"`.
- `--notes` replaces the notes; use `--append-notes` on an existing task.

## Git workflow (owner, 2026-09-30)

- Agents work in their own worktree (`git worktree add ~/src/orbkit-dev/.worktrees/<name> -b <branch>`)
  and never move `main`: no push to `main`, and no change to git settings such as
  `receive.denyCurrentBranch`.
- `main` moves only in the main checkout, by `git merge --ff-only <branch>`, when that checkout is
  clean, the coordinator's full `cargo xtask test` on the owner's Mac has passed before pushing,
  and the Linux `test` workflow on the branch's tip commit is green (owner, 2026-12-15): push
  the branch, then check with `gh run list -R orbkit-dev/orbatlas -b <branch>`. A run on an older
  commit does not count. The coordinator does the merge.
- Never `--no-verify`.
<!-- repoctx:start -->
## Code navigation with `repoctx`

Prefer `repoctx` over `grep`/`find`/wholesale `Read` for structural
questions about this repo. The `repoctx` skill at
`.claude/skills/repoctx/SKILL.md` carries the full command reference
and choose-the-right-tool guidance.

Quick cues:

- "Get oriented in this repo" → `repoctx overview`
- "Where is X defined?" → `repoctx definition X`
- "Show me X and its surrounding code" → `repoctx context X`
- "Explore symbols matching ..." → `repoctx symbols <substring>`
- "Find X everywhere (defs + textual, incl. comments)" → `repoctx search X`
- "Who calls X / what does X call?" → `repoctx callers X` / `repoctx callees X`
- "Trace the call chain from X" → `repoctx callgraph X --depth N --direction up|down|both`
- "What breaks if I change X?" → `repoctx impact X`
- "What does this branch change + its blast radius?" → `repoctx changed --since main`
- "Find dead code / call cycles" → `repoctx deadcode` / `repoctx cycles`
- "What does this file import / what imports module M?" → `repoctx deps <file>` / `repoctx rdeps <module>`
- "Does layer A import layer B?" → `repoctx boundary --from <path> --to <module>`
- "Circular imports / module build order?" → `repoctx import-cycles` / `repoctx modules`
- "Structure of one file" → `repoctx outline <file>`
- "Index health" → `repoctx status`

All read commands auto-index on first run. Default output is TOON for
pipes (token-efficient) and human for TTYs; pass `--json` when piping
into `jq`.

<!-- repoctx:end -->
