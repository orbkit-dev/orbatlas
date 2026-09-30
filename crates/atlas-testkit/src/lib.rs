//! What a test needs to build its own inputs: where each pinned input lives ([`pins`]), and SCE
//! modules compiled from the synthetic C sources with the pinned LLVM ([`sce`]), and ELF images
//! assembled byte by byte ([`elf`], [`imports`]). A dev-dependency
//! only (decision-2), except for xtask, whose `bootstrap` fills the paths [`pins`] names.
//!
//! ⚠ A missing input is an `Err` naming `cargo xtask bootstrap`. A test turns it into a failure,
//! never a skip.
//!
//! ```no_run
//! let dir = std::env::temp_dir().join("my-test");
//! let module = atlas_testkit::sce::build(&dir, &[]).expect("tiny.c builds");
//! assert!(atlas_testkit::sce::EXPORTS.contains(&"fnThreeArgs"));
//! # let _ = (module, atlas_testkit::nid("fnThreeArgs"));
//! ```

pub mod elf;
pub mod imports;
// decision-2 amended (ATL-5.10): pins.toml and the cache are atlas-project's, which atlas-app reads at run time.
pub use atlas_project::pins;
pub mod sce;

// decision-3: the NID and sha256 are atlas-shared's, the one copy every layer uses.
pub use atlas_shared::{nid, sha256, sha256_file, SCE_ALPHABET};
