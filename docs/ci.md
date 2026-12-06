# The test workflow

`cargo xtask test` still runs the whole workspace locally, then its doctests. Store tests and
other explicitly ignored tests stay ignored. CI splits that same selection (atl-108.10):

| Job | Work |
| --- | --- |
| `linux-build` (ubuntu-24.04) | Bootstrap without Ghidra; build/list the full workspace and doctests as an independent oracle. Archive only Linux packages, and upload the built xtask/nextest launcher. |
| `linux-test` (six ubuntu-24.04 runners) | Restore already-built inputs, install runtime libraries, and execute the Linux archive with `hash:1/6` through `hash:6/6`. No Cargo, Rust installation or input builds. |
| `doc-tests` (ubuntu-24.04) | Run all doctests except Ghidra consumers' and upload their receipt. |
| `macos-ui` (macos-15) | Build/run only atlas-ui's GPU tests, over atlas-fake. No pinned backend inputs or reference clone. |
| `macos-ghidra` (macos-15) | Build/run the Ghidra consumers and their doctests, in parallel with UI. Verify the unchanged SLA digest. |
| `test` (ubuntu-24.04) | Explicitly check every prerequisite result, including both macOS jobs; compare all execution receipts with the full oracle. The required check keeps its name. |

`lane_packages` / `lane_args` in xtask define the allocation once. Ghidra consumers are
`atlas-app`, `atlas-cli`, `atlas-decomp`, `atlas-image`, `orbatlas` and `xtask`. These exercise
the native decompiler, application settings, or strict SLA verification. UI stays on macOS
because its snapshots differ on Linux/lavapipe (atl-108.2). Every other nextest package runs
on Linux. UI doctests run on Linux because they do not render. There is no allocation input.
Linux never restores, fetches or builds Ghidra; the abandoned Linux libc++ selection is gone.
The macOS build and strict installed/recompiled SLA digest checks are unchanged.

The full nextest listing is built **before** the smaller archive, with `--workspace`, `--profile ci`
and `--ignore-default-filter`. It includes UI and Ghidra tests without executing them. The archive
also builds with `--workspace` and `--profile ci`, using the same default Cargo profile, features,
target and job-wide flags. It narrows transfer with nextest's binary filter (`-E`), **never Cargo
package exclusions**. Exclusions change feature unification: for example a feature enabled by a
macOS package can disappear from a Linux dependency, recompiling it and its consumers. The archive
filter operates after Cargo's identical build, so Cargo reuses every test artifact from the full
listing. Doctest listing follows the archive, keeping other Cargo compilation out of this pair.
Both steps invoke the already-built `target/debug/xtask` directly, so an outer `cargo run -p xtask`
cannot insert a narrower dependency build between them.
Thus narrowing the archive cannot narrow the oracle: a forgotten package still fails the
final comparison. The real Cargo fixture below checks every archive build artifact's `fresh` flag
and proves that reverting to exclusions both rebuilds and loses a feature-gated test.

Every job has a timeout. Pushes and fork pull requests run the workflow; same-repository pull
requests are already covered by pushes. Concurrent runs of the same ref cancel the older run.
A cancelled run cannot satisfy the required check. `always()` on `test` lets it report a failed,
skipped or cancelled prerequisite, even when downstream jobs were skipped.

## Commands and evidence

Test commands live in xtask. `ci archive <file> [cargo selection]` wraps pinned nextest archive;
`ci archive-linux <file> --profile ci` adds the full workspace and a binary filter from the same
lane definition, preserving the inventory's feature graph. Only the
Linux selection is transferred, avoiding the unused UI and Ghidra binaries in every download.
`ci runner <tar>` packages the already-built xtask and pinned nextest with executable modes;
archive runners unpack it and invoke `target/debug/xtask` directly.
`ci list <file> [nextest selection]` records identities from nextest JSON, excluding cases
marked ignored and filter mismatches. `ci run <receipt> [nextest selection]` validates selection
arguments with that listing, forces zero retries and no fail-fast, then derives the receipt from
nextest's **execution results** (`libtest-json-plus`, version 0.1). Only terminal successful test
results count; started, ignored and listed tests do not. Suite metadata supplies binary identity,
and suite pass totals must agree with the parsed results. A failed or incomplete result stream
produces no receipt. Run arguments must also be accepted by nextest list; runner-only shortcuts
such as `--no-run` cannot generate a receipt. Archive runs extract under the checkout, preserving
existing tests' compile-time `CARGO_BIN_EXE_*` paths. The checkout path is the same on the Linux
build and execution runners. After the validating list extracts the archive once, execution
reuses its cargo/binary metadata with explicit workspace/target remaps. Controls reuse the same
binaries too, avoiding repeated decompression without rebuilding.

`ci doc-list <file> [cargo selection]` joins rustdoc's full listing with its `--list --ignored`
listing to mark ignored examples and exclude them from the runnable oracle. The ordinary listing
alone does not mark them. `ci docs <receipt> [cargo selection]` derives its receipt only from
rustdoc's pretty **execution results**, with one test thread so result lines cannot interleave.
Ignored results do not count. `no_run` and `compile_fail` successes do count as checked by rustdoc;
their execution-only name suffixes are removed to match the listing identities. Paths and line
numbers are retained. Listing and result totals must agree with their parsed identities, so a
changed format fails explicitly. No runner receipt is ever copied from a listing.

`ci compare <expected-directory> <receipt-directory>` reads JSON inventories and compares counts,
not sets: every expected identity must appear exactly once, with no extras. Nextest identities
contain the binary id and test name, excluding machine paths and executable hashes, so macOS
and Linux lists can be compared. Ignored tests and partition mismatches do not enter the lists.
An empty full inventory, repeated expected identity, malformed artifact or absent directory fails.
A job failure produces no uploaded successful receipt and also fails the prerequisite check.

`ci results <job>...` reads `ATLAS_CI_NEEDS` (the workflow passes `toJSON(needs)`) and requires an
explicit `success` result for each named job. A successful matrix result requires every partition
to succeed; `fail-fast: false` lets the others finish after a failure.

`ci run-linux`, `ci run-ui` and `ci run-ghidra` derive disjoint nextest filters from the same
allocation. macOS also passes package selections to avoid building unrelated tests.
`ci docs-linux` and `ci docs-ghidra` partition doctests, with UI's on Linux.

`ci reference` clones pins.toml's reference source/path at HEAD, without pinning a commit.
Three attempts use fresh staging directories, short backoff and disabled interactive prompts.
Existing destinations are refused and left untouched. Reference rules and local store tests
are unchanged.

`ci linux-deps` installs the builder's host toolchain and development libraries.
`ci linux-runtime-deps` installs only git and LLVM's shared runtime libraries. No development
packages, window system, Rust, make or native input builds run in a Linux partition.
`test-inputs` restores the exact builder input-cache key with `fail-on-cache-miss: true`.
`ci runtime-inputs` verifies it with fetching/building disabled. Missing or wrong inputs fail;
they never skip tests or trigger a partition build. The hashed partitions contain tests reading
LLVM, mandoc, the FreeBSD trees, ps4libdoc and sce_symbols, so they restore those inputs.

## Checks and controls

The xtask unit tests pair the checks with planted failures:

| Check | Test and control |
| --- | --- |
| All tests exactly once, including doctests | `ci::tests::coverage_accepts_exactly_once_and_refuses_missing_duplicate_and_extra_tests`: remove each identity, duplicate each identity, add an unexpected identity, empty or duplicate the full inventory. |
| Correct nextest selection and stable binary identity | `ci::tests::list_excludes_ignored_and_partition_mismatches_and_keeps_binary_identity`: make an ignored test runnable or remove its partition mismatch; each then appears. Equal names in different binaries remain distinct. |
| Doc identities and CI coverage controls | `ci::tests::docs_keep_names_and_lines_and_missing_or_duplicate_docs_fail`: omit or duplicate a doctest; comparison fails. Missing or changed listing formats fail parsing. |
| Ignored doctest discovery and result receipts | `ci::tests::doc_discovery_marks_ignored_and_receipts_follow_results` and `real_rustdoc_reports_ignored_compile_only_and_executed_examples`: real runnable, ignored, `no_run` and `compile_fail` examples; execute the ignored example or skip a runnable example and comparison rejects the receipt. Absent/malformed summaries fail. |
| Nextest result receipts | `ci::tests::nextest_receipts_require_terminal_results_and_stable_binary_ids` and `real_nextest_receipts_follow_execution_including_ignored_controls`: library, proc-macro, integration and binary identities; start without completing, skip a runnable test, execute an ignored test, corrupt counts or truncate results. Real pinned-nextest executions prove the inclusion/omission controls. |
| Every prerequisite succeeded | `ci::tests::required_jobs_refuse_failure_skipped_cancelled_and_absent_results`: replace each success with failure, skipped or cancelled, or remove its result. |
| Three lanes cover every test and doctest | `ci::tests::three_lanes_cover_real_runner_results_and_docs_exactly_once`: real nextest/rustdoc fixtures for every allocated package. The Linux-only archive is listed and executed via reused extracted metadata, matching the Linux oracle; absent metadata fails. Omit or duplicate each lane: comparison fails. |
| Child tools are independent of CI's environment | `ci::tests::nested_tools_clear_ci_profile_target_flags_and_wrappers` runs the three-lane fixture in a child test process with `NEXTEST_PROFILE=ci`, invalid Cargo target/flags, a missing compiler wrapper and a foreign Git directory. It passes. Control: reintroduce `NEXTEST_PROFILE=ci` in nextest's child environment; the standalone project fails with `profile ci not found`. `atlas-testkit`'s `process::tests::child_tools_clear_configuration_but_keep_host_settings_and_explicit_overrides` plants every tool-variable family; clearing removes all, omitting it exposes all, host settings and intentional overrides survive. |
| List and Linux archive compile tests once | `ci::tests::linux_archive_reuses_the_full_inventory_feature_graph_without_compiling`: a UI dependency enables a Linux crate feature; every Cargo artifact from archiving is fresh after the full listing, and the Linux archive retains the feature-gated test. Control: restore Cargo's old package exclusion; artifacts rebuild and the archive loses that test, failing comparison with the full oracle. |
| Same-commit cache reuse | `ci::mtimes::tests::same_commit_reuses_every_unit_and_touch_rebuilds_consumers`: real Git/Cargo workspace with fresh checkout times; all units stay fresh after restoration. Control: touch one source without restoration; its crate and dependent rebuild, independent units stay fresh. |
| Cross-package embedded inputs | `ci::mtimes::tests::embedded_cross_package_input_rebuilds_its_test_but_unrelated_file_does_not`: an old-dated child changes an input embedded by another package's integration test, without a Cargo dependency; only that test rebuilds. Control: change an unrelated file in the input's package; every unit stays fresh. |
| Directory-watching build scripts | `ci::mtimes::tests::directory_watcher_stays_warm_but_added_deleted_and_renamed_paths_rerun_it`: fresh checkout directories, including an empty directory, do not rerun the script on a same-commit hit. Controls: touch a watched directory, or add, rename, delete a watched file or replace a directory with a file in an old-dated child; each reruns the script. |
| Cold cache provenance | `ci::mtimes::tests::unknown_missing_unrelated_or_wrong_key_provenance_leaves_mtimes_alone`: missing/malformed provenance, unknown commits, non-commit objects, commits outside HEAD history and mismatched keys leave file/directory mtimes and provenance unchanged. Control: the same checkout with trusted provenance gets normalized; dirty tracked sources refuse both restoration and recording. |
| Runtime-only dependencies and missing cached inputs | `ci::tests::archive_runners_install_only_runtime_dependencies` contrasts builder/development packages with runtime packages. `bootstrap::tests::control_under_an_empty_home_every_input_is_missing` verifies the same no-Ghidra input selection under an empty synthetic home: every required input fails and nothing is created. |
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

The latter controls change actual execution; the receipts reflect the changed runner results.
They exercise the artifact comparison over genuinely incomplete or overlapping executions. Cancelling an
upstream job exercises the cancelled-result path.

## Source times and build caches

Every job restoring `target/debug` uses `build-cache`. Its first post-restore step runs
`rustc --edition=2024 -D warnings xtask/restore-mtimes.rs` to compile a small entry point outside
the cache, then invokes it with `restore` and the actual restored cache key. This happens
**before any Cargo invocation**, including the xtask launcher and its domain dependencies.
The entry point shares `xtask/src/ci/mtimes.rs` with `cargo xtask ci restore-mtimes <cache-key>`;
there is no Python in the tool chain. Both entry points reuse atlas-shared's Git environment
isolation. Checkouts fetch complete history.

Immediately before each successful builder saves, `cargo xtask ci cache-state <cache-key>`
records HEAD and that exact primary key in `target/debug/ci-source-state`. Restore never
rewrites this provenance. A missing/unknown commit, a commit outside HEAD's history, malformed
provenance or a key differing from the actual restored key means a cold restore: leave checkout
mtimes alone. Dirty tracked sources refuse normalization or provenance recording.

On a trusted restore, every tracked file and checkout source directory (including empty
directories and the root) receives the fixed timestamp 2000-01-01 UTC, older than all cached
build outputs. Git metadata and ignored build/input directories retain their times. Then
`git diff --name-only --no-renames -z <cached-commit> HEAD` identifies changed paths, including
both names of renames and deleted paths. Existing changed paths and all their existing parent
directories receive the current time. Cargo's own dep-info and build-script watches identify
the consumers across packages; no fingerprints are removed and no package consumers guessed.
This remains correct when a child commit predates the cached build. Unchanged directory
watches stay fresh too.

Build primary keys contain OS, architecture, toolchain/dependency inputs and github.sha, with a
restore prefix omitting the SHA. Only successful `linux-build` and `macos-ghidra` jobs save,
on exact-key misses: at most one Linux and one macOS entry per commit. UI and doc/final jobs
restore only. macos-ghidra also lists/builds UI tests before saving a new cache, without executing
or rendering them; this keeps UI products available without two competing macOS cache writers.
The full inventory and GPU receipt still come from independent execution jobs.
The build key version advances to v4 so potentially stale v3 products are never reused; the
first run needs a cold build before subsequent runs can demonstrate warm reuse.

`CARGO_INCREMENTAL=0` excludes incremental state. Build paths contain target/debug and Cargo's
registry/index/git cache, not nextest archives, receipts or generated reference outputs.
Archive partitions restore no target cache. Input caches now contain LLVM's unpacked version
directory instead of its compressed download: restoring zstd cache directly avoids the repeated
xz verification/unpack on every runner. Ghidra is in macOS's input paths only; UI restores no
input cache at all. Tool/input keys are shared across commits until their pins change.

Capacity estimates, to be measured on runners: Linux build 1–2 GB, full macOS build 1–2 GB,
Linux unpacked-input cache compressed by Actions 2–3 GB, macOS inputs 1.6–2.5 GB, tools under
0.1 GB per OS. The latest set is about 5.8–9.7 GB; old commit entries are evicted under the
10 GB quota. No partition entries or duplicated LLVM download archives are saved. Eviction can
cause a cold builder; archive runners require that builder's exact input cache rather than
silently rebuilding. Archives disable redundant artifact compression and expire after two days.

### Coordinator's cache evidence

Run this commit twice, then a child commit touching only one leaf crate (for example atlas-ui),
with toolchain/dependency inputs unchanged. In the logs look for:

1. Second run: exact build-cache key hit, source-mtime log with `0 changed paths`, no workspace
   `Compiling ...` lines in the archive/UI/Ghidra build steps, and no new cache save.
2. Child run: primary-key miss and parent-prefix restore, changed-path count matching Git, `Compiling
   atlas-ui` only where that package is built (plus actual reverse dependencies if applicable),
   unrelated packages remain fresh, then a save under the child's SHA. The macOS writer lists UI
   too, so both jobs' logs must be inspected. A different crate also rebuilds its dependents.
3. Partition logs: restore the exact input key, download the small runner and Linux-only archive;
   no cargo invocation, Rust install, bootstrap downloads or native compilation. A missing cache
   is red. Every selected test must still complete and appear in a runner-derived receipt.
4. Final `test`: every prerequisite succeeds and every identity appears exactly once. Use the
   dispatch omission/duplication/skip/failure controls above to demonstrate rejection in CI.

No such hosted reruns were dispatched by this builder. The local synthetic Cargo test proves
same-commit and child-commit behavior, including a child dated before cached build products.
The coordinator must supply the actual hosted logs and wall times before claiming the target.

## Test child processes

`atlas_testkit::process` is the sibling of its shared Git helper. `without_tool_env` removes all
`NEXTEST_*`, `CARGO_*`, `GIT_*` and `RUST*` settings, plus `CARGO` and `NEXTEST`. This includes
compiler flags/wrappers, rustup selection and custom target lookup. `command` applies it to the inherited
environment and explicitly disables host-configured compiler wrappers, so fixture builds do
not use a shared compiler cache. Tests apply intentional overrides afterwards (for example a
fixture's own `CARGO_TARGET_DIR`). No test changes its parent's environment.

xtask's tool-command factory applies that helper in test builds, including nextest listing,
archiving and execution, cargo metadata, doctests, the mtime fixtures, cargo-deny and tool probes.
Git fixture commands also use the existing shared Git isolation. Ordinary xtask invocations
continue to honor the user's Cargo/nextest settings. The standalone fixtures need no explicit
`--profile default` workaround: all child operations see the fixture's own configuration.

## Timing budget

Cold run 47652588712 (round 4) spent 15 minutes in Linux setup and 25.5 minutes in the full
test build/list. The archive then began another compilation and hit the old 45-minute limit.
The archive now reuses the full feature graph; that second compilation is removed. A cache miss
after a key change remains a normal supported run. Timeouts allow cold work plus margin:

| Job | Supplied cold measurement | Timeout and provision beyond measurement |
| --- | --- | --- |
| linux-build | 15 setup + 25.5 build/list = 40.5 min before remaining work | 75 min: 34.5 min for doc listing, archiving, uploads/cache save and margin |
| linux-test, each | Prior run 47600953333: 9 setup + 4 download + 9 tests = 22 min | 40 min: 18 min margin, conservatively retaining the older, heavier setup baseline |
| doc-tests | Setup reached 15 min on Linux; no completed cold doctest job supplied | 60 min: provision 45 min for docs, artifacts and margin; total needs hosted measurement |
| macos-ui | 23 min total | 40 min: 17 min margin |
| macos-ghidra | 9 setup + 26.5 build/tests = 35.5 min before remaining work | 75 min: 39.5 min for docs, warming UI cache products, uploads/save and margin |
| final test | Failed-run result command compiled xtask for 4.5 min on a miss | 20 min: 15.5 min for checkout/cache/artifact fan-in, comparison and margin |

These allowances include work not separately measured, rather than inventing cold totals for
cancelled or skipped jobs. In the next hosted run, the archive may report Cargo's `Finished`
freshness check but should have **no `Compiling` lines** after the full listing. Check that the
archive invocation retains `--workspace`, `--profile ci` and the job-wide flags, with no package
exclusions. The independent full inventory and execution receipts must still match exactly once.

Run 47600953333's supplied measurements: approximately 65 minutes overall; linux-build setup
9 minutes and archive/build 21.5 minutes; each Linux partition setup 9 minutes, download 4 minutes
and tests 9 minutes; combined macOS UI/Ghidra job 55 minutes. These are baseline observations,
not timings of this change.

| Cost above two minutes | Change and remaining cost |
| --- | --- |
| 21.5 min warm Linux archive rebuild | Normalize file/directory mtimes against the cached commit; Cargo rebuilds consumers of changed paths only. Compression/listing still cost time. |
| 9 min setup on each Linux partition | Download prebuilt launcher; require already-built input cache; install runtime libraries only. |
| 4 min full archive download per partition | Transfer only Linux test binaries; keep the independent full inventory. Actual smaller transfer time needs measurement. |
| Repeated LLVM unpack within setup (not separately timed in supplied log) | Cache unpacked LLVM, omitting the downloaded xz archive; UI needs neither. No separate cost is invented. |
| 55 min combined macOS job | Independent UI/Ghidra jobs run concurrently and reuse workspace products; Ghidra verification and every test remain. |
| 9 min Linux tests per partition | Retained: execution checks and controls are required. |

Expected warm job budgets, including setup/transfers/cache saves (estimates, not measurements):

| Job | Expected duration |
| --- | --- |
| linux-build | 4–7 min |
| linux-test, each of six (after build) | 11–15 min |
| doc-tests (after build) | 3–6 min |
| macos-ui | 10–18 min |
| macos-ghidra | 18–27 min |
| final test (after all jobs) | 1–2 min |

Expected critical path is about 20–29 minutes with caches present. Ghidra is likely the long
pole; the Linux build-plus-partition path can also dominate. Cold runs and source changes
that rebuild many dependents can exceed this budget. Only the coordinator's runs can establish
Linux runtime library completeness, macOS GPU parity, actual cache sizes/eviction and transfers,
artifact fan-in and matrix semantics, and whether two warm runs meet thirty minutes.
