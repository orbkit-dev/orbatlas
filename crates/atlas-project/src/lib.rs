//! A data repository opened as a project: its project file, the store of binaries, the pins it was made with, and where
//! the pinned tools are ([`pins`]: pins.toml read, and the cache `cargo xtask bootstrap` fills; decision-2
//! amended).
//!
//! The project file is docs/project-file.md; the store is ps4-abi's decision-32, carried over
//! with its layout and manifest unchanged, so a store ps4-abi filled opens here.
#![forbid(unsafe_code)]

pub mod locate;
pub mod pins;
pub mod project;
pub mod store;

pub use locate::Locator;
pub use project::{Finding, Pin, Project, ProjectFile, Tool, PROJECT_FILE};
pub use store::{Added, Dumped, ReadDump, ReadTitle, Row, Store, Titled};

/// Why something was refused or could not be read. Its text names the file and what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<String> for Error {
    fn from(s: String) -> Self {
        Error(s)
    }
}

impl From<&str> for Error {
    fn from(s: &str) -> Self {
        Error(s.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// An I/O error named by its path.
pub(crate) fn io(path: &std::path::Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |e| Error(format!("{}: {e}", path.display()))
}

/// Lower-case hexadecimal of `n` characters.
pub(crate) fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
