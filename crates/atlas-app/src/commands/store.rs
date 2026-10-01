// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `store`: the store every binary is read from (ps4-abi decision-32, docs/project-file.md), as
//! ps4-abi's `store` ran it (carried from its probe-cli at f6c51e4), over atlas-project's `Store`.
//! The store is located by the [`Locator`] the caller passes: `ORBATLAS_STORE`, else the
//! configuration file. 0 done, 1 refused.

use std::path::{Path, PathBuf};

use atlas_project::store::MANIFEST;
use atlas_project::{Added, Locator, Store};

use super::Io;

/// One `store` subcommand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreCommand {
    /// Make a store in the directory and name it in the configuration file.
    Init(PathBuf),
    /// A dump of a console's modules, laid out as on the console.
    AddFirmware {
        dump: PathBuf,
        platform: String,
        firmware: String,
    },
    /// A caller corpus: a title, or Sony's applications with an id given.
    AddCallers {
        dir: PathBuf,
        id: Option<String>,
        platform: Option<String>,
    },
    /// A raw capture of the console's log.
    AddHardware(PathBuf),
    List,
    Verify,
    Path,
}

/// The store `locator` names, as `store` reads it.
pub fn located(locator: &Locator) -> Result<Store, String> {
    locator.locate().map_err(|e| e.to_string())
}

/// `store <command>`.
pub fn store(command: &StoreCommand, locator: &Locator, io: &mut Io<'_>) -> i32 {
    let failed = |io: &mut Io<'_>, e: String| {
        io.err(&format!("FAILED  {e}"));
        1
    };
    if let StoreCommand::Init(dir) = command {
        return init(dir, locator, io);
    }
    let s = match located(locator) {
        Ok(s) => s,
        Err(e) => return failed(io, e),
    };
    let added = match command {
        StoreCommand::AddFirmware {
            dump,
            platform,
            firmware,
        } => s.add_firmware(dump, platform, firmware),
        StoreCommand::AddCallers { dir, id, platform } => {
            s.add_callers(dir, id.as_deref(), platform.as_deref())
        }
        StoreCommand::AddHardware(log) => s.add_hardware(log),
        StoreCommand::List => {
            return match s.list() {
                Ok(lines) => {
                    io.out(&s.root.display().to_string());
                    for l in lines {
                        io.out(&format!("  {l}"));
                    }
                    0
                }
                Err(e) => failed(io, e.to_string()),
            }
        }
        StoreCommand::Verify => {
            return match s.verify() {
                Ok((n, faults)) if faults.is_empty() => {
                    io.out(&format!(
                        "{}: {n} file(s), each what {MANIFEST} records",
                        s.root.display()
                    ));
                    0
                }
                Ok((_, faults)) => {
                    for f in &faults {
                        io.err(&format!("{}: {f}", s.root.display()));
                    }
                    failed(
                        io,
                        format!("{} fault(s) in {}", faults.len(), s.root.display()),
                    )
                }
                Err(e) => failed(io, e.to_string()),
            }
        }
        StoreCommand::Path | StoreCommand::Init(_) => {
            io.out(&s.root.display().to_string());
            return 0;
        }
    };
    match added {
        Ok(a) => {
            report(&a, io);
            0
        }
        Err(e) => failed(io, e.to_string()),
    }
}

/// What an `add-*` copied and skipped.
pub fn report(a: &Added, io: &mut Io<'_>) {
    let bytes: u64 = a.copied.iter().map(|r| r.bytes).sum();
    io.out(&format!(
        "{}: {} file(s), {bytes} bytes copied and recorded in {MANIFEST}",
        a.dest.display(),
        a.copied.len()
    ));
    if !a.skipped.is_empty() {
        let total: u64 = a.skipped.iter().map(|(_, n)| n).sum();
        io.out(&format!(
            "skipped {} file(s), {total} bytes: neither an ELF nor a SELF, largest first",
            a.skipped.len()
        ));
        for (path, n) in a.skipped.iter().take(40) {
            io.out(&format!("  {n:>12}  {path}"));
        }
        if a.skipped.len() > 40 {
            io.out(&format!("  … and {} more", a.skipped.len() - 40));
        }
    }
}

/// `store init <dir>`: an empty store, named in the configuration file unless that names another,
/// which is left as it is.
fn init(dir: &Path, locator: &Locator, io: &mut Io<'_>) -> i32 {
    let made = match Store::init(dir) {
        Ok(s) => s,
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            return 1;
        }
    };
    io.out(&format!("{}: an empty store", made.root.display()));
    match locator.configured() {
        Ok(Some(other))
            if std::fs::canonicalize(&other).ok() != std::fs::canonicalize(dir).ok() =>
        {
            io.err(&format!(
                "the configuration names another store, {}; it is left as it is: set {}={} to \
                 read this one",
                other.display(),
                atlas_project::locate::STORE_ENV,
                made.root.display()
            ));
            0
        }
        Ok(_) => match locator.configure(&made) {
            Ok(config) => {
                io.out(&format!("{} names it", config.display()));
                0
            }
            Err(e) => {
                io.err(&format!("FAILED  {e}"));
                1
            }
        },
        Err(e) => {
            io.err(&format!("FAILED  {e}"));
            1
        }
    }
}
