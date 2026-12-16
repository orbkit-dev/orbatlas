//! Pre-Cargo entry point for the same Rust implementation as `cargo xtask ci restore-mtimes`.
//! Compiled directly with rustc: launching Cargo first would rebuild xtask's domain dependencies.

#[path = "../crates/atlas-shared/src/git.rs"]
mod git;
#[path = "src/ci/mtimes.rs"]
mod mtimes;

fn main() -> Result<(), String> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    match args.as_slice() {
        [verb, prefix] if verb == "restore-keys" => {
            print!("{}", mtimes::restore_keys(&root, prefix)?);
            Ok(())
        }
        [verb, key] if verb == "restore" => mtimes::restore(&root, key),
        [verb, key] if verb == "record" => mtimes::record(&root, key),
        _ => Err(
            "usage: restore-mtimes <restore|record> <cache-key> | restore-keys <key-prefix>".into(),
        ),
    }
}
