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

## First Linux run: unresolved Ghidra evidence

Run 47584565985 passed macOS UI (28 minutes cold) and failed Linux bootstrap because its built
`x86-64.sla` hashed to `c836cab8c74f7794d1ca8c85b520287f4455800c5c28305962938ececb8b4bd9`,
versus the macOS pin `b8476951754449bed32a4ad56adc53db2985e33f880164deff81b8468d6c9943`.
The consequent skipped partitions/docs and red required `test` check demonstrate the failure gate.
Other Linux inputs verified; no Linux test portability result is available yet.

The SLA has a four-byte `sla`/version header and a zlib-compressed packed specification (pinned
Ghidra's `slaformat.cc`, `compression.cc`). The cached macOS file decodes to 4,475,469 bytes,
SHA-256 `784f134e33e418fd4ae760cd6c514b008d1b5f307554b800d1dee2a3bd296424`.
Recompressing those bytes using upstream zlib 1.3.1 reproduces the macOS encoded hash exactly,
not Linux's. This does **not** establish equality of the decoded Linux specification. The Linux
file was not retained by that run and cannot be reconstructed from its digest. Strict verification
and test allocation therefore remain unchanged pending the owner's evidence decision. A new
failure-only `linux-ghidra-sla` artifact retains the actual built file for comparison. No Linux pin
is accepted solely on the reported hash. If decoded content differs, Ghidra-dependent tests must
stay on macOS and the split/inventory must be updated together after that decision.

Only Actions runs can establish Linux portability of every existing test, hosted-runner GPU
snapshot parity, cache hits and transfer/disk costs, artifact fan-in and matrix result semantics,
and the actual warm wall time. Local YAML parsing and command checks do not establish those.
