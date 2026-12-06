# The test workflow

`cargo xtask test` still runs the whole workspace locally, then its doctests. Store tests and
other explicitly ignored tests stay ignored. CI splits that same selection (atl-108.10):

| Job | Work |
| --- | --- |
| `linux-build` (ubuntu-24.04) | Bootstrap without Ghidra; build/list the full workspace and doctests as an independent oracle. Archive only Linux packages, and upload the built xtask/nextest launcher. |
| `linux-test` (six ubuntu-24.04 runners) | Download this run’s verified input artifact, install runtime libraries, and execute the Linux archive with `hash:1/6` through `hash:6/6`. No Cargo, Rust installation or input builds. |
| `doc-tests` (ubuntu-24.04) | Download this run’s inputs, library build and Cargo registry artifacts; run Linux doctests offline and upload their receipt. |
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
`test-runtime` downloads `linux-test-inputs`, uploaded by the successful `linux-build` in this run. `ci runtime-inputs` verifies it with fetching/building disabled. Missing or wrong artifact contents fail; an Actions cache miss never reaches a partition. Tests never skip or trigger a partition build. The hashed partitions contain tests reading
LLVM, mandoc, the FreeBSD trees, ps4libdoc and sce_symbols, so they all receive those inputs.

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
| Measured cache capacity and single writers | `ci::cache::tests::ceilings_include_overlap_and_refuse_over_budget_or_undeclared_caches` admits the exact 587,197,312-byte Linux payload; controls reinstate its old ceiling, reduce 25% headroom, restore the retired Linux input entry (9,240 MB), raise the budget above 8 GB, request an undeclared/retired entry or exceed a ceiling by one byte. `workflow_requires_same_run_handoffs_and_single_bounded_writers` removes each artifact producer, adds a raw cache writer, allows a second macOS writer, restores Linux input caching, removes its retirement summary or removes input packing; each fails. |
| Oversize saves are visible | `ci::cache::tests::oversized_payload_reports_omission_and_reason_in_run_summary` writes `save=false` and appends the exact omission reason without destroying earlier summary content. Controls: an admitted payload enables saving without a false omission, and omitting the summary destination produces no report. |
| Offline artifact handoff | `ci::cache::tests::offline_doctests_reuse_handed_off_libraries_even_without_any_cache` builds real Cargo libraries and executes a doctest, removes target/, restores only the artifact and executes offline with every library fresh. Control: remove a required rlib; Cargo rebuilds it. A synthetic input roundtrip succeeds after removing its original installation; without extraction the input is absent. `library_handoff_keeps_build_inputs_and_drops_linked_tests` retains libraries, metadata, proc macros and fingerprints; controls plant a linked suite and incremental object and prove both are excluded. |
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

Standalone Rust entry points are declared in `Cargo.toml`'s
`workspace.metadata.standalone-rust-roots`. The fixture source check walks each entry point's
module tree, including test modules, and still reports undeclared or orphaned Rust files.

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

Build primary keys (`libs-v1`) contain OS, architecture, toolchain/dependency inputs and
`github.sha`, with a restore prefix omitting the SHA. Only `linux-build` and `macos-ghidra`
save the respective OS's new library entry. `macos-ui` restores but never saves. The Ghidra
writer warms **only UI's library target**, not its dozens of integration executables. The
full oracle and actual GPU execution remain independent.

`ci pack-build` retains rlibs, rmeta, proc-macro shared libraries, dep-info, build-script outputs,
fingerprints and source provenance. It omits linked test/application executables, incremental
state and loose compiler objects. Cargo rebuilds missing executables normally. This cuts the
largest measured entry, the 6,198 MB Linux target, whose linked copies save little compared
with their capacity cost. Cargo registry data is no longer duplicated in every build cache.
`CARGO_INCREMENTAL=0` remains job-wide. No full macOS target cache is saved.

## Cache capacity and artifact handoffs

Run 47659296601 attempt 2 had seven listed entries totalling **13,058 MB** (the supplied
rounded sizes), versus GitHub's 10 GB repository quota. The current Linux build plus current
Linux/macOS inputs alone were 11,364 MB. Eviction explains both the cold builder and the red
partitions. A cache is now optional everywhere. There is no `fail-on-cache-miss` and no legacy
input-key fallback. At most one pin generation per OS is read/written; macOS UI never writes tools
or inputs. Key changes can still evict older entries; a missing entry bootstraps normally.

All saved values are explicit zstd-packed files, so `ci cache-size <entry> <file>` measures
exact payload bytes before saving. Entries above their ceiling are logged and **not saved**;
the successful build/artifact handoff still completes. `save-cache` is the only raw Actions
cache writer. `ci cache-budget`, run in the workflow and before each save, checks the declared
ceilings, overlap and writer/handoff wiring. Raising the total above 8,000 decimal MB fails.
The declaration is `.github/cache-budget.toml`; the hard upper budget is also checked in Rust.

Run 47675497981 supplies the current measurements below (the coordinator supplied rounded
MB except Linux libraries, whose packed file is exactly **587,197,312 bytes**). These are
decimal MB for the calculation. Tool sizes are approximately 20 MB each. Each active ceiling
is **measured bytes × 1.25, rounded up to a whole decimal MB**; the declaration now records the
measurement too, and Rust rejects a ceiling that does not implement that rule.

| Entry | Measured MB | +25% ceiling MB | Generations | Budgeted MB | Sole writer / restorers |
| --- | ---: | ---: | ---: | ---: | --- |
| `libs-v1-Linux-X64-…-<sha>` | 587.197312 | 734 | 2 | 1,468 | linux-build / later linux-build |
| `libs-v1-macOS-ARM64-…-<sha>` | 508 | 635 | 2 | 1,270 | macos-ghidra / later macos-ui and macos-ghidra |
| `inputs-v4-Linux-X64-<pins>` (retired) | 2,885 | 3,607 if retained | 1 | **0** | No writer or restorer; linux-build bootstraps and packs the same-run artifact |
| `inputs-v4-macOS-ARM64-<pins>` | 2,276 | 2,845 | 1 | 2,845 | macos-ghidra / later macos-ghidra |
| `tools-v2-Linux-X64-<pins>` | ~20 | 25 | 1 | 25 | linux-build / later linux-build |
| `tools-v2-macOS-ARM64-<pins>` | ~20 | 25 | 1 | 25 | macos-ghidra / later macos-ui and macos-ghidra |
| **Active total** | **4,506.394624 including library overlap** | | | **5,633** | |

Keeping every entry would require **9,240 MB**, exceeding the 8,000 MB working budget.
Retiring Linux inputs removes 3,607 MB of declared capacity, leaving **2,367 MB** below the
working budget and **4,367 MB** below the repository quota. Both current/next library entries
remain accounted for. The exact round-7 Linux build payload now fits, where the old 550 MB
ceiling omitted it on both attempts. Linux native inputs remain mandatory: bootstrap runs on
every builder, packs its verified installation, and uploads it before consumers start. The
existing same-run artifact path does not depend on reusable input caching.

The choice uses the following **time-per-GB estimates**, not isolated per-cache benchmarks:

| Entry | Approximate avoided work per restore | Estimated minutes saved / decimal GB |
| --- | --- | ---: |
| Linux inputs, 2.885 GB | At most about 9 min: older cold setup 15 min versus round-7 setup 6 min; part of this difference may be tools/build work | at most ~3.1 |
| Linux libraries, 0.587 GB | About 7–10 min of build work; the report contains 1,693 s of summed non-test library units (~7.1 min at four fully occupied slots), plus setup reuse | ~12–17 |
| macOS libraries, 0.508 GB | About 10 min for UI: round-6 cold UI 23.5 min versus round-7 UI 13 min, though these are different revisions | ~20 |
| macOS inputs, 2.276 GB | Roughly 20–25 min of round-7 cold-to-warm Ghidra setup saving, after allowing for library/tool reuse; only the total cold 60 min versus warm 30.5 min is supplied | ~9–11 |
| Tools, ~0.020 GB per OS | Even 30 s avoiding pinned installs pays for the small payload | ~25 or more |

These proxies put Linux inputs last. The logs do not isolate every restore's causal saving;
the next hosted run should record bootstrap and restore durations separately. This sacrifices
Linux setup time to retain useful library products on both operating systems. It does **not**
claim that retiring this cache alone meets the thirty-minute target.

Oversize entries still log their byte count/ceiling and return successfully with `save=false`.
They also append `Cache <name> not saved`, the byte count, ceiling and cold-next-run consequence
to **GITHUB_STEP_SUMMARY**. An admitted payload enables the guarded Actions save without falsely
claiming the upload already succeeded. The Linux setup summary explicitly reports its retired
input cache and required bootstrap on every run. Exact cache hits need no new save. Existing
legacy/other-branch caches persist until GitHub evicts them; this builder deletes none. The
budget bounds the requested run/next-run working set, not arbitrary concurrent branch history.

The builder uploads **artifacts**, which do not consume the 10 GB Actions cache quota:

| Artifact | Producer | Consumers | Contents |
| --- | --- | --- | --- |
| linux-test-runner | linux-build | six partitions, doc-tests, final test | Executable xtask and pinned nextest, modes preserved by tar |
| linux-test-inputs | linux-build, after bootstrap verification on hit or miss | six partitions, doc-tests | Exactly the pinned LLVM, mandoc, FreeBSD, ps4libdoc and sce_symbols installations, no Ghidra or duplicate LLVM download |
| linux-test-archive | linux-build | six partitions | Linux-selected nextest executables and metadata |
| linux-doc-build | linux-build | doc-tests | Library/build-script/fingerprint tar plus Cargo registry (including extracted sources), warmed with the exact `docs-linux` selection |
| test-expected / test-ran-* | oracle / respective executor | final test | Independent inventories and execution receipts |
| linux-build-timings / macos-ghidra-timings | respective builder | coordinator | Cargo HTML timing reports |

Artifacts expire after two days. The native input installation is packed read-only; the
builder uploads the verified restored archive on a hit and freshly packs it after a miss.
No consumer consults an evictable input cache or waits for a concurrent/later cache writer.
The doc job restores library provenance/source mtimes before invoking Cargo, unpacks the
builder's registry, and runs `docs-linux --offline` through the handed-off xtask. It installs
runtime libraries only. Its setup no longer bootstraps tools or inputs or recompiles xtask.
The final gate also uses the runner artifact; jq first refuses any failed prerequisite even
if the builder failed before producing that artifact. The existing Rust per-job result check
and independent inventory comparison still run on successful prerequisites.

### Coordinator's cache evidence

Run this commit twice and then a child touching one leaf crate. Inspect:

1. `cache budget: 5633/8000 MB`, Linux/macOS library ceilings 734/635 MB, and the Linux
   input-cache retirement summary. No Linux input restore/save should run. An oversized cache
   must appear in both the log and job summary with its reason; verify an actual library hit
   before calling the next build warm.
2. A trusted same-commit library restore normalizes `0 changed paths`. Library units should be
   fresh; missing linked executables intentionally compile/link again. On a child, Cargo
   additionally rebuilds consumers of changed paths. Source-mtime fixture controls still apply.
3. Partitions and docs download **this run's** input/runner artifacts, even with no repository
   caches. A cold cache is slower and green. Docs should report no library `Compiling` lines;
   rustdoc still compiles and executes the examples it checks.
4. Final `test` requires every prerequisite and every test/doctest identity exactly once. Use
   dispatch omission/duplication/skip/failure controls to prove rejection in hosted CI.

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

## Compilation evidence and timing budget

Round 6, run 47659296601 attempt 1, was green in 64 minutes: linux-build 31.5,
partitions 4–8 each, doc-tests 6, macos-ui 23.5 and macos-ghidra 60. Attempt 2 lost
its build and inputs caches; Linux rebuilt for 31 minutes and the partitions failed in
20 seconds. Doc setup alone cost 17 minutes for about 2.5 minutes of doctests.

The Linux log prints `Compiling atlas-cli` at 15:33:28 and its next new package at
15:54:11. Those **progress messages are not per-unit durations**: Cargo can have other
compilers/linkers running in parallel. In particular the full oracle also builds dozens
of UI integration binaries. The old log has no `--timings` report, so it cannot establish
that atlas-cli alone used those 21 minutes. No Linux attribution or 4-core extrapolation
is claimed from the local numbers below.

The CLI has one main binary (also built with its unit tests) and nine integration targets;
the integrations invoke `CARGO_BIN_EXE_atlas-cli`, not copies of main.rs. It has no build
script, LTO setting, codegen-units setting or previous per-package opt-level override.
Workspace dev code was at opt-level 2, line-tables-only debug; dependencies at opt-level 3.
Local macOS `cargo test -p atlas-cli --no-run --timings -j 4` with `CARGO_INCREMENTAL=0`
identified a fixable cost in optimizing the CLI's adapter/JSON code:

| Setting | Main test unit | Main executable | Longest integration unit | Build wall time |
| --- | ---: | ---: | ---: | ---: |
| opt-level 2, first comparison | 32.05 s | 14.80 s | 2.40 s | 135 s, including newly compiled dependencies |
| opt-level 1, dependencies warm | 21.58 s | 10.87 s | 1.57 s | 22.15 s |
| opt-level 0, dependencies warm | 3.12 s | 1.47 s | 0.61 s | 3.87 s |
| control: restore opt-level 2, touch main.rs only | 25.92 s | 12.35 s | integrations fresh | 26.06 s |

Only `[profile.dev.package.atlas-cli] opt-level = 0` changes. Domain crates remain optimized
at 2, third-party dependencies at 3; assertions, overflow checks and line tables remain.
The repeated old-setting control shows that the adapter optimization cost returns independently
of dependency compilation. The scoped CLI suite checks behavior under the new setting.
This proves a local 8–10x improvement for the main units, **not** a measured Linux 21-minute
cause or a guaranteed proportional CI saving.

Linux full listing and macOS Ghidra runs now request `--timings`; HTML reports upload even
on failure as `linux-build-timings` and `macos-ghidra-timings`. Open the longest build's report,
read the `atlas-cli` bin and bin(test) rows, and sort the slowest units. Distinguish their
actual durations from the overlapping UI links and domain builds. The list/archive pair
must still show no `Compiling` in the archive step. Record cold and repeated-run values
before asserting the Linux cause or the thirty-minute goal.

| Cost | Change |
| --- | --- |
| 6,198 MB Linux target cache, plus input generations, exceeds repository quota | Bounded library-only caches; macOS input caching only, no raw/unbounded saves |
| Partitions require evictable input cache | Same-run verified input artifact, hit or miss |
| 17 min doctest setup for 2.5 min tests | Same-run input, library and registry artifacts; offline Cargo; no bootstrap or xtask build |
| Ghidra writer compiles every UI integration binary merely to fill a cache | Warm only UI's library target; no full macOS target cache |
| CLI adapter's opt-level 2 compilation | Package-only opt-level 0, measured comparison and old-setting control above |
| Final gate compiles xtask on a miss | Use builder's executable runner artifact after explicit prerequisite checks |

Round 7, run **47675497981**, is the current evidence: attempt 1 green in **60 min**;
attempt 2 green in **43.5 min**, but Linux's library restore missed because 587,197,312 bytes
exceeded the 550 MB ceiling. Its full list rebuilt for **23m 07s**; archiving reused that
build (**0.31 s**). The Linux-only doctest graph warm-up compiled for **1m 59s**. Attempt 2
jobs were Linux build 33.5 min, partitions 4–9.5 min, docs 4 min, UI 13 min and Ghidra
30.5 min (setup 2.5 min, test step 27.5 min).

### Linux test-binary costs for the owner's decision

The supplied `linux-build-timings/cargo-timing.html` embeds Cargo's `UNIT_DATA`. The table
counts targets ending in `(test)` and separately targets containing `"test" (test)` for
integration binaries. All durations are the sum of those units' wall times, **not elapsed
job time**; several units overlap on four cores. Cargo gives `sections: null` for these
units, so it does **not** expose pure linker-only seconds. These compile/link totals are
the available proxy for summed link cost; reporting them as measured linker time would
be incorrect. No integration binaries are merged in this task.

| Crate | Test binaries (unit + integration) | Integration binaries | Summed integration compile/link s | Summed all test compile/link s |
| --- | ---: | ---: | ---: | ---: |
| atlas-api | 4 | 3 | 14.17 | 31.75 |
| atlas-app | 111 | 110 | 993.82 | 1167.60 |
| atlas-choices | 17 | 16 | 46.65 | 55.04 |
| atlas-cli | 10 | 9 | 3.58 | 21.00 |
| atlas-decomp | 13 | 12 | 57.67 | 81.34 |
| atlas-elftest | 1 | 0 | 0.00 | 0.17 |
| atlas-external | 12 | 11 | 18.26 | 28.08 |
| atlas-fake | 12 | 11 | 249.26 | 313.66 |
| atlas-format | 8 | 7 | 43.40 | 58.17 |
| atlas-generate | 26 | 25 | 125.12 | 137.19 |
| atlas-image | 9 | 8 | 17.68 | 18.14 |
| atlas-measure | 32 | 31 | 85.02 | 106.48 |
| atlas-probe | 27 | 26 | 44.01 | 45.81 |
| atlas-project | 5 | 4 | 5.16 | 6.11 |
| atlas-shared | 1 | 0 | 0.00 | 1.68 |
| atlas-testkit | 7 | 6 | 4.90 | 5.91 |
| atlas-ui | 75 | 74 | 1431.18 | 1479.11 |
| orbatlas | 3 | 2 | 25.49 | 33.85 |
| xtask | 1 | 0 | 0.00 | 35.50 |

In particular, atlas-app's **110 integration binaries cost 993.82 s in aggregate** and span
**299.69 s** (start 887.65, last end 1187.34). One expensive target, `mcp_submit`, costs
141.45 s; the many others commonly cost 8–12 s. Consolidating them might save roughly
**2–4 min of Linux elapsed build time**, if repeated linking dominates; 993.82 / 4 = 248.46 s
is a four-slot work estimate before paying for the merged binary. It cannot remove 16.6 min
from the job, and the actual saving needs an owner-authorized before/after experiment. A merged
large test crate may increase compilation cost and affect parallel scheduling. The coordinator
can propose that separate decision; this patch preserves every existing test target.

Other slow units are atlas-app's library **217.65 s**, its unit tests **173.78 s**,
atlas-fake's library **155.26 s**, its `demangled` integration **119.12 s**, and atlas-ui's
library **131.93 s**. CLI test units together cost only **21.00 s**. The report therefore
confirms that the old CLI progress-message attribution was wrong.

### Expected warm jobs with library caches restored

These are estimates for an unchanged commit, including setup, packing and transfers. Libraries
and build scripts are retained, but **linked test executables are excluded from the cache**:
nextest still compiles/links the test targets above. Linux setup also rebuilds native inputs
because their reusable cache is retired. A source change can rebuild additional dependents.

| Job | Round-7 attempt 2 observed | Expected with this policy | Timeout |
| --- | --- | --- | --- |
| linux-build | 33.5 min, library miss | **27–36 min**: ~9–13 setup/bootstrap, ~15–19 list/links, ~2–4 doctest graph/packing/uploads | 75 min |
| linux-test, each of six, after build | 4–9.5 min | **4–9.5 min**; verified same-run artifacts, no compilation | 40 min |
| doc-tests, after build | 4 min | **about 4 min**; same-run offline libraries/registry | 60 min |
| macos-ui | 13 min | **about 13–15 min**; library cache retained | 40 min |
| macos-ghidra | 30.5 min | **about 30–32 min**; library and native input caches retained | 75 min |
| final test, after all jobs | small gate | **under 1 min** | 20 min |

The expected critical path is therefore roughly **32–46 min**, depending mainly on Linux
bootstrap/network and remaining test links. A warm run under thirty minutes is **not established**:
Ghidra alone already measured 30.5 min, and library-only caches leave substantial test linking.
A fully cold run remains supported by the unchanged timeouts (round-7 full cold observed 60 min).
The first changed-commit run can also rebuild xtask due to its embedded policy/action inputs.
The coordinator must confirm the new Linux save, a subsequent actual restore, bootstrap cost
without the retired input cache, and the per-job times on hosted runners.
