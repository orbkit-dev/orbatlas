//! What a test needs to build its own inputs: where each pinned input lives ([`pins`]), SCE modules
//! compiled from the synthetic C sources with the pinned LLVM ([`sce`]), and the reference data the
//! outputs are held to ([`reference`]), with the fixtures written for the tests beside the
//! synthetic sources ([`synthetic`]), and what a test makes once for every test binary after, keyed
//! by its inputs and the code that made it ([`shared`]). A dev-dependency only (decision-2), except for xtask, whose
//! `bootstrap` fills the paths [`pins`] names. ELF images assembled byte by byte, which need no
//! platform knowledge, are atlas-elftest's (decision-12).
//!
//! ⚠ A missing input is an `Err` naming `cargo xtask bootstrap`. A test turns it into a failure,
//! never a skip.
//!
//! ```no_run
//! let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
//! let module = atlas_testkit::sce::build(&dir, &[]).expect("tiny.c builds");
//! assert!(atlas_testkit::sce::EXPORTS.contains(&"fnThreeArgs"));
//! # let _ = (module, atlas_testkit::nid("fnThreeArgs"));
//! ```

// The one GIT_* clearing helper, atlas-shared's.
pub use atlas_shared::git;
// decision-2 amended (ATL-5.10): pins.toml and the cache are atlas-project's, which atlas-app reads
// at run time; the inputs as a test finds them on this machine are here.
pub mod cil;
pub mod pins;
pub mod process;
pub mod reference;
pub mod rename;
pub mod sce;
pub mod sce_symbols;
pub mod shared;
pub mod temp;

// decision-3: the NID and sha256 are atlas-shared's, the one copy every layer uses.
pub use atlas_shared::{nid, sha256, sha256_file, SCE_ALPHABET};

/// A file written for the tests, `crates/atlas-testkit/synthetic/<name>` (the synthetic sources and
/// fixtures carried from ps4-abi's abi-core/tests/synthetic).
pub fn synthetic(name: &str) -> std::path::PathBuf {
    sce::synthetic_dir().join(name)
}
