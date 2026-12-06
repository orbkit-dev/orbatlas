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

By default only UI tests execute on macOS. Their snapshots differ on Linux/lavapipe (atl-108.2).
The Linux archive includes UI test binaries so the expected list comes from nextest's full
workspace list independently of the job filters; listing them renders nothing. The explicit
`ghidra-on-macos` dispatch fallback moves the complete Ghidra consumer crates and their doctests
to macOS, as described below; the same full inventory and comparison apply.

Every job has a timeout. Pushes and fork pull requests run the workflow; same-repository pull
requests are already covered by pushes. Concurrent runs of the same ref cancel the older run.
A cancelled run cannot satisfy the required check. `always()` on `test` lets it report a failed,
skipped or cancelled prerequisite, even when downstream jobs were skipped.

## Commands and evidence

All run steps call xtask. `ci archive <file> [cargo selection]` wraps the pinned nextest archive;
`ci list <file> [nextest selection]` records identities from nextest JSON, excluding cases
marked ignored and filter mismatches. `ci run <receipt> [nextest selection]` validates selection
arguments with that listing, forces zero retries and no fail-fast, then derives the receipt from
nextest's **execution results** (`libtest-json-plus`, version 0.1). Only terminal successful test
results count; started, ignored and listed tests do not. Suite metadata supplies binary identity,
and suite pass totals must agree with the parsed results. A failed or incomplete result stream
produces no receipt. Run arguments must also be accepted by nextest list; runner-only shortcuts
such as `--no-run` cannot generate a receipt. Archive runs extract under the checkout, preserving
existing tests' compile-time `CARGO_BIN_EXE_*` paths. The checkout path is the same on the Linux
build and execution runners.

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

`ci run-linux` / `ci run-macos` select complementary nextest lanes; the macOS lane also
selects packages for compilation so normal runs still build only UI there.
`ci docs-linux` / `ci docs-macos` split doctests only in fallback mode; otherwise Linux runs
them all and macOS writes an empty receipt. `ATLAS_CI_GHIDRA_OS` accepts only `linux` (default)
or `macos`. All jobs inherit it from the dispatch input, so their selections stay consistent.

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
| Ignored doctest discovery and result receipts | `ci::tests::doc_discovery_marks_ignored_and_receipts_follow_results` and `real_rustdoc_reports_ignored_compile_only_and_executed_examples`: real runnable, ignored, `no_run` and `compile_fail` examples; execute the ignored example or skip a runnable example and comparison rejects the receipt. Absent/malformed summaries fail. |
| Nextest result receipts | `ci::tests::nextest_receipts_require_terminal_results_and_stable_binary_ids` and `real_nextest_receipts_follow_execution_including_ignored_controls`: library, proc-macro, integration and binary identities; start without completing, skip a runnable test, execute an ignored test, corrupt counts or truncate results. Real pinned-nextest executions prove the inclusion/omission controls. |
| Every prerequisite succeeded | `ci::tests::required_jobs_refuse_failure_skipped_cancelled_and_absent_results`: replace each success with failure, skipped or cancelled, or remove its result. |
| Ghidra lanes cover every test and doctest | `ci::tests::both_ghidra_lanes_cover_real_runner_results_and_docs_exactly_once`: real nextest/rustdoc fixtures for every moved package plus an ordinary Linux package, in both modes. Drop the macOS lane or duplicate it: comparison fails. |
| Pinned Linux C++ library | `bootstrap::tests::linux_libcxx_requires_pinned_headers_and_transitive_runtime_libraries`: flat/per-target layouts; remove each header or runtime library in turn and selection fails instead of using host libstdc++. |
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

## The thirty-minute target

Six hashed partitions aim to reduce the previous thirty-minute test stage to roughly five
minutes plus imbalance and bootstrap, while the UI runs independently. This is a starting point,
not a measured claim: the coordinator measures two normal runs on the branch after caches warm.
Record overall wall time, Linux build, each partition, doctests, macOS UI, bootstrap and artifact
transfer durations. A single slow test, partition imbalance or the macOS job can still dominate.

The Linux builder and macOS job alone save build caches, **after the whole job succeeds**.
The shared `build-cache` composite uses explicit `actions/cache/restore`: its primary key contains
OS, architecture, toolchain/dependency inputs and `github.sha`; its restore prefix omits only the
SHA. Both writers save that exact primary key, only on an exact-key miss. A failed build saves
nothing. Thus a source-only commit can restore its predecessor and save newer workspace products;
an incomplete failed build cannot freeze a shared immutable entry. Reruns of one SHA create at
most one Linux and one macOS build entry. Partitions, doctests and the final job only restore.
`CARGO_INCREMENTAL=0` keeps incremental state out of these caches; paths include `target/debug`
and Cargo's downloaded registry/index/git objects, excluding archives, test inventories/receipts
and test-generated outputs. This cache serves the xtask launcher and doctest build; nextest
execution always uses the uploaded archive.

Capacity estimates (compressed, to be measured on hosted runners): Linux build 1–2 GB, macOS UI
build 0.5–1 GB, inputs 2–2.5 GB on Linux and 1.6–2 GB on macOS, tools under 0.1 GB per OS:
about 5.3–7.7 GB for the newest pair and shared inputs/tools. The input estimate includes the
already-compressed LLVM archives ([release assets](https://github.com/llvm/llvm-project/releases/expanded_assets/llvmorg-22.1.8):
1.81 GB Linux, 1.38 GB macOS), plus source checkouts and native tools. Older commit entries are
automatically evicted under
GitHub's 10 GB repository quota; they are fallback acceleration, never required for correctness.
There are no per-partition build entries. Inputs/tools keys stay fixed until their pins change.
LLVM stays compressed in the inputs cache to avoid saving its multi-gigabyte unpacked tree.
Archives disable redundant artifact compression and expire after two days.

Cache control for the coordinator: run two source-only commits with unchanged dependency and
toolchain inputs. The second must show a new primary-key miss, a restore-prefix hit on the first,
and a successful save under its own SHA. Repeat that SHA: an exact hit and no new save. A failed
builder must have no save step. Partitions/docs/final must never save build entries. The old
`shared-key` plus `key` configuration fails this control because the primary key never advances.

## Ghidra on Linux: libc++ attempt and macOS fallback

Run 47584565985 passed macOS UI (28 minutes cold) and failed Linux bootstrap: its SLA hash was
`c836cab8c74f7794d1ca8c85b520287f4455800c5c28305962938ececb8b4bd9`, versus the unchanged
`b8476951754449bed32a4ad56adc53db2985e33f880164deff81b8468d6c9943` pin. The skipped
partitions/docs and red required `test` check demonstrated the failure gate.

The coordinator retrieved the actual Linux SLA from run 47589288097. After the four-byte
`sla\x04` header, both files decode to 4,475,469 bytes. macOS hashes to
`784f134e33e418fd4ae760cd6c514b008d1b5f307554b800d1dee2a3bd296424`, Linux to
`f09decf2f51c3c77e9ae8413b853f9b74339640b299fa394eae52ab9ca396595`. The byte multisets
are equal, with 105,118 changed bytes in offsets 3157084–3265792. The decoded specification
really differs; per-OS pins would accept different specifications and are not permitted.

Bootstrap previously compiled Ghidra with pinned clang++ but the host's C++ library: SDK libc++
on macOS, libstdc++ on Linux. Different ordering of equivalent elements is a plausible cause,
not yet a proven one. The pinned LLVM 22.1.8 [release configuration](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/clang/cmake/caches/Release.cmake)
includes libc++, libc++abi and libunwind in its default runtimes; the
[release workflow](https://github.com/llvm/llvm-project/blob/llvmorg-22.1.8/.github/workflows/release-binaries.yml)
uses that configuration. The binary archive could not be downloaded locally (sandbox DNS), so
CI must establish its actual contents. Bootstrap now requires a complete flat or per-target
libc++ installation under the unpacked pinned LLVM root. `-nostdinc++`, explicit `-isystem`
paths and `-stdlib=libc++` select its headers; `-L` and `-stdlib=libc++` select its libraries.
An ELF DT_RPATH points to that directory, including for indirect libc++abi/libunwind dependencies.
Both `sleigh` and `decomp` use the same compile/link selections; `obj/sleigh.log` stays beside
the objects. Missing components fail with a diagnostic, never fall back to libstdc++.

The local SDK's `_LIBCPP_VERSION` is 220106, while pinned LLVM is 220108. The hosted SDK may
also differ. Matching the library family does not promise identical ordering across versions.
The next normal CI run must show the selected pinned libc++ paths, both binaries building and
running without a loader error, and bootstrap verifying the **same b8476951… digest** twice
(the installed SLA and one recompiled during verification), plus decomp's smoke check. Then
all Linux partitions, doctests, macOS UI and the final full-inventory comparison must pass.
If the archive lacks components or the digest still differs, the run must fail; the failure-only
`linux-ghidra-sla` artifact remains and retains any SLA produced. A missing-component failure
before SLA generation may have no SLA to upload. No new digest is accepted.

If that attempt fails, dispatch the same branch with **`ghidra-on-macos: true`**. This is an
explicit alternate allocation, not an automatic recovery that masks a failing check. The
`macos-ui` job runs these whole crates, with UI and their doctests:

| Crate | Why it belongs on macOS in fallback mode |
| --- | --- |
| `atlas-decomp` | Runs the native decompiler over synthetic inputs. |
| `atlas-image` | `ghidra_image` integration tests load/decompile its XML through Ghidra. |
| `atlas-app` | Decompiles synthetic projects and checks recorded application output. |
| `atlas-cli` | Command tests use application settings, which require the Ghidra binary. |
| `orbatlas` | Front-end tests exercise application opening/settings. |
| `xtask` | Verifies all pinned inputs, recompiles SLA and runs decomp; recording checks use the app. |

Every remaining crate stays in the six Linux partitions. Linux still builds the full archive
and independent full inventories. In this mode only, `ci bootstrap` omits Ghidra on Linux;
ordinary `bootstrap` and `bootstrap --verify` still require it everywhere, and macOS still
verifies the unchanged pin. Inputs cache keys include the mode and bootstrap source so a
Ghidra-free Linux cache cannot satisfy normal setup. The unchanged final compare rejects any
missing, repeated or unexpected result in either mode, including doctests. Existing dispatch
controls (`omit-test`, `duplicate-test`, `fail-partition`, `skip-ui`) remain available.

The fallback sacrifices much of the speedup: its macOS lane builds backend crates and runs them
without the six-way Linux partitioning. Using the original 25.5-minute build and 30-minute test
stage as a conservative baseline, allow roughly 30–40 minutes warm and up to 60–65 minutes cold,
plus setup/transfers; these are estimates, not measurements. Its timeout is 90 minutes (40 in
normal mode). macOS build cache size may grow to roughly 1–2 GB. A SHA whose normal UI-only cache
was already saved cannot replace that immutable entry during fallback; a subsequent source
commit dispatched in fallback mode can save the expanded build products. The coordinator must measure
two warm runs; fallback does not claim to meet the thirty-minute target.

### Round 3: fallback run 47594114706

The pinned libc++ attempt produced the same Linux `c836cab8…` SLA as libstdc++; switching
C++ libraries did not remove the decoded ordering difference. The owner is deciding between
keeping Ghidra consumers on macOS and accepting a Linux digest. This round changes neither
the pins nor the allocation: the coordinator dispatched this run with `ghidra-on-macos: true`.

The coordinator supplied these job timings (cold):

| Job | Duration | Result |
| --- | --- | --- |
| `linux-build` | 36.6 min | Passed |
| `doc-tests` | 11 min | Passed |
| `linux-test` (six partitions) | 16–27 min per partition | Five failed, one passed |
| `macos-ui` (UI plus Ghidra consumers) | 60.7 min | Passed |

All 15 failures were atlas-generate site/parity tests: the leak filter mistook console
`/tmp/…` strings for Linux host paths because Linux's scratch root is `/tmp`. Generic roots
shared with a console now receive the generic rule, including its console-string exemption.
Specific host homes, stores, working directories and scratch directories remain forbidden
even inside console strings. Non-console text remains subject to all host paths.
`console_paths_under_generic_host_roots_pass_on_every_host`,
`linux_scratch_paths_in_header_comments_are_still_refused`,
`console_strings_holding_the_hosts_home_are_still_refused` and
`console_strings_holding_specific_host_directories_are_still_refused` in atlas-generate's
`site` tests inject host paths independently of the OS. Their controls remove console
provenance, the leaked path, or the identifying host directory, respectively.

With round 1's advancing build caches and the tools/input caches populated for fallback mode,
allow roughly **30–40 minutes warm overall**, subject to measurement. This is the existing
fallback estimate, not a measured warm result or a claim that the thirty-minute target is met.
`macos-ui` is the expected long pole: its Ghidra consumers run in one job. Linux's build must
finish before its six partitions start; their combined warm path, including input verification
and archive transfer, can also constrain the total. Both builder jobs passed and were eligible
to save their caches despite the later partition failures; the immutable-key caveat for an
earlier UI-only macOS entry still applies. Two successful warm runs are still needed to
establish the actual duration.

Only Actions runs can establish Linux portability of every existing test, hosted-runner GPU
snapshot parity, cache hits and transfer/disk costs, artifact fan-in and matrix result semantics,
and the actual warm wall time. Local YAML parsing and command checks do not establish those.
