//! Repository tasks: the dependency rules checked, fake answers recorded from atlas-app.
//!
//! `cargo xtask check-deps` holds the workspace to docs/architecture.md's rules;
//! `cargo xtask record-spike` records ATL-1's answers from atlas-app over the reference data and the
//! owner's store (spike.rs, the owner's own recording, ATL-6);
//! `cargo xtask record` makes atlas-fake's committed recording from atlas-app over tiny.c (record.rs);
//! `cargo xtask setup` installs the pinned prek, cargo-deny and cargo-nextest and the hooks,
//! `cargo xtask deny` runs cargo-deny's bans (tools.rs, ATL-3) and `cargo xtask test` every test,
//! by the pinned cargo-nextest (tools.rs, ATL-26);
//! `cargo xtask bootstrap [--verify]` fetches and verifies every input pins.toml pins (bootstrap.rs,
//! ATL-5.1);
//! `cargo xtask store-tests` runs the tests that read the owner's store (store_tests.rs, ATL-5.11);
//! `cargo xtask screenshots` draws the user's guide's images again (screenshots.rs, ATL-33);
//! `cargo xtask icon` renders OrbKit's logo to the PNGs (icon.rs, ATL-50).

mod bootstrap;
mod deps;
mod icon;
mod record;
mod screenshots;
mod spike;
mod store_tests;
mod tools;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(),
        Some("record-spike") => spike::run(&args[1..]),
        Some("record") => record::run(&args[1..]),
        Some("bootstrap") => bootstrap::run(&args[1..]),
        Some("store-tests") => store_tests::run(&args[1..]),
        Some("screenshots") => screenshots::run(&args[1..]),
        Some("icon") => icon::run(&args[1..]),
        Some("setup") => tools::setup(),
        Some("deny") => tools::deny(&tools::root().join("Cargo.toml")),
        Some("test") => tools::test(&args[1..]),
        _ => Err(
            "usage: cargo xtask check-deps | setup | deny | test [<nextest's arguments>] \
             | bootstrap [--verify] \
             | record-spike | record [--check] \
             | store-tests | screenshots | icon [--check]"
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
