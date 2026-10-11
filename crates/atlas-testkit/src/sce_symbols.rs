//! A synthetic sce_symbols list (decision-20, ATL-65): what a test is given in place of the pinned
//! checkout, which carries no licence and is never read by a test. Its names are invented, of the
//! shape of the list's own; none of them is a name of the real list.

use std::path::{Path, PathBuf};

/// The invented commit the synthetic list is at.
pub const COMMIT: &str = "5ce5000000000000000000000000000000000001";

/// The names its `ps4_names.txt` lists.
pub const NAMES: &[&str] = &["sceAtlasInventedOpen", "sceAtlasInventedClose"];

/// The files it holds, in the order they are read.
pub const FILES: &[&str] = &["ps4_names.txt", "aerolib.csv"];

/// The list written into `dir`: [`NAMES`] in `ps4_names.txt`, and an `aerolib.csv` line that lists
/// the NID of [`NAMES`]'s first beside another name, which does not hash to it.
pub fn write(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let names: String = NAMES.iter().map(|n| format!("{n}\n")).collect();
    let pairs = format!("{} sceAtlasInventedMislisted\n", crate::nid(NAMES[0]));
    for (file, text) in [(FILES[0], names), (FILES[1], pairs)] {
        let path = dir.join(file);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// The list as a test's settings name it: its directory (written once per process, under the
/// system's temporary directory), [`COMMIT`] and [`FILES`].
pub fn synthetic() -> (PathBuf, String, Vec<String>) {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let dir = DIR.get_or_init(|| {
        let dir =
            std::env::temp_dir().join(format!("atlas-testkit-sce-symbols-{}", std::process::id()));
        write(&dir).unwrap_or_else(|e| panic!("{e}"));
        dir
    });
    (
        dir.clone(),
        COMMIT.to_string(),
        FILES.iter().map(|f| f.to_string()).collect(),
    )
}
