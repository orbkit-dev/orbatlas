//! Repository tasks: the dependency rules checked, fake answers recorded from atlas-app.
//!
//! `cargo xtask check-deps` holds the workspace to docs/architecture.md's rules;
//! `cargo xtask record-spike` records ATL-1's answers from ps4-abi's serve (spike.rs; the owner's
//! own recording, until ATL-5.11 records it from atlas-app on real data);
//! `cargo xtask record` makes atlas-fake's committed recording from atlas-app over tiny.c (record.rs);
//! `cargo xtask setup` installs the pinned prek and cargo-deny and the hooks, and
//! `cargo xtask deny` runs cargo-deny's bans (tools.rs, ATL-3);
//! `cargo xtask bootstrap [--verify]` fetches and verifies every input pins.toml pins (bootstrap.rs,
//! ATL-5.1);
//! `cargo xtask ps4-abi-project [--out <dir>]` makes a scratch project from ps4-abi's committed data
//! and `cargo xtask store-tests` runs the tests that read the owner's store (project.rs, ATL-5.11).

mod bootstrap;
mod code_views;
mod commands;
mod deps;
mod function_views;
mod project;
mod record;
mod spike;
mod tools;
mod views;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(),
        Some("record-spike") => spike::run(&args[1..]),
        Some("record") => record::run(&args[1..]),
        Some("bootstrap") => bootstrap::run(&args[1..]),
        Some("ps4-abi-project") => project::run(&args[1..]),
        Some("store-tests") => project::store_tests(&args[1..]),
        Some("setup") => tools::setup(),
        Some("deny") => tools::deny(&tools::root().join("Cargo.toml")),
        _ => Err(
            "usage: cargo xtask check-deps | setup | deny | bootstrap [--verify] \
             | record-spike --ps4-abi <checkout> [--port <n>] | record [--check] \
             | ps4-abi-project [--out <dir>] | store-tests"
                .into(),
        ),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
