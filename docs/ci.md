# The test workflow

`cargo xtask test` still runs the whole workspace locally, then its doctests. Store tests and
other explicitly ignored tests stay ignored. CI splits that same selection (atl-108.10):

| Job | Work |
| --- | --- |
| `linux-build` (ubuntu-24.04) | Bootstrap, build one full-workspace nextest archive, list every runnable test without a package or default filter, and list workspace doctests. Upload the archive and independent expected inventories. |
| `linux-test` (six ubuntu-24.04 runners) | Run `!package(atlas-ui)` from the archive, partitioned by `hash:1/6` through `hash:6/6`. Upload one successful-run receipt per partition. |
| `doc-tests` (ubuntu-24.04) | Run workspace doctests once and upload their receipt. |
| `macos-ui` (macos-15) | Build and run `atlas-ui` only, with the owner's snapshot renderer, and upload its receipt. |
| `test` (ubuntu-24.04) | Always check every prerequisite result explicitly; then compare the receipt multiset with the full inventory. This remains org-infra's required check. |

Only UI tests execute on macOS. Their snapshots differ on Linux/lavapipe (atl-108.2).
The Linux archive includes UI test binaries so the expected list comes from nextest's full
workspace list independently of the job filters; listing them renders nothing. No other test
is excluded for Linux. A Linux-specific failure must be diagnosed, not filtered away.

Every job has a timeout. Pushes and fork pull requests run the workflow; same-repository pull
requests are already covered by pushes. Concurrent runs of the same ref cancel the older run.
A cancelled run cannot satisfy the required check. `always()` on `test` lets it report a failed,
skipped or cancelled prerequisite, even when downstream jobs were skipped.

## Commands and evidence

All run steps call xtask. `ci archive <file> [cargo selection]` wraps the pinned nextest archive;
`ci list <file> [nextest selection]` records identities from nextest JSON. `ci run <receipt>
[nextest selection]` lists and runs with the same arguments, forces zero retries and no fail-fast,
and writes its receipt only after success. Run arguments must also be accepted by nextest list;
runner-only shortcuts such as `--no-run` cannot generate a receipt. Archive runs extract under
the checkout, preserving existing tests' compile-time `CARGO_BIN_EXE_*` paths. The checkout path
is the same on the Linux build and execution runners.

`ci doc-list <file> [cargo selection]` lists rustdoc tests; `ci docs <receipt> [cargo selection]`
lists and then runs them. Rustdoc identities include source paths and line numbers. Its reported
listing counts must match the parsed identities, so a changed output format fails explicitly.
The current workspace's one doctest is `no_run`: rustdoc checks its compilation as before.

`ci compare <expected-directory> <receipt-directory>` reads JSON inventories and compares counts,
not sets: every expected identity must appear exactly once, with no extras. Nextest identities
contain the binary id and test name, excluding machine paths and executable hashes, so macOS
and Linux lists can be compared. Ignored tests and partition mismatches do not enter the lists.
An empty full inventory, repeated expected identity, malformed artifact or absent directory fails.
A job failure produces no uploaded successful receipt and also fails the prerequisite check.

`ci results <job>...` reads `ATLAS_CI_NEEDS` (the workflow passes `toJSON(needs)`) and requires an
explicit `success` result for each named job. A successful matrix result requires every partition
to succeed; `fail-fast: false` lets the others finish after a failure.

`ci reference` clones the source and path from pins.toml's `[reference]`, at HEAD without pinning
a commit. Three attempts use fresh staging directories, with a short backoff and interactive Git
prompts disabled, before reporting failure. Existing destinations are refused and left untouched.
`ci linux-deps` installs the host C/C++ build environment, make, zlib, xz, LLVM runtime libraries
and the development libraries needed to compile eframe/winit. Bootstrap selects pins.toml's
`linux-x64` LLVM archive on ubuntu-24.04, builds native Ghidra (no Java) and mandoc with that LLVM.

## Checks and controls

The xtask unit tests pair the checks with planted failures:

| Check | Test and control |
| --- | --- |
| All tests exactly once, including doctests | `ci::tests::coverage_accepts_exactly_once_and_refuses_missing_duplicate_and_extra_tests`: remove each identity, duplicate each identity, add an unexpected identity, empty or duplicate the full inventory. |
| Correct nextest selection and stable binary identity | `ci::tests::list_excludes_ignored_and_partition_mismatches_and_keeps_binary_identity`: make an ignored test runnable or remove its partition mismatch; each then appears. Equal names in different binaries remain distinct. |
| Doc identities and CI coverage controls | `ci::tests::docs_keep_names_and_lines_and_missing_or_duplicate_docs_fail`: omit or duplicate a doctest; comparison fails. Missing or changed listing formats fail parsing. |
| Every prerequisite succeeded | `ci::tests::required_jobs_refuse_failure_skipped_cancelled_and_absent_results`: replace each success with failure, skipped or cancelled, or remove its result. |
| Clone retry | `ci::tests::clone_retries_transient_failures_but_exhaustion_is_red`: succeed on attempt three; persistent failures still return an error. |

The coordinator can dispatch the workflow on this branch with these `control` inputs. These
are deliberately red runs, not merge candidates:

| Input | Expected evidence |
| --- | --- |
| `none` | Normal run; each inventory identity appears once and `test` succeeds. |
| `fail-partition` | Partition 1 deliberately fails before running tests; `test` rejects `linux-test: failure`. |
| `skip-ui` | Only `macos-ui` is skipped; every other test job succeeds, and `test` rejects `macos-ui: skipped`. |
| `omit-test` | Partition 1 skips at least one selected test; all test jobs succeed but `test` fails comparison with `ran 0 times`. |
| `duplicate-test` | Partition 1 executes a selected test a second time; all test jobs succeed but `test` fails comparison with `ran 2 times`. |

The latter controls change actual execution and list the same changed selection. They exercise
the artifact comparison over genuinely incomplete or overlapping execution lists. Cancelling an
upstream job exercises the cancelled-result path.

## The thirty-minute target

Six hashed partitions aim to reduce the previous thirty-minute test stage to roughly five
minutes plus imbalance and bootstrap, while the UI runs independently. This is a starting point,
not a measured claim: the coordinator measures two normal runs on the branch after caches warm.
Record overall wall time, Linux build, each partition, doctests, macOS UI, bootstrap and artifact
transfer durations. A single slow test, partition imbalance or the macOS job can still dominate.

The Linux builder and macOS job save separate Rust caches, including workspace crates and failed
build progress. Keys include OS, architecture, toolchain/dependency inputs and commit, with the
Rust cache action's fallback reuse across commits. Partitions, doctests and the final job restore
the Linux build cache without writing it. This cache serves the xtask launcher and doctest build;
nextest execution always uses the uploaded archive. Each test runner restores pinned tools and
inputs separately by OS, architecture and their pin files. Linux bootstrap therefore never uses
macOS binaries. LLVM stays compressed in the inputs cache to avoid saving its multi-gigabyte
unpacked tree. Archives disable redundant artifact compression and expire after two days.

Only Actions runs can establish Linux portability of every existing test, hosted-runner GPU
snapshot parity, cache hits and transfer/disk costs, artifact fan-in and matrix result semantics,
and the actual warm wall time. Local YAML parsing and command checks do not establish those.
