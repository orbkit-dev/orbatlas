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

## Task tracking

Backlog.md in `.backlog`, prefix `ATL`, tracked. Work through the CLI. `--notes` replaces the notes
and `--append-notes` appends; `--dep` replaces the whole list. A status change rides with the commit
that does the work.
