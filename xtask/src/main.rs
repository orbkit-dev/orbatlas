//! Repository tasks: the dependency rules checked, fake answers recorded from atlas-app.
//!
//! `cargo xtask check-deps` holds the workspace to docs/architecture.md's rules;
//! `cargo xtask record-spike` records ATL-1's answers from ps4-abi's serve (spike.rs);
//! `cargo xtask record-tiny` makes atlas-fake's committed recording from serve's fixtures (tiny.rs);
//! `cargo xtask setup` installs the pinned prek and cargo-deny and the hooks, and
//! `cargo xtask deny` runs cargo-deny's bans (tools.rs, ATL-3).

mod code_views;
mod commands;
mod deps;
mod function_views;
mod spike;
mod tiny;
mod tools;
mod views;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(),
        Some("record-spike") => spike::run(&args[1..]),
        Some("record-tiny") => tiny::run(&args[1..]),
        Some("setup") => tools::setup(),
        Some("deny") => tools::deny(&tools::root().join("Cargo.toml")),
        _ => Err("usage: cargo xtask check-deps | setup | deny \
             | record-spike --ps4-abi <checkout> [--port <n>] | record-tiny [--check]"
            .into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}
