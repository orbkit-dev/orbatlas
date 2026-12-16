//! Pre-Cargo entry point for CI source mtimes, artifact integrity and phase measurements.
//! Compiled directly with rustc: launching Cargo first would rebuild xtask's domain dependencies.

#[path = "src/ci/artifacts.rs"]
mod artifacts;
#[path = "../crates/atlas-shared/src/git.rs"]
mod git;
#[path = "src/ci/mtimes.rs"]
mod mtimes;
#[path = "src/ci/timings.rs"]
mod timings;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    match args.as_slice() {
        [verb, args @ ..] if verb == "timing" => timings::run(args),
        [verb, args @ ..] if verb == "artifact" => artifacts::run(args),
        [verb, prefix] if verb == "restore-keys" => {
            print!("{}", mtimes::restore_keys(&root, prefix)?);
            Ok(())
        }
        [verb, key] if verb == "restore" => mtimes::restore(&root, key),
        [verb, key] if verb == "record" => mtimes::record(&root, key),
        _ => Err(
            "usage: restore-mtimes <restore|record> <cache-key> | restore-keys <key-prefix> | artifact <manifest|download> ... | timing <phase|start|end> ...".into(),
        ),
    }
}
