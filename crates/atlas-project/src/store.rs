//! The store (ps4-abi decision-32): one directory outside every repository that holds each binary
//! and raw capture the tool reads, laid out by platform and firmware, with `MANIFEST.tsv` recording
//! each file's sha256. It is filled only by the `add_*` commands here, which copy what the tool
//! reads and nothing else. The layout and the manifest are ps4-abi's, unchanged. docs/project-file.md.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use atlas_shared::platforms::PLATFORMS;
use sha2::{Digest, Sha256};

use crate::{io, Error, Result};

/// The store's index, at its root.
pub const MANIFEST: &str = "MANIFEST.tsv";
/// The index's first line.
pub const HEADER: &str = "path\tsha256\tbytes\tfrom";
/// Where the raw captures of the console's log live, and the group that names them.
pub const HARDWARE: &str = "hardware";

/// One line of the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Relative to the store's root, `/`-separated.
    pub path: String,
    pub sha256: String,
    pub bytes: u64,
    /// Where it was copied from, as the command was given it.
    pub from: String,
}

/// Files seen and not copied: the path below the directory added, and the size.
pub type Skipped = Vec<(String, u64)>;

/// What an `add_*` command did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Added {
    pub copied: Vec<Row>,
    /// Files seen and not copied, largest first: relative to the directory added, and their size.
    pub skipped: Skipped,
    /// The directory the files went to.
    pub dest: PathBuf,
    /// What reading the files before they were copied found worth saying (ATL-66.2): images that
    /// do not read, words no row of the firmware table states.
    pub notes: Vec<String>,
}

/// One firmware (`ps4/firmware/11.00`), corpus (`ps4/callers/npxs`) or the captures (`hardware`):
/// its files and bytes as the manifest records them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub group: String,
    pub files: usize,
    pub bytes: u64,
}

/// A store: a directory holding a manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    pub root: PathBuf,
}

/// The sha256 of a file, streamed, in lower-case hex, and its length.
pub fn hash_file(path: &Path) -> Result<(String, u64)> {
    let mut file = std::fs::File::open(path).map_err(io(path))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut len = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(io(path))?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        len += n as u64;
    }
    Ok((hex(&h.finalize()), len))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The sha256 of `bytes`, in lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Whether a file starts with an ELF's or a SELF's magic: the executables the tool reads.
pub fn is_executable(path: &Path) -> Result<bool> {
    let mut head = [0u8; 4];
    let mut file = std::fs::File::open(path).map_err(io(path))?;
    let mut got = 0;
    while got < 4 {
        let n = file.read(&mut head[got..]).map_err(io(path))?;
        if n == 0 {
            return Ok(false);
        }
        got += n;
    }
    Ok(head == *b"\x7fELF" || head == [0x4f, 0x15, 0x3d, 0x1d])
}

/// The value of `TITLE_ID` in a `param.sfo`.
pub fn sfo_title_id(bytes: &[u8]) -> Result<String> {
    let u32_at = |at: usize| -> Result<u32> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| Error(format!("truncated at {at:#x}")))
    };
    let u16_at = |at: usize| -> Result<u16> {
        bytes
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or_else(|| Error(format!("truncated at {at:#x}")))
    };
    if bytes.get(..4) != Some(b"\0PSF".as_slice()) {
        return Err("not a param.sfo (no \\0PSF magic)".into());
    }
    let (keys, data, count) = (
        u32_at(8)? as usize,
        u32_at(12)? as usize,
        u32_at(16)? as usize,
    );
    for i in 0..count {
        let entry = 20 + i * 16;
        let key_at = keys + u16_at(entry)? as usize;
        let len = u32_at(entry + 4)? as usize;
        let data_at = data + u32_at(entry + 12)? as usize;
        let key = bytes
            .get(key_at..)
            .and_then(|k| k.split(|&b| b == 0).next().filter(|_| k.contains(&0)))
            .ok_or_else(|| Error(format!("key {i} runs past the end")))?;
        if key != b"TITLE_ID" {
            continue;
        }
        let value = bytes
            .get(data_at..data_at + len)
            .ok_or_else(|| Error::from("TITLE_ID runs past the end"))?;
        let value = value.split(|&b| b == 0).next().unwrap_or(&[]);
        return String::from_utf8(value.to_vec()).map_err(|_| "TITLE_ID is not text".into());
    }
    Err("no TITLE_ID".into())
}

/// Where a title holds its param: PS4's `param.sfo`, PS5's `param.json` (ATL-69).
pub const PARAM_SFO: &str = "sce_sys/param.sfo";
/// [`PARAM_SFO`]'s PS5 counterpart: a JSON object whose `titleId` names the title.
pub const PARAM_JSON: &str = "sce_sys/param.json";

/// The value of `titleId` in a `param.json` (a PS5 title's, ATL-69).
pub fn json_title_id(bytes: &[u8]) -> Result<String> {
    let doc: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| Error(format!("not a param.json (no JSON object): {e}")))?;
    match doc.get("titleId") {
        Some(serde_json::Value::String(t)) => Ok(t.clone()),
        Some(_) => Err("titleId is not text".into()),
        None if doc.is_object() => Err("no titleId".into()),
        None => Err("not a param.json (no JSON object)".into()),
    }
}

/// The title id the param of the title at `dir` names, as the store names it, and the file it was
/// read from: its `sce_sys/param.sfo`'s `TITLE_ID`, else its `sce_sys/param.json`'s `titleId`
/// (ATL-69: a PS5 title has no param.sfo); where it has both they must agree. `None`: it has
/// neither. A param that does not read, or names no title id, is refused naming the file.
pub fn title_id(dir: &Path) -> Result<Option<(String, &'static str)>> {
    let mut found: Option<(String, &'static str)> = None;
    for (file, read) in [
        (PARAM_SFO, sfo_title_id as fn(&[u8]) -> Result<String>),
        (PARAM_JSON, json_title_id),
    ] {
        let path = dir.join(file);
        if !path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(io(&path))?;
        let id = read(&bytes)
            .and_then(|t| corpus_id(&t))
            .map_err(|e| Error(format!("{}: {e}", path.display())))?;
        match &found {
            Some((other, at)) if *other != id => {
                return Err(Error(format!(
                    "{} says {other}, and {} says {id}",
                    dir.join(at).display(),
                    path.display()
                )))
            }
            Some(_) => {}
            None => found = Some((id, file)),
        }
    }
    Ok(found)
}

/// A title id as the store names it: `CUSA03173` is `cusa-03173`.
pub fn corpus_id(title: &str) -> Result<String> {
    let t = title.trim();
    if t.len() == 9 && t.is_ascii() {
        let (letters, digits) = t.split_at(4);
        if letters.chars().all(|c| c.is_ascii_alphabetic())
            && digits.chars().all(|c| c.is_ascii_digit())
        {
            return Ok(format!("{}-{digits}", letters.to_ascii_lowercase()));
        }
    }
    Err(Error(format!(
        "{title:?} is not a title id: four letters and five digits, e.g. CUSA03173"
    )))
}

/// An id given by hand: a title id, or a corpus's own name (`npxs`), lower-case letters, digits
/// and `-`.
pub fn given_id(id: &str) -> Result<String> {
    if let Ok(id) = corpus_id(id) {
        return Ok(id);
    }
    if is_name(id) {
        return Ok(id.to_string());
    }
    Err(Error(format!(
        "{id:?} is not a corpus id: a title id (CUSA03173) or lower-case letters, digits and -"
    )))
}

fn is_name(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn platform(p: &str) -> Result<&str> {
    PLATFORMS.iter().find(|q| **q == p).copied().ok_or_else(|| {
        Error(format!(
            "{p:?} is not a platform: {}",
            PLATFORMS.join(" or ")
        ))
    })
}

fn is_firmware(fw: &str) -> bool {
    fw.split('.').count() == 2
        && fw
            .split('.')
            .all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

fn firmware(fw: &str) -> Result<&str> {
    if is_firmware(fw) {
        Ok(fw)
    } else {
        Err(Error(format!(
            "{fw:?} is not a firmware version: digits.digits, e.g. 11.00"
        )))
    }
}

/// What a firmware dump says of itself, read from its images before it is copied (ATL-66.2): the
/// platform they are laid out for, the firmware where a row of the firmware table states what they
/// carry (`None`: no row does, and the firmware given stands), and what is worth saying of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dumped {
    pub platform: String,
    pub firmware: Option<String>,
    pub notes: Vec<String>,
}

/// Reads a dump (its directory, and the files below it [`Store::select`] keeps) for
/// [`Store::add_firmware`]: atlas-app's, which holds the images' reader and the firmware table.
pub type ReadDump<'a> = &'a dyn Fn(&Path, &[PathBuf]) -> std::result::Result<Dumped, String>;

/// What a title says of its files, read before they are copied (ATL-69): the files [`Store::select`]
/// keeps that are not copied after all, each with why (a `.esbak` beside the SELF it was made from),
/// and what is worth saying of the rest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Titled {
    pub left: Vec<(PathBuf, String)>,
    pub notes: Vec<String>,
}

/// Reads a caller corpus (its directory, the files below it [`Store::select`] keeps, and the platform
/// it is filed under) for [`Store::add_callers`]: atlas-app's, which holds the images' reader.
pub type ReadTitle<'a> = &'a dyn Fn(&Path, &[PathBuf], &str) -> std::result::Result<Titled, String>;

/// What an add is told before each file it copies, `(copied, of)`; false cancels it (ATL-12).
pub type Watch<'a> = &'a dyn Fn(usize, usize) -> bool;

/// Whether `group` names what a store can hold: `<platform>/firmware/<fw>`,
/// `<platform>/callers/<id>` or `hardware`.
pub fn is_group(group: &str) -> bool {
    match group.split('/').collect::<Vec<_>>().as_slice() {
        [HARDWARE] => true,
        [p, "firmware", fw] => PLATFORMS.contains(p) && is_firmware(fw),
        [p, "callers", id] => PLATFORMS.contains(p) && is_name(id),
        _ => false,
    }
}

/// Every file below `dir`, relative to it, sorted; a symbolic link to a file is read as that file,
/// one to a directory is not followed and is returned in the second list.
fn walk(dir: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>)> {
    fn go(
        root: &Path,
        dir: &Path,
        files: &mut Vec<PathBuf>,
        links: &mut Vec<PathBuf>,
    ) -> Result<()> {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .map_err(io(dir))?
            .map(|e| e.map(|e| e.path()).map_err(io(dir)))
            .collect::<Result<_>>()?;
        entries.sort();
        for path in entries {
            let meta = std::fs::symlink_metadata(&path).map_err(io(&path))?;
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if meta.is_dir() {
                go(root, &path, files, links)?;
            } else if meta.file_type().is_symlink() {
                match std::fs::metadata(&path) {
                    Ok(m) if m.is_file() => files.push(rel),
                    _ => links.push(rel),
                }
            } else if meta.is_file() {
                files.push(rel);
            }
        }
        Ok(())
    }
    let (mut files, mut links) = (Vec::new(), Vec::new());
    go(dir, dir, &mut files, &mut links)?;
    Ok((files, links))
}

fn slashed(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

impl Store {
    /// The store at `root`, which must hold a manifest.
    pub fn open(root: &Path) -> Result<Store> {
        if !root.join(MANIFEST).is_file() {
            return Err(Error(format!(
                "{} is not a store: it has no {MANIFEST} (make one with `store init`)",
                root.display()
            )));
        }
        Ok(Store {
            root: root.to_path_buf(),
        })
    }

    /// Make a store at `dir`: an empty directory, or one that does not exist yet. The manifest is
    /// written with its header only. An existing store is refused, never overwritten.
    pub fn init(dir: &Path) -> Result<Store> {
        if dir.join(MANIFEST).exists() {
            return Err(Error(format!("{} is a store already", dir.display())));
        }
        if dir.exists() && std::fs::read_dir(dir).map_err(io(dir))?.next().is_some() {
            return Err(Error(format!(
                "{} is not empty: a store is made in an empty directory",
                dir.display()
            )));
        }
        std::fs::create_dir_all(dir).map_err(io(dir))?;
        let manifest = dir.join(MANIFEST);
        std::fs::write(&manifest, format!("{HEADER}\n")).map_err(io(&manifest))?;
        Ok(Store {
            root: dir.to_path_buf(),
        })
    }

    /// `<store>/<platform>/firmware/<fw>`: that firmware's modules, laid out as on the console.
    pub fn firmware(&self, platform: &str, fw: &str) -> PathBuf {
        self.modules(platform).join(fw)
    }

    /// `<store>/<platform>/callers/<id>`: one caller corpus.
    pub fn callers(&self, platform: &str, id: &str) -> PathBuf {
        self.corpora(platform).join(id)
    }

    /// `<store>/<platform>/firmware`: every firmware of a platform, the module cache its measured
    /// files' images are looked up in (ATL-66.2).
    pub fn modules(&self, platform: &str) -> PathBuf {
        self.root.join(platform).join("firmware")
    }

    /// `<store>/<platform>/callers`: every caller corpus of a platform (ATL-66.2; ps4-abi
    /// decision-31: a PS5 title is a caller of PS5 modules only).
    pub fn corpora(&self, platform: &str) -> PathBuf {
        self.root.join(platform).join("callers")
    }

    /// `<store>/hardware`: the raw captures of the console's log.
    pub fn hardware(&self) -> PathBuf {
        self.root.join(HARDWARE)
    }

    /// The manifest's rows, in file order.
    pub fn manifest(&self) -> Result<Vec<Row>> {
        let path = self.root.join(MANIFEST);
        let text = std::fs::read_to_string(&path).map_err(io(&path))?;
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(Error(format!(
                "{}: the first line is not {HEADER:?}",
                path.display()
            )));
        }
        lines
            .enumerate()
            .filter(|(_, l)| !l.is_empty())
            .map(|(i, line)| {
                let bad = || {
                    Error(format!(
                        "{}:{}: not path, sha256, bytes, from",
                        path.display(),
                        i + 2
                    ))
                };
                let f: Vec<&str> = line.split('\t').collect();
                let [p, sha, bytes, from] = f.as_slice() else {
                    return Err(bad());
                };
                Ok(Row {
                    path: p.to_string(),
                    sha256: sha.to_string(),
                    bytes: bytes.parse().map_err(|_| bad())?,
                    from: from.to_string(),
                })
            })
            .collect()
    }

    fn append(&self, rows: &[Row]) -> Result<()> {
        use std::io::Write;
        let path = self.root.join(MANIFEST);
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .map_err(io(&path))?;
        for r in rows {
            writeln!(file, "{}\t{}\t{}\t{}", r.path, r.sha256, r.bytes, r.from)
                .map_err(io(&path))?;
        }
        Ok(())
    }

    /// Copy `files` (relative to `src`) to `dest` (relative to the store), hash each copy, and
    /// record it. No destination may exist yet. `watch` is told how many of how many are copied
    /// before each file; answered false, the files copied are removed with `dest`, the manifest is
    /// put back as it was, and the add is refused as cancelled (ATL-12).
    fn copy_in(
        &self,
        src: &Path,
        files: &[PathBuf],
        dest: &str,
        watch: Watch<'_>,
    ) -> Result<Vec<Row>> {
        let known: BTreeSet<String> = self.manifest()?.into_iter().map(|r| r.path).collect();
        for rel in files {
            let path = format!("{dest}/{}", slashed(rel));
            if path.contains(['\t', '\n', '\r'])
                || src.join(rel).to_string_lossy().contains(['\t', '\n', '\r'])
            {
                return Err(Error(format!(
                    "{path:?}: a tab or a line break has no place in {MANIFEST}"
                )));
            }
            if known.contains(&path) || self.root.join(&path).exists() {
                return Err(Error(format!("{path} is in the store already")));
            }
        }
        let manifest = self.root.join(MANIFEST);
        let before = std::fs::read(&manifest).map_err(io(&manifest))?;
        let dir = self.root.join(dest);
        let new_dir = !dir.exists();
        let mut rows: Vec<Row> = Vec::new();
        for (i, rel) in files.iter().enumerate() {
            if !watch(i, files.len()) {
                for r in &rows {
                    let path = self.root.join(&r.path);
                    std::fs::remove_file(&path).map_err(io(&path))?;
                }
                if new_dir && dir.exists() {
                    std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
                }
                std::fs::write(&manifest, &before).map_err(io(&manifest))?;
                return Err(Error(format!(
                    "cancelled after {i} of {} file(s): nothing of {dest} is kept",
                    files.len()
                )));
            }
            let from = src.join(rel);
            let path = format!("{dest}/{}", slashed(rel));
            let to = self.root.join(&path);
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(io(parent))?;
            }
            std::fs::copy(&from, &to)
                .map_err(|e| Error(format!("{} to {}: {e}", from.display(), to.display())))?;
            let (sha256, bytes) = hash_file(&to)?;
            if hash_file(&from)?.0 != sha256 {
                return Err(Error(format!(
                    "{}: the copy differs from its source",
                    to.display()
                )));
            }
            // Recorded as soon as it is copied, so a copy that stops halfway leaves no unlisted file.
            let row = Row {
                path,
                sha256,
                bytes,
                from: from.display().to_string(),
            };
            self.append(std::slice::from_ref(&row))?;
            rows.push(row);
        }
        Ok(rows)
    }

    /// Split the files below `dir` into what the tool reads (an ELF or a SELF, by magic; and the
    /// title's param, `sce_sys/param.sfo` or `sce_sys/param.json`, when `params`) and what it does
    /// not, largest first.
    pub fn select(dir: &Path, params: bool) -> Result<(Vec<PathBuf>, Skipped)> {
        let (files, links) = walk(dir)?;
        let (mut keep, mut skipped) = (Vec::new(), Vec::new());
        for rel in files {
            let path = dir.join(&rel);
            let param = rel == Path::new(PARAM_SFO) || rel == Path::new(PARAM_JSON);
            if is_executable(&path)? || (params && param) {
                keep.push(rel);
            } else {
                let len = std::fs::metadata(&path).map_err(io(&path))?.len();
                skipped.push((slashed(&rel), len));
            }
        }
        for rel in links {
            skipped.push((
                format!("{} (a link to a directory, not followed)", slashed(&rel)),
                0,
            ));
        }
        skipped.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok((keep, skipped))
    }

    /// `add-firmware`: a dump of a console's modules, laid out as on the console (it holds
    /// `system/`), into `<platform>/firmware/<fw>/`: every ELF and SELF in it, by magic. Before
    /// anything is copied the dump is read (`read`, ATL-66.2): the platform its images are laid out
    /// for, and the firmware a row of the firmware table states for what they carry, must be the
    /// ones given, or the add is refused naming both.
    pub fn add_firmware(
        &self,
        dump: &Path,
        platform_: &str,
        fw: &str,
        read: ReadDump<'_>,
    ) -> Result<Added> {
        self.add_firmware_watched(dump, platform_, fw, read, &|_, _| true)
    }

    /// [`Self::add_firmware`], `watch` told how far the copy is and asked whether to go on.
    pub fn add_firmware_watched(
        &self,
        dump: &Path,
        platform_: &str,
        fw: &str,
        read: ReadDump<'_>,
        watch: Watch<'_>,
    ) -> Result<Added> {
        let (platform_, fw) = (platform(platform_)?, firmware(fw)?);
        if !dump.join("system").is_dir() {
            return Err(Error(format!(
                "{}: no system/ directory; the dump is laid out as on the console",
                dump.display()
            )));
        }
        let dest = format!("{platform_}/firmware/{fw}");
        if self.root.join(&dest).exists() {
            return Err(Error(format!("{dest} is in the store already")));
        }
        let (keep, skipped) = Self::select(dump, false)?;
        if keep.is_empty() {
            return Err(Error(format!("{}: no ELF or SELF in it", dump.display())));
        }
        let read = read(dump, &keep).map_err(|e| Error(format!("{}: {e}", dump.display())))?;
        if read.platform != platform_ {
            return Err(Error(format!(
                "{}: its images are laid out for {}, and the platform given is {platform_}",
                dump.display(),
                read.platform
            )));
        }
        if let Some(found) = read.firmware.as_deref().filter(|f| *f != fw) {
            return Err(Error(format!(
                "{}: its images hold what the firmware table states of {platform_} {found}, and \
                 the firmware given is {fw}",
                dump.display()
            )));
        }
        let copied = self.copy_in(dump, &keep, &dest, watch)?;
        Ok(Added {
            copied,
            skipped,
            dest: self.root.join(dest),
            notes: read.notes,
        })
    }

    /// `add-callers`: a caller corpus into `<platform>/callers/<id>/`: every ELF and SELF in it, by
    /// magic, and its param (`sce_sys/param.sfo`, a PS5 title's `sce_sys/param.json`). The id is the
    /// param's title id ([`title_id`]); `id` gives one where there is no param (Sony's
    /// applications, `npxs`), and must agree with it where there is. The platform is PS5 for a PPSA
    /// title, else PS4, unless `platform_` says. Before anything is copied the title is read
    /// (`read`, ATL-69): a file it leaves is not copied and is listed as skipped with why, and its
    /// notes are kept; a reader that fails refuses the add.
    pub fn add_callers(
        &self,
        dir: &Path,
        id: Option<&str>,
        platform_: Option<&str>,
        read: ReadTitle<'_>,
    ) -> Result<Added> {
        self.add_callers_watched(dir, id, platform_, read, &|_, _| true)
    }

    /// [`Self::add_callers`], `watch` told how far the copy is and asked whether to go on.
    pub fn add_callers_watched(
        &self,
        dir: &Path,
        id: Option<&str>,
        platform_: Option<&str>,
        read: ReadTitle<'_>,
        watch: Watch<'_>,
    ) -> Result<Added> {
        let dir = std::fs::canonicalize(dir).map_err(io(dir))?;
        let id = match (title_id(&dir)?, id.map(given_id).transpose()?) {
            (Some((a, file)), Some(b)) if a != b => {
                return Err(Error(format!(
                    "{} says {a}, and the id given says {b}",
                    dir.join(file).display()
                )))
            }
            (Some((a, _)), _) => a,
            (None, Some(b)) => b,
            (None, None) => {
                return Err(Error(format!(
                    "{}: no {PARAM_SFO} or {PARAM_JSON}, so no title id; give the corpus an id",
                    dir.display()
                )))
            }
        };
        let platform_ = match platform_ {
            Some(p) => platform(p)?,
            None if id.starts_with("ppsa-") => "ps5",
            None => "ps4",
        };
        let dest = format!("{platform_}/callers/{id}");
        if self.root.join(&dest).exists() {
            return Err(Error(format!("{dest} is in the store already")));
        }
        let (mut keep, mut skipped) = Self::select(&dir, true)?;
        let is_param = |p: &PathBuf| p == Path::new(PARAM_SFO) || p == Path::new(PARAM_JSON);
        if keep.iter().all(is_param) {
            return Err(Error(format!("{}: no ELF or SELF in it", dir.display())));
        }
        let titled =
            read(&dir, &keep, platform_).map_err(|e| Error(format!("{}: {e}", dir.display())))?;
        for (rel, why) in &titled.left {
            if let Some(at) = keep.iter().position(|k| k == rel) {
                let path = dir.join(keep.remove(at));
                let len = std::fs::metadata(&path).map_err(io(&path))?.len();
                skipped.push((format!("{} ({why})", slashed(rel)), len));
            }
        }
        skipped.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let copied = self.copy_in(&dir, &keep, &dest, watch)?;
        Ok(Added {
            copied,
            skipped,
            dest: self.root.join(dest),
            notes: titled.notes,
        })
    }

    /// `add-hardware`: a raw capture of the console's log into `hardware/`, under its own name. The
    /// same bytes already there are no change; other bytes under that name are refused.
    pub fn add_hardware(&self, log: &Path) -> Result<Added> {
        let name = log
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error(format!("{}: no file name", log.display())))?;
        let path = format!("{HARDWARE}/{name}");
        if let Some(row) = self.manifest()?.into_iter().find(|r| r.path == path) {
            let (sha, _) = hash_file(log)?;
            if sha == row.sha256 {
                return Ok(Added {
                    dest: self.hardware(),
                    ..Added::default()
                });
            }
            return Err(Error(format!(
                "{path} is in the store already with sha256 {}, and {} has {sha}",
                row.sha256,
                log.display()
            )));
        }
        let parent = log.parent().unwrap_or(Path::new("."));
        let copied = self.copy_in(parent, &[PathBuf::from(name)], HARDWARE, &|_, _| true)?;
        Ok(Added {
            copied,
            skipped: Vec::new(),
            dest: self.hardware(),
            notes: Vec::new(),
        })
    }

    /// Every way the store and its manifest disagree: a listed file that is missing, of another
    /// size or another sha256, a row given twice, and a file the manifest does not list. Empty
    /// means the store is what it recorded. Also returns how many rows were read.
    pub fn verify(&self) -> Result<(usize, Vec<String>)> {
        let rows = self.manifest()?;
        let mut faults = Vec::new();
        let mut seen = BTreeSet::new();
        for r in &rows {
            if !seen.insert(r.path.clone()) {
                faults.push(format!("{}: listed twice", r.path));
                continue;
            }
            let path = self.root.join(&r.path);
            match hash_file(&path) {
                Err(_) if !path.exists() => faults.push(format!("{}: listed and missing", r.path)),
                Err(e) => faults.push(e.0),
                Ok((_, len)) if len != r.bytes => faults.push(format!(
                    "{}: {len} bytes, the manifest says {}",
                    r.path, r.bytes
                )),
                Ok((sha, _)) if sha != r.sha256 => faults.push(format!(
                    "{}: sha256 {sha}, the manifest says {}",
                    r.path, r.sha256
                )),
                Ok(_) => {}
            }
        }
        for rel in walk(&self.root)?.0 {
            let path = slashed(&rel);
            if path != MANIFEST && !seen.contains(&path) {
                faults.push(format!("{path}: in the store and not in the manifest"));
            }
        }
        Ok((rows.len(), faults))
    }

    /// What the store holds, per firmware, corpus and the captures, by the manifest.
    pub fn groups(&self) -> Result<Vec<Group>> {
        let mut groups: BTreeMap<String, (usize, u64)> = BTreeMap::new();
        for r in self.manifest()? {
            let parts: Vec<&str> = r.path.split('/').collect();
            let key = match parts.as_slice() {
                [p, kind, name, _, ..] if PLATFORMS.contains(p) => format!("{p}/{kind}/{name}"),
                [HARDWARE, ..] => HARDWARE.to_string(),
                _ => r.path.clone(),
            };
            let g = groups.entry(key).or_default();
            g.0 += 1;
            g.1 += r.bytes;
        }
        Ok(groups
            .into_iter()
            .map(|(group, (files, bytes))| Group {
                group,
                files,
                bytes,
            })
            .collect())
    }

    /// [`Self::groups`], one line each, as `store list` prints them.
    pub fn list(&self) -> Result<Vec<String>> {
        Ok(self
            .groups()?
            .iter()
            .map(|g| format!("{}\t{} file(s)\t{} bytes", g.group, g.files, g.bytes))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_id_is_named_as_the_store_names_it() {
        assert_eq!(Ok("cusa-03173".into()), corpus_id("CUSA03173"));
        assert_eq!(Ok("ppsa-01234".into()), corpus_id("PPSA01234"));
        // Controls: too short, not a title id, a path, and a multi-byte character at the split.
        assert!(corpus_id("CUSA0317").is_err());
        assert!(corpus_id("npxs").is_err());
        assert!(corpus_id("CUSé03173").is_err());
        assert_eq!(Ok("npxs".into()), given_id("npxs"));
        assert!(given_id("../x").is_err());
        assert!(given_id("-x").is_err());
    }

    #[test]
    fn a_group_is_a_firmware_a_corpus_or_the_captures() {
        for g in [
            "ps4/firmware/11.00",
            "ps5/firmware/7.00",
            "ps5/callers/ppsa-01234",
            "hardware",
        ] {
            assert!(is_group(g), "{g}");
        }
        // Controls: an unknown platform, a firmware that is not a version, a file below a group.
        for g in [
            "ps3/firmware/1.00",
            "ps4/firmware/11",
            "ps4/callers/npxs/eboot.bin",
            "hardware/run.log",
            "",
        ] {
            assert!(!is_group(g), "{g}");
        }
    }

    #[test]
    fn a_key_with_no_terminator_is_refused_not_read_past() {
        let mut sfo = b"\0PSF".to_vec();
        sfo.extend_from_slice(&0x0101u32.to_le_bytes());
        sfo.extend_from_slice(&36u32.to_le_bytes()); // keys
        sfo.extend_from_slice(&40u32.to_le_bytes()); // data
        sfo.extend_from_slice(&1u32.to_le_bytes());
        sfo.extend_from_slice(&[0; 16]);
        sfo.extend_from_slice(b"TITL"); // no NUL
        assert_eq!(
            Err(Error("key 0 runs past the end".into())),
            sfo_title_id(&sfo)
        );
        // Control: with its NUL the key is read, and the missing data is what is refused.
        sfo.extend_from_slice(b"\0");
        assert_eq!(Err(Error("no TITLE_ID".into())), sfo_title_id(&sfo));
    }
}
