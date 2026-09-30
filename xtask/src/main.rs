//! Repository tasks: the dependency rules checked, fake answers recorded from atlas-app.
//!
//! `cargo xtask check-deps` holds the workspace to docs/architecture.md's rules;
//! `cargo xtask record-spike` records ATL-1's answers from ps4-abi's serve (spike.rs).

mod deps;
mod spike;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check-deps") => deps::run(),
        Some("record-spike") => spike::run(&args[1..]),
        _ => Err(
            "usage: cargo xtask check-deps | record-spike --ps4-abi <checkout> [--port <n>]".into(),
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
