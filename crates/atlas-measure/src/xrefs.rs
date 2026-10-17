// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Cross-references (ps4-abi ABI-65, doc-5 §3.5): every site that refers to an export, in the image that
//! exports it, in the other system modules and in each caller corpus, found by `callsites.rs` and
//! kept per image outside the repository (`~/.cache/ps4-abi-xrefs`), keyed by the image's sha256.
//!
//! ⚠ Addresses only, as `callsites.rs` reports them. What a caller passed at a site is what a ceiling
//! run recorded in `measured/` ([`run_at`]); nothing here reads an argument set-up.
//! `docs/provenance.md` describes the cache and what a row means.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::ceilings::Corpus;
use atlas_image::callsites::{self, Class};

/// The first line of every cache entry; a change to what an entry holds changes it.
pub const SCHEMA: &str = "ps4-abi-xrefs/1";

/// The corpus id of the system modules; every other id is a directory of the corpora.
pub const SYSTEM: &str = "system";

/// `<home>/.cache/ps4-abi-xrefs`, where each image's sites are kept.
pub fn cache_dir(home: &Path) -> PathBuf {
    home.join(".cache/ps4-abi-xrefs")
}

/// The digest of the code that decides an entry: a change to it is a different key.
fn code_digest() -> String {
    let mut material = Vec::new();
    for (name, text) in [
        (
            "callsites.rs",
            include_bytes!("../../atlas-image/src/callsites.rs").as_slice(),
        ),
        ("xrefs.rs", include_bytes!("xrefs.rs").as_slice()),
        (
            "sce.rs",
            include_bytes!("../../atlas-image/src/sce.rs").as_slice(),
        ),
    ] {
        material.extend_from_slice(name.as_bytes());
        material.extend_from_slice(&(text.len() as u64).to_le_bytes());
        material.extend_from_slice(text);
    }
    atlas_shared::sha256(&material)
}

/// One corpus of caller images: its id, and the directories whose images it holds.
#[derive(Debug, Clone)]
pub struct Source {
    pub id: String,
    pub corpus: Corpus,
}

/// The system modules of `platform` at `firmware` in the store at `store`
/// (`<store>/<platform>/firmware/<firmware>/system/common/lib`, and `system/priv/lib` where it
/// exists), then every directory of `<corpora>/<platform>/callers` (`corpora` a store too), by
/// name: a platform's callers only (ps4-abi decision-31, ATL-66.2). A missing
/// corpora directory is no corpus; a missing module directory is an error, since without it the
/// callers in the system are unknown.
pub fn sources(
    store: &Path,
    platform: atlas_image::sce::Platform,
    firmware: &str,
    corpora: Option<&Path>,
) -> Result<Vec<Source>, String> {
    let mut out = Vec::new();
    let system = crate::module_cache::firmware_dir(store, platform.name(), firmware).join("system");
    let mut any = false;
    for dir in ["common/lib", "priv/lib"] {
        let root = system.join(dir);
        if root.is_dir() {
            any = true;
            out.push(Source {
                id: SYSTEM.into(),
                corpus: Corpus {
                    platform,
                    ..Corpus::scan(
                        &root,
                        &format!("system modules, /system/{dir}, firmware {firmware}"),
                    )?
                },
            });
        }
    }
    if !any {
        return Err(format!(
            "no {}: import the console's modules with atlas-cli store add-firmware",
            system.join("common/lib").display()
        ));
    }
    let callers = corpora.map(|c| c.join(platform.name()).join("callers"));
    if let Some(callers) = callers.filter(|c| c.is_dir()) {
        let mut ids: Vec<(String, PathBuf)> = std::fs::read_dir(&callers)
            .map_err(|e| format!("{}: {e}", callers.display()))?
            .flatten()
            .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
            .filter(|(_, p)| p.is_dir())
            .collect();
        ids.sort_by_key(|(id, _)| atlas_format::conventions::rank(id));
        for (id, root) in ids {
            let corpus = Corpus {
                platform,
                ..Corpus::scan(&root, &id)?
            };
            out.push(Source { id, corpus });
        }
    }
    Ok(out)
}

/// One image the index read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub corpus: String,
    /// The path below its corpus's root, as a ceiling run names it (`NPXS20001/eboot.bin`).
    pub label: String,
    pub path: PathBuf,
    /// Empty when the file could not be read.
    pub sha256: String,
}

/// One site of one image that refers to an export, as [`scan_image`] finds it and the cache keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub nid: String,
    /// The export's library, as the referring image names it; `None` where it names none.
    pub library: Option<String>,
    pub at: u64,
    pub class: Class,
    /// The function the site lies in, `[start, end)`, from `.eh_frame`.
    pub function: Option<(u64, u64)>,
    /// A reference inside the exporting image itself, to the export's address, not through an import.
    pub own: bool,
}

/// A site as the index holds it: three million of them fit in memory only this small.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    /// Index into [`Index::images`].
    pub image: u32,
    /// Index into the index's libraries; `u32::MAX` where the image names none.
    library: u32,
    pub at: u64,
    function_start: u64,
    /// `u32::MAX` where the site lies in no function.
    function_len: u32,
    pub class: Class,
    pub own: bool,
}

impl Site {
    /// The function the site lies in, `[start, end)`, from `.eh_frame`.
    pub fn function(&self) -> Option<(u64, u64)> {
        (self.function_len != u32::MAX).then(|| {
            (
                self.function_start,
                self.function_start + self.function_len as u64,
            )
        })
    }
}

/// Every export NID → its sites, over every image of every source.
#[derive(Debug, Default)]
pub struct Index {
    pub images: Vec<Image>,
    pub sites: BTreeMap<String, Vec<Site>>,
    libraries: Vec<String>,
    library_ids: BTreeMap<String, u32>,
    /// Images that could not be read, each with why, by corpus and label.
    pub problems: Vec<String>,
    /// How many images came from the cache and how many were read.
    pub cached: usize,
    pub computed: usize,
}

impl Index {
    /// The library `site`'s image names for the export, if it names one.
    pub fn library(&self, site: &Site) -> Option<&str> {
        self.libraries
            .get(site.library as usize)
            .map(String::as_str)
    }

    /// The sites of `nid`, those whose image names another library left out when `library` is
    /// given: the system modules first, then each corpus in `corpus::rank`'s order, then by image
    /// and address.
    pub fn of(&self, nid: &str, library: Option<&str>) -> Vec<&Site> {
        let mut out: Vec<&Site> = self
            .sites
            .get(nid)
            .into_iter()
            .flatten()
            .filter(|s| match (library, self.library(s)) {
                (Some(want), Some(named)) => want == named,
                _ => true,
            })
            .collect();
        let order = |s: &Site| {
            let i = &self.images[s.image as usize];
            (
                u8::from(i.corpus != SYSTEM),
                atlas_format::conventions::rank(&i.corpus),
                i.label.clone(),
                s.at,
            )
        };
        out.sort_by_cached_key(|s| order(s));
        out
    }

    /// The id a ceiling run gives the site (`<image>:fn_<start>:<at>`), when it lies in a function.
    pub fn id(&self, site: &Site) -> Option<String> {
        let (start, _) = site.function()?;
        Some(format!(
            "{}:fn_{start:x}:{:#x}",
            self.images[site.image as usize].label, site.at
        ))
    }

    fn add(&mut self, image: u32, row: Row) {
        let library = match row.library {
            None => u32::MAX,
            Some(l) => match self.library_ids.get(l) {
                Some(i) => *i,
                None => {
                    let i = self.libraries.len() as u32;
                    self.libraries.push(l.to_string());
                    self.library_ids.insert(l.to_string(), i);
                    i
                }
            },
        };
        let (function_start, function_len) = match row.function {
            Some((a, b)) => (
                a,
                u32::try_from(b.saturating_sub(a)).unwrap_or(u32::MAX - 1),
            ),
            None => (0, u32::MAX),
        };
        let site = Site {
            image,
            library,
            at: row.at,
            function_start,
            function_len,
            class: row.class,
            own: row.own,
        };
        match self.sites.get_mut(row.nid) {
            Some(v) => v.push(site),
            None => {
                self.sites.insert(row.nid.to_string(), vec![site]);
            }
        }
    }

    /// Every image of `sources`, each from the cache in `cache` when an entry for exactly its bytes
    /// is there, else read and written there. Images are read on every core, and each entry is
    /// added to the index as soon as it is done, from its text, so an image's sites are never held
    /// twice as objects.
    pub fn build(sources: &[Source], cache: Option<&Path>) -> Index {
        let jobs: Vec<(String, String, PathBuf, atlas_image::sce::Platform)> = sources
            .iter()
            .flat_map(|s| {
                s.corpus.images.iter().map(|p| {
                    (
                        s.id.clone(),
                        s.corpus.label(p),
                        p.clone(),
                        s.corpus.platform,
                    )
                })
            })
            .collect();
        let digest = code_digest();
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get());
        let next = std::sync::atomic::AtomicUsize::new(0);
        let index = std::sync::Mutex::new(Index {
            images: jobs
                .iter()
                .map(|(corpus, label, path, _)| Image {
                    corpus: corpus.clone(),
                    label: label.clone(),
                    path: path.clone(),
                    sha256: String::new(),
                })
                .collect(),
            ..Index::default()
        });
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((corpus, label, path, platform)) = jobs.get(i) else {
                        break;
                    };
                    let entry = entry(corpus, label, path, *platform, cache, &digest);
                    let Ok(mut index) = index.lock() else {
                        break;
                    };
                    index.images[i].sha256 = entry.sha256;
                    if entry.cached {
                        index.cached += 1;
                    } else {
                        index.computed += 1;
                    }
                    match entry.text {
                        Ok(text) => {
                            for row in text.lines().skip(2).filter_map(row) {
                                index.add(i as u32, row);
                            }
                        }
                        Err(e) => index.problems.push(format!("{corpus}/{label}: {e}")),
                    }
                });
            }
        });
        let mut index = index.into_inner().unwrap_or_default();
        index.problems.sort();
        index
    }
}

struct Entry {
    sha256: String,
    /// The entry's text, checked line by line; or why the image has none.
    text: Result<String, String>,
    cached: bool,
}

fn key(digest: &str, corpus: &str, label: &str, sha: &str) -> String {
    let material = format!("{SCHEMA}\n{digest}\n{corpus}\n{label}\n{sha}");
    atlas_shared::sha256(material.as_bytes())
}

/// One image's sites, from the cache or read. A failure to read the file is not kept; a failure to
/// parse it is, since the same bytes fail the same way.
fn entry(
    corpus: &str,
    label: &str,
    path: &Path,
    platform: atlas_image::sce::Platform,
    cache: Option<&Path>,
    digest: &str,
) -> Entry {
    let failed = |e: String| Entry {
        sha256: String::new(),
        text: Err(e),
        cached: false,
    };
    if let Err(e) = crate::corpus::check_scope(path, platform) {
        return failed(e);
    }
    // Hashed as it is read, so an image whose entry is cached is never held whole.
    let sha256 = match atlas_shared::sha256_file(path) {
        Ok(s) => s,
        Err(e) => return failed(e),
    };
    let file = cache.map(|c| c.join(format!("{}.tsv", key(digest, corpus, label, &sha256))));
    if let Some(text) = file
        .as_ref()
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| check(t, corpus, label, &sha256))
    {
        return Entry {
            sha256,
            text,
            cached: true,
        };
    }
    let bytes = match std::fs::read(path) {
        Ok(b) if atlas_shared::sha256(&b) == sha256 => b,
        Ok(_) => return failed("the file changed while it was read".into()),
        Err(e) => return failed(e.to_string()),
    };
    let text = encode(&scan_image(bytes), corpus, label, &sha256);
    if let (Some(file), Some(dir)) = (&file, cache) {
        let tmp = file.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::create_dir_all(dir).is_ok() && std::fs::write(&tmp, &text).is_ok() {
            let _ = std::fs::rename(&tmp, file);
        }
    }
    let text = check(text, corpus, label, &sha256)
        .unwrap_or_else(|| Err("the entry written does not read back".into()));
    Entry {
        sha256,
        text,
        cached: false,
    }
}

/// Every site of every import in `raw`, and every reference to one of its own function exports.
pub fn scan_image(raw: Vec<u8>) -> Result<Vec<Found>, String> {
    let elf = atlas_image::sce::unwrap_self(raw)?;
    let image = callsites::Image::parse(&elf)?;
    // An image whose SCE tables do not read still has its imports; it only names no export.
    let mut own: BTreeMap<u64, Vec<(String, String)>> = BTreeMap::new();
    if let Ok(sce) = atlas_image::sce::SceImage::parse(&elf) {
        for e in sce.exports.iter().filter(|e| e.is_function) {
            own.entry(e.address)
                .or_default()
                .push((e.nid.clone(), e.library.clone()));
        }
    }
    for v in own.values_mut() {
        v.sort();
        v.dedup();
    }
    let wanted: BTreeSet<usize> = (0..image.imports.len()).collect();
    let targets: BTreeSet<u64> = own.keys().copied().collect();
    let (sites, direct) = image.sites_and_direct(&wanted, &targets);
    let mut out = Vec::new();
    for s in sites {
        let import = &image.imports[s.import];
        out.push(Found {
            nid: import.nid.clone(),
            library: import.library.clone(),
            at: s.at,
            class: s.class,
            function: s.function,
            own: false,
        });
    }
    for d in direct {
        for (nid, library) in own.get(&d.target).into_iter().flatten() {
            out.push(Found {
                nid: nid.clone(),
                library: Some(library.clone()),
                at: d.at,
                class: d.class,
                function: d.function,
                own: true,
            });
        }
    }
    Ok(out)
}

fn class_from(name: &str) -> Option<Class> {
    [Class::Call, Class::Tail, Class::Indirect, Class::Ref]
        .into_iter()
        .find(|c| c.name() == name)
}

/// The cache entry: a header naming the image, then one line per site, or one `error` line.
fn encode(found: &Result<Vec<Found>, String>, corpus: &str, label: &str, sha: &str) -> String {
    use std::fmt::Write;
    let mut out = format!("{SCHEMA}\nimage\t{corpus}\t{label}\t{sha}\n");
    match found {
        Err(e) => {
            let _ = writeln!(out, "error\t{}", e.replace(['\t', '\n'], " "));
        }
        Ok(sites) => {
            for s in sites {
                let (start, end) = s.function.map_or(("-".into(), "-".into()), |(a, b)| {
                    (format!("{a:x}"), format!("{b:x}"))
                });
                let _ = writeln!(
                    out,
                    "site\t{}\t{}\t{}\t{:x}\t{start}\t{end}\t{}",
                    s.nid,
                    s.library.as_deref().unwrap_or("-"),
                    s.class.name(),
                    s.at,
                    u8::from(s.own)
                );
            }
        }
    }
    out
}

/// One `site` line of an entry, borrowed from its text.
struct Row<'a> {
    nid: &'a str,
    library: Option<&'a str>,
    at: u64,
    class: Class,
    function: Option<(u64, u64)>,
    own: bool,
}

fn row(line: &str) -> Option<Row<'_>> {
    let hex = |s: &str| u64::from_str_radix(s, 16).ok();
    let f: Vec<&str> = line.split('\t').collect();
    let ["site", nid, library, class, at, start, end, own] = f.as_slice() else {
        return None;
    };
    Some(Row {
        nid,
        library: (*library != "-").then_some(*library),
        at: hex(at)?,
        class: class_from(class)?,
        function: match (*start, *end) {
            ("-", "-") => None,
            (a, b) => Some((hex(a)?, hex(b)?)),
        },
        own: match *own {
            "0" => false,
            "1" => true,
            _ => return None,
        },
    })
}

/// `text` when it is exactly an entry for this image and every line of it reads, or the image's
/// recorded failure; `None` otherwise, so it is recomputed.
fn check(text: String, corpus: &str, label: &str, sha: &str) -> Option<Result<String, String>> {
    let mut lines = text.lines();
    if lines.next()? != SCHEMA || lines.next()? != format!("image\t{corpus}\t{label}\t{sha}") {
        return None;
    }
    let rest: Vec<&str> = lines.collect();
    if let [error] = rest.as_slice() {
        if let Some(why) = error.strip_prefix("error\t") {
            return Some(Err(why.to_string()));
        }
    }
    if !rest.iter().all(|l| row(l).is_some()) {
        return None;
    }
    Some(Ok(text))
}

/// What a ceiling run recorded at one site, from the callee's `measured/` file (corpus
/// [`SYSTEM`]) or its `measured/callers/<corpus>/` file.
#[derive(Debug, Clone, PartialEq)]
pub enum Run {
    /// The `callers[]` entry, the function record it sits in, and the file.
    Reached {
        caller: Value,
        function: Value,
        file: String,
    },
    /// Why nothing is shown: no run reached it, and what was looked in.
    NotReached(String),
}

/// What [`run_at`] looks in for a library: its own measurement under [`SYSTEM`], then each of
/// `corpora` (its `measured/<platform>/callers/<id>/<lib>/`, read by the caller), as `(corpus id,
/// directory, document)`.
pub fn run_files(measured: &Value, corpora: Vec<Value>) -> Vec<(String, String, Value)> {
    let library = measured["library"].as_str().unwrap_or("");
    let platform = measured["image"]["platform"]
        .as_str()
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    let mut files = vec![(
        SYSTEM.to_string(),
        format!("measured/{platform}/{library}/"),
        measured.clone(),
    )];
    for doc in corpora {
        let id = atlas_format::measured::read::<atlas_format::callers::Id>(&doc["corpus"])
            .map(|c| c.id)
            .unwrap_or_default();
        files.push((
            id.clone(),
            format!("measured/{platform}/callers/{id}/{library}/"),
            doc,
        ));
    }
    files
}

/// The run at `site` of `nid`, looked up in `files`: `(corpus id, file name, document)`, the callee's
/// own measurement under [`SYSTEM`]. The entry must name the image by the same sha256.
pub fn run_at(index: &Index, site: &Site, nid: &str, files: &[(String, String, Value)]) -> Run {
    match RunsOf::new(nid, files).at(index, site) {
        RunAt::Reached {
            caller,
            function,
            file,
        } => Run::Reached {
            caller: caller.clone(),
            function: function.clone(),
            file: file.to_string(),
        },
        RunAt::NotReached(missed) => Run::NotReached(missed.words()),
    }
}

/// Why no run is recorded at a site, as [`RunsOf::at`] finds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missed {
    /// A run is made only at a direct call.
    NotACall(Class),
    /// The site lies in no function `.eh_frame` lists.
    NoFunction,
    /// No measurement of the library's callers in the site's corpus.
    NoFile { corpus: String },
    /// The file records the site in an image of another sha256.
    OtherImage {
        file: String,
        id: String,
        recorded: String,
        indexed: String,
    },
    /// The file records no run at the site.
    NotRecorded { file: String, id: String },
}

impl Missed {
    /// As a person reads it: `no run reached it: …`.
    pub fn words(&self) -> String {
        match self {
            Missed::NotACall(class) => format!(
                "no run reached it: a ceiling run is made only at a direct call, and this is a {}",
                class.name()
            ),
            Missed::NoFunction => {
                "no run reached it: the site lies in no function .eh_frame lists".into()
            }
            Missed::NoFile { corpus } => format!(
                "no run reached it: no measurement of this library's callers in corpus {corpus}"
            ),
            Missed::OtherImage {
                file,
                id,
                recorded,
                indexed,
            } => format!(
                "no run reached it: {file} records {id} in an image with sha256 {recorded}, not \
                 {indexed}"
            ),
            Missed::NotRecorded { file, id } => {
                format!("no run reached it: {file} records no {id}")
            }
        }
    }
}

/// What a run recorded at one site, borrowed from the files [`RunsOf`] reads.
#[derive(Debug, Clone, PartialEq)]
pub enum RunAt<'a> {
    /// The `callers[]` entry, the function record it sits in, and the file.
    Reached {
        caller: &'a Value,
        function: &'a Value,
        file: &'a str,
    },
    NotReached(Missed),
}

/// ATL-84: the runs of `nid` recorded in `files` (`(corpus id, file name, document)`, as
/// [`run_files`] lists them), each corpus's callers keyed by their site's id once, so the runs of
/// thousands of sites are looked up without reading every caller for each: what [`run_at`] reads.
pub struct RunsOf<'a> {
    /// Per corpus, the first file of it: its name, the function's record, its callers by id.
    by_corpus: BTreeMap<&'a str, (&'a str, &'a Value, BTreeMap<&'a str, &'a Value>)>,
}

impl<'a> RunsOf<'a> {
    pub fn new(nid: &str, files: &'a [(String, String, Value)]) -> RunsOf<'a> {
        let mut by_corpus = BTreeMap::new();
        for (corpus, file, doc) in files {
            if by_corpus.contains_key(corpus.as_str()) {
                continue;
            }
            let function = &doc["functions"][nid];
            let mut callers = BTreeMap::new();
            for c in function["callers"].as_array().into_iter().flatten() {
                if let Some(id) = c["id"].as_str() {
                    callers.entry(id).or_insert(c);
                }
            }
            by_corpus.insert(corpus.as_str(), (file.as_str(), function, callers));
        }
        RunsOf { by_corpus }
    }

    /// The run at `site`: the entry must name the image by the same sha256.
    pub fn at(&self, index: &Index, site: &Site) -> RunAt<'a> {
        let image = &index.images[site.image as usize];
        if site.class != Class::Call {
            return RunAt::NotReached(Missed::NotACall(site.class));
        }
        let Some(id) = index.id(site) else {
            return RunAt::NotReached(Missed::NoFunction);
        };
        let Some((file, function, callers)) = self.by_corpus.get(image.corpus.as_str()) else {
            return RunAt::NotReached(Missed::NoFile {
                corpus: image.corpus.clone(),
            });
        };
        match callers.get(id.as_str()) {
            Some(c) if c["image_sha256"] == image.sha256.as_str() => RunAt::Reached {
                caller: c,
                function,
                file,
            },
            Some(c) => RunAt::NotReached(Missed::OtherImage {
                file: file.to_string(),
                id,
                recorded: c["image_sha256"].as_str().unwrap_or("?").to_string(),
                indexed: image.sha256.clone(),
            }),
            None => RunAt::NotReached(Missed::NotRecorded {
                file: file.to_string(),
                id,
            }),
        }
    }
}

const REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];

/// A run's record as lines a person reads: per argument register, who wrote it and what it held,
/// then the readings, and whether this site is one the ceiling or the callers' classes rest on.
pub fn describe(run: &Run, id: &str) -> Vec<String> {
    let (caller, function, file) = match run {
        Run::NotReached(why) => return vec![why.clone()],
        Run::Reached {
            caller,
            function,
            file,
        } => (caller, function, file),
    };
    let mut out = vec![format!(
        "the arguments at the call, as the ceiling run saw them ({file}):"
    )];
    let flag = |key: &str, p: usize| caller[key][p].as_bool() == Some(true);
    for (p, reg) in REGS.iter().enumerate() {
        let w = &caller["arg_writers"][p];
        let written = match w["by"].as_str() {
            Some("instruction") => format!(
                "written at {} ({} bits{})",
                w["at"].as_str().unwrap_or("?"),
                w["bits"],
                match w["source_bits"].as_u64() {
                    Some(b) => format!(", from {b}"),
                    None => String::new(),
                }
            ),
            Some("callee") => format!(
                "left by the call at {}",
                w["call_at"].as_str().unwrap_or("?")
            ),
            Some("emulated_call") => "the clobber marker: the caller did not set it".into(),
            _ if caller["arg_writers"].is_array() => "not written since entry".into(),
            _ => "no writer recorded".into(),
        };
        let mut held = Vec::new();
        if flag("arg_address", p) {
            held.push("an address");
        }
        if flag("arg_zero", p) {
            held.push("zero");
        }
        let held = if held.is_empty() {
            String::new()
        } else {
            format!(" · held {}", held.join(", "))
        };
        out.push(format!("  arg{p} {reg}: {written}{held}"));
    }
    let n = |k: &str| {
        caller[k]
            .as_u64()
            .map_or_else(|| "none".to_string(), |v| v.to_string())
    };
    out.push(format!(
        "  sound ceiling {} · if nothing forwarded {} · float {} · stack eightbytes {}",
        n("sound_ceiling"),
        n("if_nothing_forwarded"),
        n("float_sound_ceiling"),
        n("stack_written")
    ));
    out.push(format!(
        "  first call {} · modes agree {} · accepted {}",
        caller["first_call"], caller["modes_agree"], caller["accepted"]
    ));
    if let Some(p) = caller["planted"].as_str() {
        out.push(format!("  reached only when {p} (ABI-40)"));
    }
    // ps4-abi ABI-54: the imports the run called around the call, by NID.
    let nids = |k: &str| -> Option<String> {
        let l: Vec<&str> = caller[k]
            .as_array()?
            .iter()
            .filter_map(|n| n.as_str())
            .collect();
        Some(if l.is_empty() {
            "none".into()
        } else {
            l.join(" → ")
        })
    };
    if let (Some(before), Some(after)) = (nids("before"), nids("after")) {
        out.push(format!(
            "  imports the run called before it: {before} · after it: {after}"
        ));
    }
    for key in ["arity", "float_arity", "stack_arity"] {
        let bounds: atlas_format::measured::Bounds =
            atlas_format::measured::read(&function[key]).unwrap_or_default();
        if let Some(c) = bounds.ceiling.filter(|c| c.callers.iter().any(|x| x == id)) {
            out.push(format!(
                "  this site is one the {key} ceiling of {} rests on",
                c.value
            ));
        }
    }
    for c in function["caller_classes"].as_array().into_iter().flatten() {
        let p = c["position"].as_u64().unwrap_or(0) as usize;
        out.push(format!(
            "  callers' class of arg{p}: {} over {} site(s); here {}",
            c["class"].as_str().unwrap_or("?"),
            c["sites"],
            if flag("arg_address", p) {
                "an address"
            } else if flag("arg_zero", p) {
                "zero"
            } else {
                "no address"
            }
        ));
    }
    out
}
