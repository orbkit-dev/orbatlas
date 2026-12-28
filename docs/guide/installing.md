# Installing

Build on macOS ARM64 with Xcode Command Line Tools installed, or on Linux x64 or ARM64.
CI builds orbatlas on x64 Linux and runs the tests there that need neither a display nor
Ghidra's decompiler. The desktop application on Linux, and Linux on ARM64, are **untested**. You need git, curl, tar (with xz
support), make, a host C/C++ build environment and [rustup](https://rustup.rs).
`rust-toolchain.toml` selects Rust 1.95, including rustfmt and clippy; rustup installs
it when Cargo first runs. There are no binary releases yet; those come once orbatlas settles.

From the root of your source clone, run these in order:

```sh
cargo xtask setup
cargo xtask bootstrap
cargo build --release -p orbatlas -p atlas-cli
```

Setup installs the pinned prek, cargo-deny and cargo-nextest and the commit hooks.
Bootstrap reads `pins.toml`: it downloads and unpacks LLVM, checks out sparse FreeBSD
9 and 11 trees, ps4libdoc, sce_symbols and ps5rs's list of names, and builds Ghidra's native decompiler and
mandoc with the pinned LLVM. It does not need a console or a store.
The release executables are `target/release/orbatlas` and `target/release/atlas-cli`.

The inputs live in `~/.cache/ps4-abi-*`, named for reuse of ps4-abi's cache.
Bootstrap preserves downloaded archives and source checkouts, reporting incorrect
inputs for you to inspect. Build products can be replaced on retry: mandoc's
extracted `src` and `bin` directories and its `built` marker are recreated when
it rebuilds.
Repeating bootstrap reuses and verifies existing inputs.

On 2026-10-23 the cached inputs at the commits and versions in `pins.toml` occupied
about **8.3 GB** on macOS ARM64: LLVM 7.88 GB, the two FreeBSD trees 0.20 GB,
ps4libdoc 0.15 GB, sce_symbols 0.034 GB, Ghidra 0.030 GB and mandoc 0.016 GB.
These are allocated sizes measured with `du -sk` on the pinned cache directories
(GB = 1,000,000,000 bytes; ps5rs's list, pinned since, is 0.026 GB), not download sizes or a peak-space requirement.
Rust's toolchain, Cargo downloads, setup's tools and this clone's `target/` need
additional space; Linux's disk use has not been measured. There is no measured
cold-install time yet: downloads depend on your connection, and setup, the native
tools and the release Rust build depend on your machine. The first run includes all
of those builds; later runs reuse their products.

A clone of [orbdata](https://github.com/orbkit-dev/orbdata) supplies the measured data
and names. Without a store you can read that project, edit names and generate headers,
manuals and the site. Reading the console's code and measuring or regenerating its
measurements need your own store of console binaries. That store is private, outside
the repositories, and is never distributed with orbatlas or orbdata.

Continue with [Getting started](getting-started.md) to configure and open a project.
