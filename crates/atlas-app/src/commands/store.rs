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
        } => s.add_firmware(dump, platform, firmware, &read_dump),
        StoreCommand::AddCallers { dir, id, platform } => {
            s.add_callers(dir, id.as_deref(), platform.as_deref(), &read_title)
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
    for note in &a.notes {
        io.out(note);
    }
    if !a.skipped.is_empty() {
        let total: u64 = a.skipped.iter().map(|(_, n)| n).sum();
        io.out(&format!(
            "skipped {} file(s), {total} bytes: neither an ELF nor a SELF unless said why, largest first",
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

/// What `dump` says of itself (ATL-66.2, ATL-59.26), read from `keep`, the images below it
/// [`Store::select`] keeps, against the stated firmware table: what `store add-firmware` and the
/// add-firmware job hold a dump to before it is copied, and what the dialog shows of it.
pub fn read_dump(dump: &Path, keep: &[PathBuf]) -> Result<atlas_project::Dumped, String> {
    read_dump_in(atlas_format::firmware::ROWS, dump, keep)
}

/// [`read_dump`] against `rows`.
///
/// - The platform is the one every image that reads is laid out for (atlas-image's
///   [`atlas_image::sce::platform`]); a dump with images of both is refused, and so is one with no
///   image that reads, since nothing then says its platform.
/// - The firmware is the row of that platform whose `carried` words are the ones its images' param
///   blocks carry most ([`atlas_format::firmware::row_of_dump`]); where no row states them it is not
///   read, the firmware given stands, and a note says what the images carry.
/// - An image that does not read is copied all the same, and named in a note with why.
pub fn read_dump_in(
    rows: &[atlas_format::firmware::Row],
    dump: &Path,
    keep: &[PathBuf],
) -> Result<atlas_project::Dumped, String> {
    use atlas_image::sce;
    use std::collections::BTreeMap;
    let mut platforms: BTreeMap<&'static str, (usize, String)> = BTreeMap::new();
    // How many images of each platform carry each set of param words.
    type Words = (&'static str, Vec<(u32, u32)>);
    let mut carried: BTreeMap<Words, usize> = BTreeMap::new();
    let mut unread: Vec<(String, String)> = Vec::new();
    for rel in keep {
        let path = dump.join(rel);
        let shown = rel.display().to_string();
        let raw = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let read = sce::unwrap_self(raw)
            .and_then(|elf| Ok((sce::platform(&elf).map_err(|e| e.to_string())?, elf)));
        let (platform, elf) = match read {
            Ok(r) => r,
            Err(why) => {
                unread.push((shown, why));
                continue;
            }
        };
        let seen = platforms.entry(platform.name()).or_insert((0, shown));
        seen.0 += 1;
        if let Some(param) = sce::param(&elf) {
            *carried.entry((platform.name(), param.words)).or_default() += 1;
        }
    }
    let mut notes = Vec::new();
    let say_unread = |n: usize| {
        unread
            .iter()
            .take(n)
            .map(|(p, why)| format!("{p} ({why})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    // The platform most of its images are laid out for: a PS5 firmware carries a PS4 image or two
    // (the 7.00 dump's store.prx), which are copied and named, and refused where they would be
    // measured as the other platform's (ps4-abi decision-31).
    let mut by_count: Vec<(&&'static str, &(usize, String))> = platforms.iter().collect();
    by_count.sort_by_key(|(_, (n, _))| std::cmp::Reverse(*n));
    let platform = match by_count.as_slice() {
        [] => {
            return Err(format!(
                "no image of it reads, so nothing says its platform: {}",
                say_unread(3)
            ))
        }
        [(p, _)] => **p,
        [(p, (n, _)), (q, (m, _)), ..] if n == m => {
            return Err(format!(
                "as many of its images are laid out for {p} as for {q} ({n}), so nothing says \
                 which console it is of"
            ))
        }
        [(p, _), others @ ..] => {
            for (q, (m, first)) in others {
                notes.push(format!(
                    "{m} of its image(s) are laid out for {q}, not {p} ({first} among them): they are \
                     copied, and refused where they would be measured as {p}'s"
                ));
            }
            **p
        }
    };
    let images = platforms[platform].0;
    if !unread.is_empty() {
        notes.push(format!(
            "{} image(s) do not read and are copied unread: {}{}",
            unread.len(),
            say_unread(5),
            if unread.len() > 5 { ", …" } else { "" }
        ));
    }
    // The words most of its images carry; of two as many, the first in order, so the reading
    // does not depend on the order the files were walked in.
    let most = carried
        .iter()
        .filter(|((p, _), _)| *p == platform)
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)));
    let firmware = match most {
        None => {
            notes.push(format!(
                "none of its {images} image(s) holds a module or process param, so its firmware \
                 is not read: the firmware given stands"
            ));
            None
        }
        Some(((_, words), n)) => {
            let row = atlas_format::firmware::row_of_dump(rows, platform, words);
            if row.is_none() {
                let shown: Vec<String> = words
                    .iter()
                    .map(|(at, w)| format!("0x{w:08x} at +0x{at:x}"))
                    .collect();
                notes.push(format!(
                    "{n} of its {images} image(s) hold {} in their param, which no row of the \
                     firmware table states for {platform}: the firmware given stands",
                    shown.join(" and ")
                ));
            }
            row.map(|r| r.firmware.to_string())
        }
    };
    Ok(atlas_project::Dumped {
        platform: platform.to_string(),
        firmware,
        notes,
    })
}

/// The firmware dump at `dump` read and nothing copied (ATL-59.26, board `ProjectDialogs`, "Read
/// from the dump"): what [`Store::select`] would copy of it and [`read_dump`] reads of that, the
/// same reading the add-firmware job holds the dump to before it copies.
pub fn dump_at(dump: &Path) -> Result<atlas_api::DumpRead, String> {
    if !dump.join("system").is_dir() {
        return Err(format!(
            "{}: no system/ directory; the dump is laid out as on the console",
            dump.display()
        ));
    }
    let (keep, _) = Store::select(dump, false).map_err(|e| e.to_string())?;
    if keep.is_empty() {
        return Err(format!("{}: no ELF or SELF in it", dump.display()));
    }
    let mut bytes = 0;
    for rel in &keep {
        let path = dump.join(rel);
        bytes += std::fs::metadata(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
    }
    let read = read_dump(dump, &keep)?;
    Ok(atlas_api::DumpRead {
        dump: dump.display().to_string(),
        platform: read.platform,
        firmware: read.firmware,
        files: keep.len() as u64,
        bytes,
        notes: read.notes,
    })
}

/// What a `.esbak` file is named for: a backup a tool leaves beside the file it changed (ATL-69).
pub const BACKUP: &str = "esbak";

/// The sha256 a SELF records of the ELF it was made from, in hex: the 32 bytes at +0x20 of the
/// 0x40-byte block that follows the inner ELF's program headers, aligned to 16 (ATL-69: in each of
/// PPSA01341's four SELFs these are the sha256 of the `.esbak` beside it, whose bytes it holds).
/// `None` for a file that is not a SELF or is too short to hold the block. Read here, by the
/// store's add, and not in atlas-image: it decides what is copied, never a measurement, so the
/// measuring digest does not move with it.
pub fn self_digest(raw: &[u8]) -> Option<String> {
    let le16 = |at: usize| {
        Some(usize::from(u16::from_le_bytes(
            raw.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let le64 =
        |at: usize| usize::try_from(u64::from_le_bytes(raw.get(at..at + 8)?.try_into().ok()?)).ok();
    if raw.get(..4) != Some([0x4f, 0x15, 0x3d, 0x1d].as_slice()) {
        return None;
    }
    let base = 0x20 + le16(0x18)? * 0x20;
    if raw.get(base..base + 4) != Some(b"\x7fELF".as_slice()) {
        return None;
    }
    let (phoff, phentsize, phnum) = (le64(base + 0x20)?, le16(base + 0x36)?, le16(base + 0x38)?);
    let end = base
        .checked_add(phoff)?
        .checked_add(phentsize.checked_mul(phnum)?)?;
    let block = end.checked_add(15)? & !15;
    let digest = raw.get(block + 0x20..block + 0x40)?;
    Some(digest.iter().map(|b| format!("{b:02x}")).collect())
}

/// What the title at `dir` says of `keep`, the files below it [`Store::select`] keeps, filed under
/// `platform` (ATL-69): what `store add-callers` and the add-title job hold a title to before it is
/// copied.
///
/// - A `<file>.esbak` is not copied: the sweep reads `eboot.bin`, `*.prx` and `*.sprx` only. Why is
///   said by what it is: the ELF `<file>` was made from where the SELF `<file>` records its sha256
///   ([`self_digest`]); else an image other than the one `<file>` holds, which a note names with
///   the param words of each, since the title was changed after the `.esbak` was made and the store
///   takes `<file>` as the title holds it; else (no SELF of its name) a backup nothing says more of.
/// - An image that does not read, or is laid out for another platform than `platform`, is copied
///   all the same and named in a note with why (the sweep lists the one unreadable and refuses the
///   other).
pub fn read_title(
    dir: &Path,
    keep: &[PathBuf],
    platform: &str,
) -> Result<atlas_project::Titled, String> {
    use atlas_image::sce;
    let read = |rel: &Path| {
        let path = dir.join(rel);
        std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let words = |elf: &[u8]| match sce::param(elf) {
        Some(p) => p
            .words
            .iter()
            .map(|(at, w)| format!("0x{w:08x} at +0x{at:x}"))
            .collect::<Vec<_>>()
            .join(" and "),
        None => "no param".to_string(),
    };
    let mut titled = atlas_project::Titled::default();
    let (mut unread, mut other) = (Vec::new(), Vec::new());
    for rel in keep {
        let shown = rel.display().to_string();
        if rel.extension().is_some_and(|e| e == BACKUP) {
            let of = rel.with_extension("");
            let named = of.display().to_string();
            let backup = read(rel)?;
            let digest = if keep.contains(&of) {
                self_digest(&read(&of)?)
            } else {
                None
            };
            let sha = atlas_project::store::sha256_hex(&backup);
            let why = match digest {
                Some(d) if d == sha => {
                    format!("the ELF {named} was made from: {named} records its sha256")
                }
                Some(d) => {
                    let held = sce::unwrap_self(read(&of)?).map(|e| words(&e));
                    titled.notes.push(format!(
                        "{named} holds an image other than {shown}: {named} records sha256 {d}, \
                         {shown} has {sha}; {named}'s param holds {}, {shown}'s {}. The title was \
                         changed after {shown} was made; {named} is copied, as the title holds it",
                        held.unwrap_or_else(|e| format!("nothing read ({e})")),
                        words(&backup)
                    ));
                    format!("not the ELF {named} holds: see the note")
                }
                None => format!("a backup: no SELF {named} beside it says what it is"),
            };
            titled.left.push((rel.clone(), why));
            continue;
        }
        if rel == Path::new(atlas_project::store::PARAM_SFO)
            || rel == Path::new(atlas_project::store::PARAM_JSON)
        {
            continue;
        }
        match sce::unwrap_self(read(rel)?)
            .and_then(|elf| sce::platform(&elf).map_err(|e| e.to_string()))
        {
            Ok(p) if p.name() == platform => {}
            Ok(p) => other.push(format!("{shown} ({})", p.name())),
            Err(why) => unread.push(format!("{shown} ({why})")),
        }
    }
    if !unread.is_empty() {
        titled.notes.push(format!(
            "{} image(s) do not read and are copied unread: {}",
            unread.len(),
            unread.join(", ")
        ));
    }
    if !other.is_empty() {
        titled.notes.push(format!(
            "{} image(s) are laid out for another platform than {platform}: {}; they are copied, \
             and refused where they would be measured as {platform}'s",
            other.len(),
            other.join(", ")
        ));
    }
    Ok(titled)
}
