//! Where a person's store is: `ORBATLAS_STORE`, else `store = "<path>"` in
//! `~/.config/orbatlas/config.toml`; and the project orbatlas opens when given none,
//! `project = "<path>"` in the same file (ATL-10). Both paths are the person's, so they live in
//! neither the project file nor any repository. The environment is read once, into a [`Locator`], so a test
//! passes its own and nothing reads the person's store by accident.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::store::Store;
use crate::{io, Error, Result};

/// Names the store in place of the configuration file.
pub const STORE_ENV: &str = "ORBATLAS_STORE";
/// The configuration file, below the home directory.
pub const CONFIG: &str = ".config/orbatlas/config.toml";

/// What locating a store reads: the home directory and `ORBATLAS_STORE`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locator {
    pub home: Option<PathBuf>,
    pub store_var: Option<OsString>,
}

impl Locator {
    /// `HOME` and `ORBATLAS_STORE` of this process.
    pub fn from_process() -> Locator {
        Locator {
            home: std::env::var_os("HOME").map(PathBuf::from),
            store_var: std::env::var_os(STORE_ENV),
        }
    }

    /// `~/.config/orbatlas/config.toml`.
    pub fn config_path(&self) -> Result<PathBuf> {
        let home = self.home.as_ref().ok_or("HOME is not set")?;
        Ok(home.join(CONFIG))
    }

    /// The store the configuration file names, if it names one.
    pub fn configured(&self) -> Result<Option<PathBuf>> {
        self.configured_path("store")
    }

    /// The project the configuration file names, if it names one: what orbatlas opens when given
    /// no project.
    pub fn configured_project(&self) -> Result<Option<PathBuf>> {
        self.configured_path("project")
    }

    /// The path `key = "<path>"` names in the configuration file. No file, no key and an empty
    /// string are none; a value that is not a string is refused.
    fn configured_path(&self, key: &str) -> Result<Option<PathBuf>> {
        let config = self.config_path()?;
        let text = match std::fs::read_to_string(&config) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io(&config)(e)),
        };
        let table: toml::Table = text
            .parse()
            .map_err(|e| Error(format!("{}: {e}", config.display())))?;
        match table.get(key) {
            None => Ok(None),
            Some(toml::Value::String(s)) if s.is_empty() => Ok(None),
            Some(toml::Value::String(s)) => Ok(Some(PathBuf::from(s))),
            Some(_) => Err(Error(format!(
                "{}: {key} is not a string (`{key} = \"<path>\"`)",
                config.display()
            ))),
        }
    }

    /// `ORBATLAS_STORE`, else the configuration file's store. None configured, or a directory that
    /// holds no manifest, is an error that says how to make one.
    pub fn locate(&self) -> Result<Store> {
        let root = match self.store_var.as_ref().filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => self.configured()?.ok_or_else(|| {
                Error(format!(
                    "no store configured: {} names none (`store = \"<path>\"`) and {STORE_ENV} is \
                     not set. Make one with `store init <dir>` (docs/project-file.md)",
                    self.config_path()
                        .map_or_else(|e| e.0, |p| p.display().to_string())
                ))
            })?,
        };
        Store::open(&root)
    }

    /// Name `store` in the configuration file, keeping what else it holds. A file that names
    /// another store is refused: which store the tool reads is the person's decision.
    pub fn configure(&self, store: &Store) -> Result<PathBuf> {
        let config = self.config_path()?;
        let root = std::fs::canonicalize(&store.root).map_err(io(&store.root))?;
        match self.configured()? {
            Some(s) if s == root => return Ok(config),
            Some(s) => {
                return Err(Error(format!(
                    "{} names another store, {}; edit it by hand to change stores",
                    config.display(),
                    s.display()
                )))
            }
            None => {}
        }
        let parent = config.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(parent).map_err(io(parent))?;
        let mut text = match std::fs::read_to_string(&config) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(io(&config)(e)),
        };
        if text
            .parse::<toml::Table>()
            .is_ok_and(|t| t.contains_key("store"))
        {
            return Err(Error(format!(
                "{} names an empty store; edit it by hand",
                config.display()
            )));
        }
        if text.is_empty() {
            text.push_str("# orbatlas: where the binaries it reads live (docs/project-file.md)\n");
        } else if !text.ends_with('\n') {
            text.push('\n');
        }
        let path = root
            .to_str()
            .ok_or_else(|| Error(format!("{}: not UTF-8", root.display())))?;
        text.push_str(&format!("store = {}\n", toml::Value::String(path.into())));
        std::fs::write(&config, text).map_err(io(&config))?;
        Ok(config)
    }
}

/// A directory as a person types it in a dialog: `~` and `~/…` are below `home` (a shell's
/// meaning, which nothing else gives a typed path), an absolute path is itself, and any other is
/// below `base`. Without a home, `~` is an ordinary name.
pub fn typed_path(typed: &str, home: Option<&Path>, base: &Path) -> PathBuf {
    let typed = typed.trim();
    let below_home = match typed.strip_prefix('~') {
        Some("") => Some(""),
        Some(rest) => rest.strip_prefix('/'),
        None => None,
    };
    match (below_home, home) {
        (Some(rest), Some(home)) => home.join(rest.trim_start_matches('/')),
        _ if Path::new(typed).is_absolute() => PathBuf::from(typed),
        _ => base.join(typed),
    }
}
