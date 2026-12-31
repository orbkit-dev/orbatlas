// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A function's code (ps4-abi ABI-46, doc-5 §3.3 and §4): its listing from the user's own image, which
//! abi-core builds and this only holds. ⚠ Nothing here is written anywhere: the listing is shown and
//! dropped, and the names file is saved from the session, which never sees it.
//!
//! Or its C (ps4-abi ABI-82, doc-5 §3.3): Ghidra's decompiler reads the user's image, told what `names/` and
//! `measured/` say (ps4-abi ABI-80), and the C is held in memory only. It is a reading aid and never a fact
//! (ps4-abi decision-25): every prototype and type it prints that is not ours is marked as Ghidra's guess,
//! and every call with what its prototype rests on (ps4-abi ABI-131).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::Session;
use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::ghidra_facts::{self, Facts, Function, Library};
use atlas_decomp::listing::{self, Jump, Line, Naming};
use atlas_decomp::tables::Tables;
use atlas_external::freebsd::Syscall;
use atlas_image::ghidra_image::{self, BinaryImage};
use atlas_image::image::Image;

pub mod global_size;

/// atl-107.65: the C several projects opened at one root read, by the library's image and its
/// sha256, what decomp was told of it ([`told`]) and the function's address: what one read, another need not.
#[derive(Clone, Debug, Default)]
pub struct SharedC(Arc<std::sync::Mutex<SharedRead>>);

type SharedRead = BTreeMap<(String, String, u64, u64), Arc<Pseudo>>;

impl SharedC {
    fn read(&self) -> std::sync::MutexGuard<'_, SharedRead> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct Code {
    /// The store the images are looked up in, each at `<platform>/firmware/<firmware>`.
    cache: PathBuf,
    /// The home directory, where an image the cache lacks is shown as `~/…`.
    home: Option<PathBuf>,
    /// Per library, its image or ps4-abi doc-5 §4's message saying why there is none, opened when first
    /// shown: a session holds several libraries (ps4-abi ABI-64).
    pointer_accesses: RefCell<BTreeMap<ReadKey, Vec<crate::pointer_access::Access>>>,
    /// Immutable projections of the selected session measurement. Drop superseded revisions.
    views: RefCell<BTreeMap<(ReadKey, String), Arc<serde_json::Value>>>,
    imported_parts: RefCell<BTreeMap<(String, String), ImportedParts>>,
    images: RefCell<BTreeMap<String, CachedImage>>,
    syscalls: Vec<(String, BTreeMap<u64, Syscall>)>,
    /// NID → name for every library, each checked against its NID by whoever supplied it.
    names: BTreeMap<String, String>,
    /// The NIDs of `names` that ps5rs names (atl-107.78): ps4libdoc gives them none.
    ps5rs: BTreeSet<String>,
    /// Ghidra's decompiler, for the C (ps4-abi ABI-82); `None` shows why there is none.
    ghidra: Option<Decomp>,
    /// How long decomp may take to start, or to read one function, before it is killed.
    timeout: std::time::Duration,
    reader: RefCell<Reader>,
    /// How many functions decomp was asked for.
    asked: Cell<usize>,
    /// Whether decomp's print options are sent (ps4-abi ABI-166): always, but for a test's control.
    print_options: bool,
    /// Per platform, library nothing measures and firmware, the image the store holds of it
    /// ([`atlas_measure::module_cache::unmeasured`]) and ps4libdoc's names for its exports, or why
    /// there is none (ps4-abi ABI-136.22).
    unmeasured: RefCell<BTreeMap<UnmeasuredKey, Result<Unmeasured, String>>>,
    /// Per platform, firmware and file name, a system library that a source of a constant names
    /// and nothing measures (atl-107.96), found in the store.
    system_files: RefCell<BTreeMap<(String, String), Arc<serde_json::Value>>>,
    /// By platform's root and firmware, how many registers the functions measured there take.
    ceilings: RefCell<BTreeMap<(PathBuf, String), Arc<atlas_measure::reach::Ceilings>>>,
    /// Per image, the facts decomp would be told, made for a call's card when the image is not
    /// open in decomp (ps4-abi ABI-136.23), with what they rest on.
    facts: RefCell<BTreeMap<String, (ReadKey, Arc<Facts>)>>,
    /// ATL-84: the callers' C kept across runs, of the images of caller corpora alone.
    kept: RefCell<crate::commands::kept_c::Kept>,
    shared: Option<SharedC>,
}

/// Resolution and decoded evidence share the existing identity/digest image cache.
struct CachedImage {
    opened: Result<Opened, String>,
    /// Its file as it was when it was opened: one that did not open is tried again once it changed.
    stamp: Stamp,
    sources: BTreeMap<(PathBuf, String), Result<Arc<crate::reading::SourceMeasurement>, String>>,
}

impl CachedImage {
    fn open(cache: &Path, home: Option<&Path>, measured: &serde_json::Value) -> Self {
        let stamp = stamp(cache, home, measured);
        Self {
            opened: open_from(cache, home, measured),
            stamp,
            sources: BTreeMap::new(),
        }
    }
}

/// An image's file as it is now: its length and when it was written; none where there is none.
pub(crate) type Stamp = Option<(u64, Option<std::time::SystemTime>)>;

/// The [`Stamp`] of the file the image `measured` was measured from is looked for at.
pub(crate) fn stamp(cache: &Path, home: Option<&Path>, measured: &serde_json::Value) -> Stamp {
    let path = atlas_measure::module_cache::Wanted::of(cache, home, measured)
        .ok()?
        .path;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

/// An image read for its code, and the data objects it exports (ATL-16), which the image's own
/// reading leaves out and the measuring digest does not hash.
struct Opened {
    evidence: crate::reading::Evidence,
    image: Arc<Image>,
    objects: Vec<atlas_decomp::objects::Exported>,
    /// Its jump tables (atl-107.76), each read when decomp reads its function wrong, or the function is
    /// listed or cited (atl-107.86), and kept with the image: they follow from it alone.
    tables: Arc<Tables>,
    /// ATL-59.11: how many direct calls and jumps of the image reach each function start, an
    /// export or not, a conditional jump counted (ATL-107.66), which [`Image::unexported`]'s own
    /// count leaves out; none where the image lists no function.
    direct_callers: BTreeMap<u64, usize>,
    graph: Result<crate::xrefs::FunctionGraph, String>,
    /// ATL-103: `[start, end)` of every function `.eh_frame` lists, sorted, an export's as an
    /// unexported one's; none where the image lists none.
    functions: Vec<(u64, u64)>,
}

impl Opened {
    fn bounds(&self, address: u64) -> Option<(u64, u64)> {
        let i = self
            .functions
            .partition_point(|&(start, _)| start <= address);
        let &(start, end) = i.checked_sub(1).and_then(|i| self.functions.get(i))?;
        (address < end).then_some((start, end))
    }
}

enum ImageView<'a> {
    Fresh(std::borrow::Cow<'a, serde_json::Value>),
    Shared(Arc<serde_json::Value>),
}

pub(crate) struct LibraryParts {
    pub measured: serde_json::Value,
    pub names: serde_json::Map<String, serde_json::Value>,
}

struct ImportedParts {
    key: ReadKey,
    parts: Option<Arc<LibraryParts>>,
}

impl AsRef<serde_json::Value> for ImageView<'_> {
    fn as_ref(&self) -> &serde_json::Value {
        match self {
            Self::Fresh(view) => view.as_ref(),
            Self::Shared(view) => view.as_ref(),
        }
    }
}

/// The image `measured` was measured from, from `cache` ([`atlas_measure::module_cache::find`]),
/// with the data objects it exports.
fn open_from(
    cache: &Path,
    home: Option<&Path>,
    measured: &serde_json::Value,
) -> Result<Opened, String> {
    let raw = atlas_measure::module_cache::find(cache, home, measured)?;
    let path = atlas_measure::module_cache::Wanted::of(cache, home, measured)?.path;
    let at = |e: String| format!("{}: {e}", path.display());
    let elf = atlas_image::sce::unwrap_self(raw).map_err(at)?;
    let image = Arc::new(Image::read(elf.clone()).map_err(at)?);
    let objects = atlas_decomp::objects::exported(&elf, &image);
    let evidence = crate::reading::Evidence::read(&elf, &image)?;
    let graph = crate::xrefs::FunctionGraph::read(&elf, &image, &evidence);
    let direct_callers = if image.unexported_starts().next().is_some() {
        graph
            .as_ref()
            .map(|g| g.direct_callers.clone())
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let functions = evidence.functions.clone();
    Ok(Opened {
        tables: Arc::clone(&evidence.tables),
        evidence,
        image,
        objects,
        direct_callers,
        graph,
        functions,
    })
}

/// (platform, library, firmware) of an unmeasured image.
type UnmeasuredKey = (String, String, String);

/// The image of a library nothing measures, as the store holds it, and ps4libdoc's names for what
/// it exports, each hashed to its NID (ps4-abi decision-8).
#[derive(Debug, Clone)]
struct Unmeasured {
    image: serde_json::Value,
    names: BTreeMap<String, String>,
}

impl Code {
    /// The image `measured` was measured from, looked up in the store at `cache`
    /// (`<store>/<platform>/firmware/<firmware>`, ps4-abi decision-32, ATL-66.2).
    pub fn open(cache: &Path, measured: &serde_json::Value) -> Code {
        let image = CachedImage::open(cache, None, measured);
        Code {
            cache: cache.to_path_buf(),
            home: None,
            pointer_accesses: RefCell::default(),
            views: RefCell::default(),
            imported_parts: RefCell::default(),
            images: RefCell::new(BTreeMap::from([(image_key(measured), image)])),
            syscalls: Vec::new(),
            names: BTreeMap::new(),
            ps5rs: BTreeSet::new(),
            ghidra: None,
            timeout: atlas_decomp::decomp::DEFAULT_TIMEOUT,
            reader: RefCell::new(Reader::default()),
            asked: Cell::new(0),
            print_options: true,
            unmeasured: RefCell::new(BTreeMap::new()),
            system_files: RefCell::default(),
            ceilings: RefCell::default(),
            facts: RefCell::new(BTreeMap::new()),
            kept: RefCell::new(crate::commands::kept_c::Kept::none()),
            shared: None,
        }
    }

    /// Retain the selected measurement's image view across function and per-global reads.
    /// Arbitrary caller-owned documents and temporary editing scopes are projected afresh.
    pub(crate) fn measured_view(
        &self,
        session: &Session,
        name: &str,
    ) -> Result<Arc<serde_json::Value>, String> {
        let measured = session.shown_measured()?;
        if session.original_measurement.is_some() {
            return measured_image(measured, name).map(|view| Arc::new(view.into_owned()));
        }
        self.cached_view(session, measured, name, &BTreeSet::new())
    }

    fn cached_view(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        name: &str,
        imports: &BTreeSet<String>,
    ) -> Result<Arc<serde_json::Value>, String> {
        let key = Self::key(session, measured, imports);
        let at = (key.clone(), canonical_image(name).to_string());
        let mut views = self.views.borrow_mut();
        if let Some(view) = views.get(&at) {
            return Ok(Arc::clone(view));
        }
        let view = Arc::new(measured_image(measured, name)?.into_owned());
        views.retain(|(read, _), _| read.image != key.image || read == &key);
        views.insert(at, Arc::clone(&view));
        Ok(view)
    }

    /// Listing jumps share their imported library documents and projections too.
    pub(crate) fn library_parts_at(
        &self,
        session: &Session,
        caller: &serde_json::Value,
        library: &str,
        firmware: &str,
    ) -> Option<Arc<LibraryParts>> {
        let key = Self::key(session, caller, &BTreeSet::from([library.into()]));
        let at = (library.to_string(), firmware.to_string());
        let mut held = self.imported_parts.borrow_mut();
        if session.original_measurement.is_none() {
            if let Some(found) = held.get(&at).filter(|found| found.key == key) {
                return found.parts.clone();
            }
        }
        let parts = session
            .library_parts_at(library, firmware)
            .map(|(measured, names)| Arc::new(LibraryParts { measured, names }));
        if session.original_measurement.is_none() {
            held.insert(
                at,
                ImportedParts {
                    key,
                    parts: parts.clone(),
                },
            );
        }
        parts
    }

    pub(crate) fn imported_view(
        &self,
        session: &Session,
        parts: &LibraryParts,
        name: &str,
    ) -> Result<Arc<serde_json::Value>, String> {
        if session.original_measurement.is_some() {
            return measured_image(&parts.measured, name).map(|view| Arc::new(view.into_owned()));
        }
        let library = parts.measured["library"].as_str().unwrap_or("");
        self.cached_view(
            session,
            &parts.measured,
            name,
            &BTreeSet::from([library.into()]),
        )
    }

    fn image_view<'a>(
        &self,
        session: &Session,
        measured: &'a serde_json::Value,
    ) -> Result<ImageView<'a>, String> {
        if self
            .views
            .borrow()
            .values()
            .any(|view| std::ptr::eq(view.as_ref(), measured))
        {
            return Ok(ImageView::Fresh(std::borrow::Cow::Borrowed(measured)));
        }
        let name = record_image(measured, &serde_json::Value::Null);
        if session.original_measurement.is_none()
            && session
                .shown_measured()
                .is_ok_and(|shown| std::ptr::eq(shown, measured))
        {
            return self.measured_view(session, name).map(ImageView::Shared);
        }
        measured_image(measured, name).map(ImageView::Fresh)
    }

    /// ATL-90: the error codes of the firmware the image `measured` names was measured at, on its
    /// platform (an image of no firmware, a corpus's: the session's), from the session's tables of
    /// the store ([`crate::error_names::Tables`], read once per firmware); empty where it reads no
    /// store.
    fn error_codes(
        &self,
        session: &Session,
        measured: &serde_json::Value,
    ) -> Arc<atlas_choices::error_codes::ErrorCodes> {
        let image = &measured["image"];
        let at = session.selection();
        let platform = image["platform"]
            .as_str()
            .map_or_else(|| at.platform.clone(), str::to_string);
        let firmware = image["firmware"]
            .as_str()
            .filter(|f| !f.is_empty())
            .map_or_else(|| at.firmware.clone(), str::to_string);
        let mut table = session
            .error_tables()
            .get(&platform, &firmware)
            .unwrap_or_default();
        let chosen = crate::error_names::chosen(session);
        if chosen.is_empty() {
            return table;
        }
        for (value, (name, source)) in chosen {
            Arc::make_mut(&mut table)
                .codes
                .entry(value)
                .or_insert_with(|| atlas_choices::error_codes::Named {
                    name,
                    from: match source {
                        atlas_api::Source::ModelReading { .. } => source.words(),
                        atlas_api::Source::Reading { image, at, .. } => {
                            format!("reading {image} at {at}")
                        }
                        _ => unreachable!("chosen errors have reading provenance"),
                    },
                    of: String::new(),
                    image: String::new(),
                    also: Vec::new(),
                });
        }
        table
    }

    /// Which image of `library`, which nothing measures, the store holds for the session's platform
    /// at `firmware`, in the
    /// shape the code reads a measured file's (ps4-abi ABI-136.22); or why the store holds none. Looked for
    /// once per library and firmware.
    pub fn unmeasured(
        &self,
        session: &Session,
        library: &str,
        firmware: &str,
    ) -> Result<serde_json::Value, String> {
        let platform = session.selection().platform.clone();
        let key = (platform.clone(), library.to_string(), firmware.to_string());
        let mut all = self.unmeasured.borrow_mut();
        let found = all.entry(key).or_insert_with(|| {
            // ATL-84: an image of a caller corpus, read only, named by nothing of its own.
            if let Some(c) = atlas_api::CorpusImage::of(library) {
                let image = atlas_measure::module_cache::corpus_image(
                    &self.cache,
                    &platform,
                    &c.corpus,
                    &c.image,
                    library,
                    firmware,
                )?;
                return Ok(Unmeasured {
                    image,
                    names: BTreeMap::new(),
                });
            }
            let system = atlas_api::SystemImage::of(library);
            let image = match &system {
                Some(s) => atlas_measure::module_cache::system_image(
                    &self.cache,
                    &platform,
                    &s.path,
                    library,
                    firmware,
                ),
                None => atlas_measure::module_cache::unmeasured(
                    &self.cache,
                    self.home.as_deref(),
                    &platform,
                    library,
                    firmware,
                ),
            }?;
            let source = image["image"]["source_path"].as_str().unwrap_or("");
            // A list names an export by its library: a system image's is the one its file is named
            // after.
            let named = system.as_ref().map_or(library, |s| {
                s.file().rsplit_once('.').map_or(s.file(), |(n, _)| n)
            });
            let names = session
                .known_names_in(named, source)?
                .into_iter()
                .map(|(nid, k)| (nid, k.name))
                .collect();
            Ok(Unmeasured { image, names })
        });
        found
            .as_ref()
            .map(|u| u.image.clone())
            .map_err(Clone::clone)
    }

    /// ps4libdoc's names for the exports of the unmeasured image `measured` names; none for any
    /// other.
    fn unmeasured_names(&self, measured: &serde_json::Value) -> BTreeMap<String, String> {
        if !atlas_measure::module_cache::is_unmeasured(measured) {
            return BTreeMap::new();
        }
        let key = (
            measured["image"]["platform"]
                .as_str()
                .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
                .to_string(),
            measured["library"].as_str().unwrap_or("").to_string(),
            measured["image"]["firmware"]
                .as_str()
                .unwrap_or("")
                .to_string(),
        );
        self.unmeasured
            .borrow()
            .get(&key)
            .and_then(|u| u.as_ref().ok())
            .map(|u| u.names.clone())
            .unwrap_or_default()
    }

    /// The name ps4libdoc gives `nid` of the unmeasured image `measured` names, hashed to it
    /// (ps4-abi decision-8), else its name in any library.
    pub fn known_name(&self, measured: &serde_json::Value, nid: &str) -> Option<String> {
        self.unmeasured_names(measured)
            .remove(nid)
            .or_else(|| self.names.get(nid).cloned())
    }

    /// The listing of the function the image `measured` names exports as `nid`, found by the
    /// image's own export table, with this image's measurements where present.
    pub fn export_lines(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Vec<Line>, String> {
        let args = if measured["functions"][nid].is_object() {
            Self::arg_names(session, nid)
        } else {
            Vec::new()
        };
        self.with_image_of(session, measured, args, |image, naming| {
            let address = image
                .export_address(nid)
                .ok_or_else(|| format!("the image exports no function {nid}"))?;
            // A shared export can have no measurement in this view. Only then make an
            // address-only record; never replace the image's measured uses or SDK gates.
            let mut view = measured.clone();
            if !view["functions"][nid].is_object() {
                view["functions"][nid] = serde_json::json!({});
            }
            view["functions"][nid]["address"] = serde_json::json!(format!("{address:#x}"));
            listing::list(image, nid, &view, naming)
        })
    }

    /// Legacy NID/address aliases and argument names, in the retained measured view.
    pub(crate) fn read_lines_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Vec<Line>, String> {
        self.with_image_of(
            session,
            measured,
            Self::arg_names(session, nid),
            |image, naming| listing::list(image, nid, measured, naming),
        )
    }

    pub(crate) fn identity(
        &self,
        session: &Session,
        complete: &serde_json::Value,
        measured: &serde_json::Value,
        explicit: bool,
        target: IdentityTarget<'_>,
    ) -> Result<FunctionIdentity, String> {
        self.with_image_of(session, measured, Vec::new(), |image, _| {
            resolve_identity(complete, measured, explicit, target, Some(image))
        })
    }

    /// Where the image `measured` names exports the function `nid`, by its own export table; `None`
    /// where it exports none by that NID, or why the image cannot say.
    pub fn export_address(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Option<u64>, String> {
        self.with_image_of(session, measured, Vec::new(), |image, _| {
            Ok(image.export_address(nid))
        })
    }

    /// ATL-84: the NIDs the image `measured` names exports at `address`; none where it exports
    /// nothing there.
    pub fn exports_at(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Vec<String>, String> {
        self.with_image_of(session, measured, Vec::new(), |image, _| {
            Ok(image.exports().get(&address).cloned().unwrap_or_default())
        })
    }

    /// A FreeBSD syscall table, labelled; the first given names a number, and any that lacks it
    /// marks it.
    pub fn with_syscalls(mut self, label: &str, table: BTreeMap<u64, Syscall>) -> Code {
        self.syscalls.push((label.to_string(), table));
        self
    }

    /// The home directory, written `~` where a missing image's directory is under it; the images
    /// are looked up again with it.
    pub fn with_home(mut self, home: Option<PathBuf>) -> Code {
        self.home = home;
        self.images.get_mut().clear();
        self
    }

    /// Names for the NIDs the code calls, in any library.
    pub fn with_names(mut self, names: BTreeMap<String, String>) -> Code {
        self.names.extend(names);
        self
    }

    /// As [`Self::with_names`], each name with the list that gives it.
    pub fn with_known(mut self, known: BTreeMap<String, atlas_external::known::Known>) -> Code {
        for (nid, k) in known {
            if matches!(k.list, atlas_external::known::List::Ps5rs { .. }) {
                self.ps5rs.insert(nid.clone());
            }
            self.names.insert(nid, k.name);
        }
        self
    }

    /// The listing of `nid`, or why there is none.
    pub fn lines(&self, session: &Session, nid: &str) -> Result<Vec<Line>, String> {
        let measured = session.shown_measured()?;
        self.with_image(session, Self::arg_names(session, nid), |image, naming| {
            listing::list(image, nid, measured, naming)
        })
    }

    /// The names of `nid`'s integer arguments, by the register each is in, as the listing shows
    /// them: a float in the list takes none of these.
    fn arg_names(session: &Session, nid: &str) -> Vec<Option<String>> {
        session
            .function_entry_of(nid)
            .map(|e| {
                e.params()
                    .iter()
                    .zip(session.arguments_of(nid))
                    .filter(|(_, argument)| argument.is_some())
                    .map(|(p, _)| p.name.clone().filter(|n| !n.is_empty()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The argument registers of `nid` passed along and no argument (ATL-59.15,
    /// [`listing::passed_along`]), above the count a person settled; none where none is settled.
    pub fn passed_along(
        &self,
        session: &Session,
        nid: &str,
    ) -> Result<Vec<listing::Passed>, String> {
        self.passed_along_of(session, session.shown_measured()?, nid)
    }

    pub fn passed_along_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Vec<listing::Passed>, String> {
        let Some(settled) = session.settled_arity(nid) else {
            return Ok(Vec::new());
        };
        self.with_image_of(
            session,
            measured,
            Self::arg_names(session, nid),
            |image, naming| {
                Ok(listing::passed_along(
                    image,
                    measured,
                    nid,
                    naming,
                    settled as usize,
                ))
            },
        )
    }

    /// The listing of `nid` in the image `measured` was measured from, one of the current library's
    /// versions (ps4-abi decision-29 §7): what `=` sets beside the selected version's.
    pub fn lines_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Vec<Line>, String> {
        self.with_image_of(session, measured, Vec::new(), |image, naming| {
            listing::list(image, nid, measured, naming)
        })
    }

    /// The store the images are looked up in.
    pub(crate) fn store(&self) -> &Path {
        &self.cache
    }

    /// The system library `name` of `owner`'s platform and firmware, found once. One that is not
    /// there is looked for again.
    pub(crate) fn system_file<E>(
        &self,
        owner: &serde_json::Value,
        name: &str,
        find: impl FnOnce() -> Result<serde_json::Value, E>,
    ) -> Result<Arc<serde_json::Value>, E> {
        let image = &owner["image"];
        let version = format!("{:?}", (&image["platform"], &image["firmware"]));
        let key = (version, name.to_string());
        if let Some(found) = self.system_files.borrow().get(&key) {
            return Ok(Arc::clone(found));
        }
        let found = Arc::new(find()?);
        self.system_files
            .borrow_mut()
            .insert(key, Arc::clone(&found));
        Ok(found)
    }

    /// The ceilings that the measurements of `owner`'s platform and firmware in the project at
    /// `root` prove, read once, as the reach files are held to them: none where a `core` file there
    /// is not one this orbatlas makes, and then an import may take every register.
    pub(crate) fn ceilings(
        &self,
        owner: &serde_json::Value,
        root: Option<&Path>,
    ) -> Arc<atlas_measure::reach::Ceilings> {
        use atlas_measure::reach::Ceilings;
        let platform = owner["image"]["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
        let firmware = owner["image"]["firmware"].as_str().unwrap_or("");
        let Some(root) = root else {
            return Arc::default();
        };
        let base = atlas_format::layout::root(&root.join("measured"), platform);
        let mut held = self.ceilings.borrow_mut();
        let made = held.entry((base.clone(), firmware.to_string()));
        let made = made.or_insert_with(|| {
            // The reference firmware's, else those of an older one beside them.
            let older = base.join("firmware").join(firmware);
            let read = |dir: &Path| Ceilings::read(dir, firmware).unwrap_or_default();
            let reference = read(&base);
            Arc::new(if reference == Ceilings::default() {
                read(&older)
            } else {
                reference
            })
        });
        Arc::clone(made)
    }

    pub(crate) fn source_measurement(
        &self,
        owner: &serde_json::Value,
        image: &str,
        root: Option<&Path>,
    ) -> Result<Arc<crate::reading::SourceMeasurement>, String> {
        let mut images = self.images.borrow_mut();
        let cached = images
            .entry(image_key(owner))
            .or_insert_with(|| CachedImage::open(&self.cache, self.home.as_deref(), owner));
        cached
            .sources
            .entry((
                root.unwrap_or(Path::new("")).to_path_buf(),
                canonical_image(image).into(),
            ))
            .or_insert_with(|| crate::reading::source_measurement(owner, image, root).map(Arc::new))
            .clone()
    }

    pub(crate) fn reading_image<R>(
        &self,
        measured: &serde_json::Value,
        f: impl FnOnce(&Image, &crate::reading::Evidence) -> R,
    ) -> Result<R, String> {
        let mut images = self.images.borrow_mut();
        self.opened(&mut images, measured)
            .map(|o| f(&o.image, &o.evidence))
    }

    /// The images open, by [`image_key`].
    pub(crate) fn images_open(&self) -> BTreeSet<String> {
        self.images.borrow().keys().cloned().collect()
    }

    /// The image of `key` let go of, with the measurement projected for it: opened again when it
    /// is next asked for.
    pub(crate) fn close_image(&self, key: &str) {
        self.images.borrow_mut().remove(key);
        self.views
            .borrow_mut()
            .retain(|(read, _), _| read.image != key);
    }

    /// The image `measured` was measured from, opened when first asked for, and again after a
    /// failure once its file changed.
    fn opened<'i>(
        &self,
        images: &'i mut BTreeMap<String, CachedImage>,
        measured: &serde_json::Value,
    ) -> Result<&'i Opened, String> {
        let (cache, home) = (self.cache.as_path(), self.home.as_deref());
        let held = images
            .entry(image_key(measured))
            .or_insert_with(|| CachedImage::open(cache, home, measured));
        if held.opened.is_err() && held.stamp != stamp(cache, home, measured) {
            *held = CachedImage::open(cache, home, measured);
        }
        held.opened.as_ref().map_err(Clone::clone)
    }

    /// A reading checked with the same listing and naming as the code view.
    pub(crate) fn reading_verdict(
        &self,
        session: &Session,
        source: &serde_json::Value,
        described: crate::reading::Subject,
        about: crate::reading::ReadingAbout,
        export: Option<&str>,
    ) -> crate::corpus_source::Verdict {
        use crate::reading::{Caller, ReadingAbout};
        let (ReadingAbout::Signature(parts), Some(nid), Ok(measured)) =
            (about, export, session.shown_measured())
        else {
            return self.quoted(session, None).verdict(source, described, about);
        };
        let entry = session.function_entry(nid);
        let entry = entry.map(|i| &session.names()["functions"][i]["params"]);
        let of = crate::reading::Described {
            owner: measured,
            subject: described.clone(),
            nid,
            params: entry.and_then(|p| p.as_array()).map(Vec::as_slice),
            names: session.names(),
        };
        let root = session.annotations_root.as_deref().and_then(Path::parent);
        match crate::reading::signature_caller(self, source, &of, parts, root) {
            Caller::Of(caller, start) => self
                .with_opened_of(session, &caller.selected, Vec::new(), |o, naming| {
                    Ok(o.evidence
                        .verify(&o.image, naming, source, Ok(Some(start)), about))
                })
                .unwrap_or_else(crate::corpus_source::Verdict::Unverified),
            Caller::Own(Some(why)) => {
                let own = measured["image"]["name"].as_str().unwrap_or("?");
                crate::reading::mismatch(source, own, Some(&why))
            }
            Caller::Unread(why) => crate::corpus_source::Verdict::Unverified(why),
            Caller::Own(None) => self.quoted(session, None).verdict(source, described, about),
        }
    }

    /// What the readings in the image `session` shows are held to: its code, listed with the names
    /// the session has now. It is made for one check and dropped with it, so a check of many
    /// sources names the image's functions once and the next check names them again. `labels` are
    /// those of the document the sources are of, in place of the session's.
    pub(crate) fn quoted(
        &self,
        session: &Session,
        labels: Option<BTreeMap<u64, String>>,
    ) -> Quoted<'_> {
        let shown = session.shown_measured();
        let read = |measured| {
            #[cfg(test)]
            OPENED_VIEWS.with(|count| count.set(count.get() + 1));
            let view = self.image_view(session, measured)?;
            let view = view.as_ref();
            // Why there is no image is why the reading is not verified, before any name.
            self.reading_image(view, |_, _| ())?;
            let mut naming = self.naming(session, view, Vec::new());
            if let Some(labels) = labels {
                naming.image.labels = labels;
            }
            Ok((image_key(view), naming))
        };
        Quoted {
            code: self,
            image: shown
                .as_ref()
                .map(|m| m["image"]["name"].as_str().map(str::to_string))
                .map_err(Clone::clone),
            read: shown.and_then(read),
        }
    }

    /// Whether `address` is a function start of the current library's image that it does not
    /// export (ps4-abi ABI-74), or why the image cannot say.
    pub fn is_unexported(&self, session: &Session, address: u64) -> Result<bool, String> {
        self.with_image(session, Vec::new(), |image, _| {
            Ok(image.unexported(address).is_some())
        })
    }

    /// Where the unexported function starting at `address` ends and how many sites of the image
    /// call it, `None` where no unexported function starts there, or why the image cannot say.
    pub fn unexported(
        &self,
        session: &Session,
        address: u64,
    ) -> Result<Option<(u64, usize)>, String> {
        self.unexported_of(session, session.shown_measured()?, address)
    }

    /// As [`Self::unexported`], in the image `measured` names.
    pub fn unexported_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Option<(u64, usize)>, String> {
        self.with_image_of(session, measured, Vec::new(), |image, _| {
            Ok(image.unexported(address))
        })
    }

    /// ATL-103: `[start, end)` of the function `.eh_frame` lists that `address` of the current
    /// library's image lies in, and where a call to its start leads (the listing's own
    /// [`listing::target`]); `None` where it lies in none, or why the image cannot say.
    pub fn function_around(
        &self,
        session: &Session,
        address: u64,
    ) -> Result<Option<(u64, u64, Jump)>, String> {
        self.function_around_of(session, session.shown_measured()?, address)
    }

    pub(crate) fn function_around_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Option<(u64, u64, Jump)>, String> {
        self.with_opened_of(session, measured, Vec::new(), |o, _| {
            Ok(o.bounds(address)
                .map(|(start, end)| (start, end, listing::target(&o.image, start))))
        })
    }

    /// The listing of the function `[start, end)` of the current library's image, one it does not
    /// export (ps4-abi ABI-74): labelled by its label in `names/` or `fn_<start>`, with no argument named.
    pub fn range_lines(
        &self,
        session: &Session,
        start: u64,
        end: u64,
    ) -> Result<Vec<Line>, String> {
        self.range_lines_of(session, session.shown_measured()?, start, end)
    }

    /// As [`Self::range_lines`], in the image `measured` names.
    pub fn range_lines_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        start: u64,
        end: u64,
    ) -> Result<Vec<Line>, String> {
        self.with_image_of(session, measured, Vec::new(), |image, naming| {
            Self::range_lines_in(image, naming, start, end, None)
        })
    }

    fn range_lines_in(
        image: &Image,
        naming: &Naming,
        start: u64,
        end: u64,
        count: Option<usize>,
    ) -> Result<Vec<Line>, String> {
        match count {
            Some(count) => listing::list_range_prefix(image, start, end, naming, count),
            None => listing::list_range(image, start, end, naming),
        }
    }

    /// The ordinary range listing, after validating alignment independently of the request.
    pub fn assembly_range(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        range: &atlas_api::AssemblyRange,
    ) -> Result<atlas_api::AssemblyListing, String> {
        if range.count.is_some() && range.end.is_some() {
            return Err("give count or end, not both".into());
        }
        if range.count == Some(0) || range.end.is_some_and(|end| end <= range.address) {
            return Err("count must be positive and end must follow address".into());
        }
        let count = range
            .count
            .unwrap_or(if range.end.is_some() { 200 } else { 64 })
            .min(200) as usize;
        self.with_opened_of(session, measured, Vec::new(), |opened, naming| {
            let segment = opened
                .image
                .module()
                .segment_at(range.address)
                .map_err(|_| format!("{:#x} lies outside the image", range.address))?;
            if !segment.executable
                || opened
                    .evidence
                    .listed(&opened.image, range.address)?
                    .is_none()
            {
                return Err(format!(
                    "{:#x} starts no instruction in the image's listing",
                    range.address
                ));
            }
            let image_end = segment.vaddr.saturating_add(segment.memsz);
            let following = opened
                .functions
                .iter()
                .map(|f| f.0)
                .chain(opened.image.exports().keys().copied())
                .filter(|&start| start > range.address)
                .min();
            let end = image_end
                .min(range.end.unwrap_or(u64::MAX))
                .min(following.unwrap_or(u64::MAX));
            let raw =
                Self::range_lines_in(&opened.image, naming, range.address, end, Some(count + 1))?;
            let mut export_owners = BTreeMap::new();
            if opened.bounds(range.address).is_none() {
                for (&start, nids) in opened.image.exports().range(..=range.address).rev() {
                    if let Ok(export) = listing::list_export(&opened.image, &nids[0], naming) {
                        if export
                            .iter()
                            .any(|line| line.address == Some(range.address))
                        {
                            export_owners.extend(
                                export
                                    .iter()
                                    .filter_map(|line| line.address.map(|at| (at, start))),
                            );
                            break;
                        }
                    }
                }
            }
            let mut lines: Vec<_> = raw
                .iter()
                .filter_map(|line| {
                    Some(atlas_api::AssemblyLine {
                        address: line.address?,
                        instruction: crate::reading::instruction(line),
                        function_start: opened
                            .bounds(line.address?)
                            .map(|f| f.0)
                            .or_else(|| export_owners.get(&line.address?).copied()),
                    })
                })
                .collect();
            let (next_address, note) = if lines.len() > count {
                let next = lines[count].address;
                lines.truncate(count);
                (
                    Some(next),
                    format!("cut after {count} instructions; continue at {next:#x}"),
                )
            } else if following == Some(end) {
                (
                    Some(end),
                    format!(
                        "stopped before function begins at {end:#x} (or before undecodable bytes)"
                    ),
                )
            } else if end == image_end {
                (
                    None,
                    format!(
                        "stopped by executable segment end {end:#x} (or before undecodable bytes)"
                    ),
                )
            } else {
                (
                    None,
                    format!("stopped at exclusive end {end:#x} or before undecodable bytes"),
                )
            };
            // A table passed over is a line of its own there, and none of the instructions here.
            let shown = raw
                .iter()
                .take_while(|l| l.address.is_none() || l.address != next_address);
            let tables = shown
                .filter(|l| l.address.is_none())
                .flat_map(|l| &l.notes)
                .filter(|n| n.contains(listing::NO_CODE));
            let note = tables.fold(note, |note, table| format!("{note}; {table}"));
            Ok(atlas_api::AssemblyListing {
                library: range.library.clone(),
                image: measured["image"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                lines,
                note,
                next_address,
            })
        })
    }

    /// The call-site graph of every image this library's measured functions live in.
    pub(crate) fn function_graphs(
        &self,
        session: &Session,
        additional: &[atlas_api::FunctionId],
    ) -> Result<Vec<crate::xrefs::FunctionGraph>, String> {
        let measured = session.shown_measured()?;
        let base = record_image(measured, &serde_json::Value::Null);
        function_images(
            measured,
            additional.iter().filter_map(|id| id.image.as_deref()),
        )?
        .into_iter()
        .map(|name| {
            let exports: Vec<_> = measured["functions"]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(_, record)| record_image(measured, record) == name)
                .filter_map(|(nid, _)| recorded_function(measured, nid))
                .collect();
            let source = match measured_image(measured, &name) {
                Ok(source) => source,
                Err(why) => {
                    return Ok(crate::xrefs::FunctionGraph {
                        unavailable_images: vec![unavailable_image(session, &name, why.clone())],
                        unavailable: exports
                            .into_iter()
                            .chain(
                                additional
                                    .iter()
                                    .filter(|id| id.image.as_deref() == Some(name.as_str()))
                                    .cloned(),
                            )
                            .map(|id| (id, why.clone()))
                            .collect(),
                        ..Default::default()
                    })
                }
            };
            let graph_image = graph_image_key(&source);
            match self.with_opened_of(session, &source, Vec::new(), |opened, _| {
                let mut graph = opened.graph.clone()?;
                graph.image = graph_image.clone();
                graph.export_ids.retain(|(library, nid), _| {
                    library != session.library()
                        || measured["functions"]
                            .get(nid)
                            .is_some_and(|record| record_image(measured, record) == name)
                });
                // Resolve all identities with the same already-opened binary and complete
                // firmware view. Rebuilding image naming for each node is unnecessary.
                for id in &exports {
                    match resolve_identity(
                        measured,
                        &source,
                        name != base,
                        IdentityTarget::Function(&id.function),
                        Some(&opened.image),
                    ) {
                        Ok(resolved) => {
                            if let Some(at) =
                                resolved.start.filter(|at| graph.nodes.contains_key(at))
                            {
                                graph.identities.entry(at).or_default().push(resolved.id);
                            } else {
                                graph.unavailable.push((
                                    resolved.id,
                                    format!(
                                        "image {name} has no measured function start for {}",
                                        id.function
                                    ),
                                ));
                            }
                        }
                        Err(why) => graph.unavailable.push((id.clone(), why)),
                    }
                }
                for &at in graph.nodes.keys().filter(|at| !graph.exports.contains(at)) {
                    let resolved = resolve_identity(
                        measured,
                        &source,
                        name != base,
                        IdentityTarget::Address(at),
                        Some(&opened.image),
                    )?;
                    graph.identities.entry(at).or_default().push(resolved.id);
                }
                Ok(graph)
            }) {
                Ok(graph) => Ok(graph),
                Err(why) => Ok(crate::xrefs::FunctionGraph {
                    image: graph_image,
                    unavailable_images: vec![unavailable_image(session, &name, why.clone())],
                    unavailable: exports.into_iter().map(|id| (id, why.clone())).collect(),
                    ..Default::default()
                }),
            }
        })
        .collect()
    }

    /// Measurement-only public rows survive missing binaries. Report availability separately.
    pub(crate) fn unavailable_images(
        &self,
        session: &Session,
    ) -> Result<Vec<atlas_api::UnavailableImage>, String> {
        let complete = session.shown_measured()?;
        let mut unavailable = Vec::new();
        for name in function_images(complete, std::iter::empty::<&str>())? {
            let read = measured_image(complete, &name)
                .and_then(|image| self.with_opened_of(session, &image, Vec::new(), |_, _| Ok(())));
            if let Err(reason) = read {
                unavailable.push(unavailable_image(session, &name, reason));
            }
        }
        Ok(unavailable)
    }

    /// `f` over the current library's image, opened when first shown, and the names the code calls.
    fn with_image<R>(
        &self,
        session: &Session,
        args: Vec<Option<String>>,
        f: impl FnOnce(&Image, &Naming) -> Result<R, String>,
    ) -> Result<R, String> {
        // ps4-abi decision-29 §7: the image of the firmware selected, each opened once.
        self.with_image_of(session, session.shown_measured()?, args, f)
    }

    /// `f` over the image `measured` was measured from, one of the current library's versions.
    fn with_image_of<R>(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        args: Vec<Option<String>>,
        f: impl FnOnce(&Image, &Naming) -> Result<R, String>,
    ) -> Result<R, String> {
        self.with_opened_of(session, measured, args, |o, naming| f(&o.image, naming))
    }

    /// As [`Self::with_image_of`], with the data objects the image exports beside it.
    fn with_opened_of<R>(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        args: Vec<Option<String>>,
        f: impl FnOnce(&Opened, &Naming) -> Result<R, String>,
    ) -> Result<R, String> {
        #[cfg(test)]
        OPENED_VIEWS.with(|count| count.set(count.get() + 1));
        let view = self.image_view(session, measured)?;
        let measured = view.as_ref();
        let mut images = self.images.borrow_mut();
        let image = self.opened(&mut images, measured)?;
        let mut naming = self.naming(session, measured, args);
        naming.tables = Some(&image.tables);
        f(image, &naming)
    }

    /// The names the code of the image `measured` names is listed with, `measured` its own view.
    fn naming<'a>(
        &'a self,
        session: &Session,
        measured: &serde_json::Value,
        args: Vec<Option<String>>,
    ) -> Naming<'a> {
        // A library nothing measures: ps4libdoc's names for its exports (ps4-abi ABI-136.22).
        let mut names = self.unmeasured_names(measured);
        // This library's own names: what ps4libdoc gives, and over it what names/ writes, which
        // hashes to its NID as surely.
        for own in measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|f| f.0)
        {
            if let Some(k) = session.known_name(own) {
                names.insert(own.clone(), k.name.clone());
            }
        }
        for entry in atlas_choices::entries::Names::functions_of(session.names()) {
            names.insert(entry.nid(), entry.function);
        }
        Naming {
            image: atlas_image::image::Naming {
                names,
                more_names: Some(&self.names),
                // ps4-abi decision-38: a name for an unexported function holds in the image its
                // annotations file is keyed to, and in no other.
                labels: session.labels_of(measured),
            },
            syscalls: &self.syscalls,
            args,
            errno: Some(crate::generator::errno_of),
            tables: None,
        }
    }
}

/// The readings of one image held to its code, listed with one session's names ([`Code::quoted`]).
pub(crate) struct Quoted<'a> {
    code: &'a Code,
    /// The name of the image shown, which a source has to give, or why none is.
    image: Result<Option<String>, String>,
    /// The image's key and its names, or why it does not read.
    read: Result<(String, Naming<'a>), String>,
}

impl Quoted<'_> {
    /// With the names of `functions` too, each by its NID: a caller of another library quotes the
    /// function that it calls by the name names/ gives it.
    pub(crate) fn naming_also(mut self, functions: impl Iterator<Item = String>) -> Self {
        if let Ok((_, naming)) = &mut self.read {
            let names = functions.map(|name| (atlas_shared::nid(&name), name));
            naming.image.names.extend(names);
        }
        self
    }

    pub(crate) fn verdict(
        &self,
        source: &serde_json::Value,
        described: crate::reading::Subject,
        about: crate::reading::ReadingAbout,
    ) -> crate::corpus_source::Verdict {
        use crate::corpus_source::Verdict;
        let image = match &self.image {
            Ok(image) => image.as_deref(),
            Err(why) => return Verdict::Unverified(why.clone()),
        };
        crate::reading::persisted_source(source, image, || {
            let (key, naming) = match &self.read {
                Ok(read) => read,
                Err(why) => return Verdict::Unverified(why.clone()),
            };
            match self.code.images.borrow().get(key).map(|i| &i.opened) {
                Some(Ok(o)) => o
                    .evidence
                    .verify(&o.image, naming, source, described, about),
                Some(Err(why)) => Verdict::Unverified(why.clone()),
                None => Verdict::Unverified(format!("{key} is no longer open")),
            }
        })
    }
}

// ATL-5.8: the token model, the marks and the annotations laid over the C are atlas-decomp's.
pub use atlas_decomp::c::{
    c_text, calls_line, followable, ioctl_comment, mark_words, ram_address, text, CLine, CToken,
    Call, MergedValue, Pseudo, Said, C_HEAD, PERSON_MARK,
};

/// The local `t` of the line `l` is: none for a function passed, a global or a field, whatever a
/// local of its name is, which is all [`CToken::local`] says there.
pub fn local_of(l: &CLine, t: &CToken) -> Option<atlas_choices::annotations::Storage> {
    let other =
        t.passed.is_some_and(|_| l.call_of(t).is_some()) || t.global.is_some() || t.field.is_some();
    t.local.filter(|_| !other)
}

/// The lines of `p` the local kept in `storage` is on, as Show every use marks them.
pub fn uses_of(p: &Pseudo, storage: atlas_choices::annotations::Storage) -> Vec<usize> {
    let on = |l: &CLine| l.tokens.iter().any(|t| local_of(l, t) == Some(storage));
    (0..p.lines.len()).filter(|i| on(&p.lines[*i])).collect()
}

/// A digest of everything decomp is told of an image and the C is read with (ATL-38): the XML, the
/// facts and the annotations given, as Debug spells them, so that nothing they hold is left out.
fn told(written: &BinaryImage, facts: &Facts, given: &atlas_decomp::c::Given) -> u64 {
    use std::hash::Hasher;
    struct Digest(std::collections::hash_map::DefaultHasher);
    impl std::fmt::Write for Digest {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            self.0.write(s.as_bytes());
            Ok(())
        }
    }
    let mut d = Digest(std::collections::hash_map::DefaultHasher::new());
    let _ = std::fmt::Write::write_fmt(&mut d, format_args!("{written:?}{facts:?}{given:?}"));
    d.0.finish()
}

/// The read view and everything its answers depend on: image identity and digest, the
/// session revision, and each imported library's revision. C and facts share this key,
/// including C read on a worker and adopted later.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReadKey {
    image: String,
    revision: u64,
    imports: Vec<(String, Option<u64>)>,
}

/// One library's image as decomp holds it, and the C read from it so far.
struct Open {
    decompiler_image: String,
    /// The image as decomp was given it, for a reader apart from the session (ATL-59.12).
    written: BinaryImage,
    /// What decomp was told ([`told`]): an edit that leaves it keeps the image open and its C
    /// (ATL-38).
    told: u64,
    facts: Facts,
    extern_base: u64,
    c: BTreeMap<u64, Result<Arc<Pseudo>, String>>,
    /// What of annotations/ the image was opened with: a line for the view, the names of the
    /// unexported functions a person gave, and the structures laid over its data, which the C
    /// marks.
    given: atlas_decomp::c::Given,
}

/// decomp, and per library what it was opened for and the image open, or why it could not be.
#[derive(Default)]
struct Reader {
    decompiler: Option<Decompiler>,
    open: BTreeMap<String, (ReadKey, Result<Open, String>)>,
}

/// The live decompiler and its facts, kept out of a pending-name trial. A trial's recovery must
/// not change the guesses or the cached C of the live reader.
pub(crate) struct TrialReader {
    reader: Reader,
    facts: BTreeMap<String, (ReadKey, Arc<Facts>)>,
}

/// Why there is no C when no decompiler was given.
pub const NO_GHIDRA: &str =
    "no decompiler was given: the C is read with Ghidra's decompiler, built \
     by `cargo xtask bootstrap` (decision-25)";

impl Code {
    pub(crate) fn trial_reader(&self) -> TrialReader {
        TrialReader {
            reader: std::mem::take(&mut *self.reader.borrow_mut()),
            facts: self.facts.borrow().clone(),
        }
    }

    pub(crate) fn restore_reader(&self, kept: TrialReader) {
        *self.reader.borrow_mut() = kept.reader;
        *self.facts.borrow_mut() = kept.facts;
    }

    /// Ghidra's decompiler (ps4-abi decision-25), for the C `C` shows. Nothing starts until C is asked for.
    pub fn with_ghidra(mut self, ghidra: Decomp) -> Code {
        self.ghidra = Some(ghidra);
        self
    }

    /// How long decomp may take to start and load an image, or to read one function: a process
    /// that takes longer is killed and the C says why (ps4-abi decision-25, ABI-136.5). The next function
    /// asked for starts another.
    pub fn with_timeout(mut self, timeout: std::time::Duration) -> Code {
        self.timeout = timeout;
        self
    }

    /// Without decomp's print options ([`atlas_decomp::decomp::PRINT_OPTIONS`]): a test's control.
    pub fn without_print_options(mut self) -> Code {
        self.print_options = false;
        self
    }

    /// How many functions decomp was asked for: none unless the person asks for C.
    pub fn decompiled_count(&self) -> usize {
        self.asked.get()
    }

    pub(crate) fn key(
        session: &Session,
        measured: &serde_json::Value,
        imports: &BTreeSet<String>,
    ) -> ReadKey {
        ReadKey {
            image: image_key(measured),
            revision: session.revision(),
            imports: imports
                .iter()
                .map(|l| (l.clone(), session.revision_of(l)))
                .collect(),
        }
    }

    fn is_current(session: &Session, measured: &serde_json::Value, key: &ReadKey) -> bool {
        let imports = key.imports.iter().map(|(l, _)| l.clone()).collect();
        *key == Self::key(session, measured, &imports)
    }

    /// The C of the function at `address` of the current library when it was read already, or why
    /// it could not be; `None` until [`Self::decompile`] reads it. Never runs decomp: a frame draws
    /// this.
    pub fn decompiled(
        &self,
        session: &Session,
        address: u64,
    ) -> Option<Result<Arc<Pseudo>, String>> {
        self.decompiled_of(session, shown(session), address)
    }

    /// As [`Self::decompiled`], in the image `measured` was measured from (ps4-abi decision-29 §7).
    pub fn decompiled_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Option<Result<Arc<Pseudo>, String>> {
        let reader = self.reader.borrow();
        let (key, open) = reader.open.get(&image_key(measured))?;
        if !Self::is_current(session, measured, key) {
            return None;
        }
        match open {
            Err(e) => Some(Err(e.clone())),
            Ok(o) => o.c.get(&address).cloned(),
        }
    }

    /// The C of the function at `address` of the current library, read by decomp when it was not
    /// yet. The image is opened with ps4-abi ABI-80's facts from `names/` and `measured/` of this library
    /// and of those it imports from, again after any of them is edited. Every failure is a message,
    /// kept so that it is not asked for again until something changes.
    pub fn decompile(&self, session: &Session, address: u64) -> Result<Arc<Pseudo>, String> {
        self.decompile_of(session, shown(session), address)
    }

    /// As [`Self::decompile`], in the image `measured` was measured from (ps4-abi decision-29 §7).
    pub fn decompile_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Arc<Pseudo>, String> {
        let view = self.image_view(session, measured)?;
        let measured = view.as_ref();
        if let Some(done) = self.decompiled_of(session, measured, address) {
            return done;
        }
        let library = image_key(measured);
        if self.open_now(session, measured).is_some() {
            // ATL-38: kept open, told nothing new, its C read already is the C now.
            if let Some(done) = self.decompiled_of(session, measured, address) {
                return done;
            }
        }
        // ATL-84: a caller's C kept from an earlier run, decomp told for its image what it is
        // told now, is the C now: nothing is decompiled.
        let kept = self.kept_entry(measured, address);
        if let (Some((told, c)), Some(now)) = (&kept, self.told_now(&library)) {
            if *told == now {
                if let Some((_, Ok(open))) = self.reader.borrow_mut().open.get_mut(&library) {
                    open.c.insert(address, Ok(Arc::clone(c)));
                }
                // Kept again where its file is another now (written again, the same bytes).
                self.keep(measured, address, now, c, true);
                return Ok(Arc::clone(c));
            }
        }
        let shared = self.shared.as_ref().and_then(|shared| {
            let sha256 = measured["image"]["sha256"].as_str()?;
            let told = self.told_now(&library)?;
            Some((shared, (library.clone(), sha256.to_string(), told, address)))
        });
        let read = shared
            .as_ref()
            .and_then(|(shared, key)| shared.read().get(key).cloned());
        let result = match read {
            Some(c) => Ok(c),
            None => self.read(session, measured, address),
        };
        if let (Ok(c), Some((shared, key))) = (&result, shared) {
            shared.read().insert(key, Arc::clone(c));
        }
        if let Some((_, Ok(open))) = self.reader.borrow_mut().open.get_mut(&library) {
            open.c.insert(address, result.clone());
        }
        if let (Ok(c), Some(told)) = (&result, self.told_now(&library)) {
            self.keep(measured, address, told, c, false);
        }
        result
    }

    /// ATL-84: `c`, the C of `address` of the caller image `measured` names, decomp told `told`,
    /// kept across runs and written; where `moved` only, only if its image's file is not the one
    /// it was kept for. Nothing for a library's image.
    fn keep(
        &self,
        measured: &serde_json::Value,
        address: u64,
        told: u64,
        c: &Arc<Pseudo>,
        moved: bool,
    ) {
        let Some(sha256) = Self::kept_image(measured) else {
            return;
        };
        let platform = measured["image"]["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
        let place = self.place(platform, measured["library"].as_str().unwrap_or(""));
        let mut kept = self.kept.borrow_mut();
        if moved && kept.place(sha256, address) == place {
            return;
        }
        kept.put(sha256, address, told, place, Arc::clone(c));
    }

    /// The image open in decomp for what the session says now, opened where it was not; what
    /// decomp is told of it ([`told`]), `None` where it cannot be opened.
    fn open_now(&self, session: &Session, measured: &serde_json::Value) -> Option<u64> {
        let library = image_key(measured);
        let fresh = self
            .reader
            .borrow()
            .open
            .get(&library)
            .is_some_and(|(key, open)| open.is_ok() && Self::is_current(session, measured, key));
        if !fresh {
            self.open_image(session, measured);
        }
        self.told_now(&library)
    }

    /// What decomp is told of the image open for `library` ([`told`]).
    fn told_now(&self, library: &str) -> Option<u64> {
        match self.reader.borrow().open.get(library) {
            Some((_, Ok(open))) => Some(open.told),
            _ => None,
        }
    }

    /// ATL-84: the sha256 of the image `measured` names where its C is kept across runs: an
    /// image of a caller corpus, a title's or Sony's application, which no edit of its own
    /// changes. `None` for a library's.
    fn kept_image(measured: &serde_json::Value) -> Option<&str> {
        if !atlas_measure::module_cache::is_corpus_image(measured) {
            return None;
        }
        measured["image"]["sha256"].as_str()
    }

    fn kept_entry(&self, measured: &serde_json::Value, address: u64) -> Option<(u64, Arc<Pseudo>)> {
        let sha256 = Self::kept_image(measured)?;
        self.kept.borrow().get(sha256, address)
    }

    /// ATL-84: the callers' C kept across runs in `dir` (the app's cache), read now; `None`
    /// keeps nothing. After [`Self::with_ghidra`]: the decompiler's path is in the code digest.
    pub fn with_kept(self, dir: Option<&Path>) -> Code {
        if let Some(dir) = dir {
            let decompiler = self
                .ghidra
                .as_ref()
                .map(|g| g.binary.clone())
                .unwrap_or_default();
            *self.kept.borrow_mut() = crate::commands::kept_c::Kept::load(
                dir,
                &crate::commands::kept_c::digest(&decompiler),
            );
        }
        self
    }

    /// Every failure to read a function's C forgotten, so the next asking reads it again: a review
    /// keeps its sides open while nothing of them changes (atl-107.65).
    pub(crate) fn forget_failures(&self) {
        for (_, open) in self.reader.borrow_mut().open.values_mut() {
            if let Ok(open) = open {
                open.c.retain(|_, c| c.is_ok());
            }
        }
    }

    /// atl-107.65: the C read shared with the other projects given `shared`.
    pub(crate) fn with_shared(mut self, shared: Option<SharedC>) -> Code {
        self.shared = shared;
        self
    }

    /// ATL-84: what reading the callers' C kept found wrong, said once.
    pub fn kept_said(&self) -> Option<String> {
        self.kept.borrow().said().map(str::to_string)
    }

    /// ATL-84: how many callers' C are kept.
    pub fn kept_count(&self) -> usize {
        self.kept.borrow().len()
    }

    /// ATL-84: where the image of the caller corpus `library` names lies in the store, and what
    /// its file is now; `None` for a library's, or a file that cannot be read.
    fn place(&self, platform: &str, library: &str) -> Option<crate::commands::kept_c::Place> {
        let c = atlas_api::CorpusImage::of(library)?;
        let path = atlas_measure::module_cache::corpora_dir(&self.cache, platform)
            .join(&c.corpus)
            .join(&c.image);
        crate::commands::kept_c::Place::of(&path, library, platform)
    }

    /// ATL-84: the C of the function at `address` of the caller image `library` names, as an
    /// earlier run kept it, found by where the image lies and what its file is (its size, when
    /// it was written), so neither the image is read nor anything decompiled or checked: what
    /// the code shows at once. `None` where none is kept.
    pub fn kept_c(&self, session: &Session, library: &str, address: u64) -> Option<Arc<Pseudo>> {
        let place = self.place(&session.selection().platform, library)?;
        self.kept.borrow().get_at(&place, address).map(|(_, c)| c)
    }

    /// ATL-84: whether that kept C is what decomp is told for its image now: the image's facts
    /// are made (and kept for the C asked next); nothing is decompiled. `None` where none is
    /// kept.
    pub fn kept_current(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Option<bool> {
        let Some((told, _)) = self.kept_entry(measured, address) else {
            // Kept for the file at this place, which is another image now: not the C now.
            let library = measured["library"].as_str().unwrap_or("");
            let place = self.place(&session.selection().platform, library)?;
            return self.kept.borrow().get_at(&place, address).map(|_| false);
        };
        Some(self.open_now(session, measured) == Some(told))
    }

    /// What decomp is told of the function `jump` leads to from the image `measured` names, by the
    /// facts it is opened with (ps4-abi ABI-136.23): the one precedence, names/ first, then a wrapper's,
    /// libc's, FreeBSD's page unchecked, the measurement's. `None` where decomp knows no function
    /// there. The facts of the image open in decomp are read; else they are made, and kept until
    /// what they rest on changes. Nothing is decompiled.
    pub fn function_at(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        jump: &Jump,
    ) -> Result<Option<Function>, String> {
        let library = image_key(measured);
        let address = self.with_image_of(session, measured, Vec::new(), |image, _| {
            Ok(ghidra_image::address_of(image, jump))
        })?;
        let Some(address) = address else {
            return Ok(None);
        };
        if let Some((key, Ok(open))) = self.reader.borrow().open.get(&library) {
            if Self::is_current(session, measured, key) {
                return Ok(open.facts.functions.get(&address).cloned());
            }
        }
        let facts = self.facts_of(session, measured)?;
        Ok(facts.functions.get(&address).cloned())
    }

    /// What decomp is told the type it knows as `name` is, in the image `measured` names (ATL-23):
    /// a type of the facts, else a structure of the image's annotations/, else one of decomp's own
    /// types; `None` where nothing describes it. The facts of the image open in decomp are read;
    /// else they are made as [`Self::function_at`] makes them. Nothing is decompiled.
    pub fn described(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        name: &str,
    ) -> Result<Option<ghidra_facts::Described>, String> {
        let library = image_key(measured);
        let of = |facts: &Facts, given: &atlas_decomp::c::Given| {
            facts
                .described
                .get(name)
                .cloned()
                .or_else(|| given.described.iter().find(|d| d.name == name).cloned())
                .or_else(|| ghidra_facts::core(name))
        };
        if let Some((key, Ok(open))) = self.reader.borrow().open.get(&library) {
            if Self::is_current(session, measured, key) {
                return Ok(of(&open.facts, &open.given));
            }
        }
        let facts = self.facts_of(session, measured)?;
        let path = session
            .annotations_path(measured)
            .map(|p| p.display().to_string());
        let given = atlas_decomp::c::given(
            code_annotations(session, measured, &facts.objects),
            path.as_deref(),
            &facts,
        );
        Ok(of(&facts, &given))
    }

    /// The facts decomp would be told of the image `measured` names, made when they were not, and
    /// kept until what they rest on changes.
    fn facts_of(
        &self,
        session: &Session,
        measured: &serde_json::Value,
    ) -> Result<Arc<Facts>, String> {
        let library = image_key(measured);
        let fresh = self
            .facts
            .borrow()
            .get(&library)
            .filter(|(key, _)| Self::is_current(session, measured, key))
            .map(|(_, f)| Arc::clone(f));
        if let Some(f) = fresh {
            return Ok(f);
        }
        let (_, facts, imports) = self.facts_for(session, measured)?;
        let facts = Arc::new(facts);
        let key = Self::key(session, measured, &imports);
        self.facts
            .borrow_mut()
            .insert(library, (key, Arc::clone(&facts)));
        Ok(facts)
    }

    /// Open the current library's image in decomp with the facts, in place of an older opening;
    /// one told what it was told already is kept, with the C read from it, under the key now
    /// (ATL-38: a doc, a save, anything that tells decomp nothing new, reads no C again).
    fn open_image(&self, session: &Session, measured: &serde_json::Value) {
        let library = image_key(measured);
        let prepared = self.facts_for(session, measured);
        let mut reader = self.reader.borrow_mut();
        if let (Ok((written, facts, imports)), Some((key, Ok(open)))) =
            (&prepared, reader.open.get_mut(&library))
        {
            if open.told == told(written, facts, &Self::given(session, measured, facts)) {
                *key = Self::key(session, measured, imports);
                return;
            }
        }
        let entry = match prepared {
            Err(e) => (Self::key(session, measured, &BTreeSet::new()), Err(e)),
            Ok((written, facts, imports)) => {
                let key = Self::key(session, measured, &imports);
                match (&self.ghidra, measured["image"]["sha256"].as_str()) {
                    (None, _) => (key, Err(NO_GHIDRA.into())),
                    (_, None) => (
                        key,
                        Err(format!(
                            "the measurement of {} records no image sha256: no C is read",
                            measured["library"].as_str().unwrap_or("?")
                        )),
                    ),
                    (Some(ghidra), Some(_)) => {
                        let timeout = self.timeout;
                        let print_options = self.print_options;
                        let decompiler = reader.decompiler.get_or_insert_with(|| {
                            let mut d = Decompiler::new(ghidra.clone());
                            d.set_timeout(timeout);
                            d.set_print_options(print_options);
                            d
                        });
                        // A label changes the XML and not always the commands: start afresh.
                        decompiler.close(&library);
                        let extern_base = written.extern_base;
                        let a = Self::given(session, measured, &facts);
                        let told = told(&written, &facts, &a);
                        // ps4-abi ABI-131: decomp recovers the parameters of each callee we give no prototype.
                        decompiler.open_annotated(
                            &library,
                            written.clone(),
                            facts.commands.clone(),
                            facts.recoverable.clone(),
                            a.decomp.clone(),
                        );
                        let images = self.images.borrow();
                        if let Some(Ok(opened)) = images.get(&library).map(|i| &i.opened) {
                            decompiler.set_tables(&library, Arc::clone(&opened.tables));
                        }
                        let open = Open {
                            decompiler_image: library.clone(),
                            written,
                            told,
                            facts,
                            extern_base,
                            c: BTreeMap::new(),
                            given: a,
                        };
                        (key, Ok(open))
                    }
                }
            }
        };
        reader.open.insert(library, entry);
    }

    /// What of the image's annotations decomp is given and the C marks, with the facts' notes.
    fn given(
        session: &Session,
        measured: &serde_json::Value,
        facts: &Facts,
    ) -> atlas_decomp::c::Given {
        let path = session
            .annotations_path(measured)
            .map(|p| p.display().to_string());
        let mut a = atlas_decomp::c::given(
            code_annotations(session, measured, &facts.objects),
            path.as_deref(),
            facts,
        );
        a.notes.extend(facts.object_notes.iter().cloned());
        a
    }

    /// The image as decomp's XML, the facts, and the other libraries it imports from.
    fn facts_for(
        &self,
        session: &Session,
        measured: &serde_json::Value,
    ) -> Result<(BinaryImage, Facts, BTreeSet<String>), String> {
        let view = self.image_view(session, measured)?;
        let measured = view.as_ref();
        let ghidra = self.ghidra.as_ref().ok_or(NO_GHIDRA)?;
        if !ghidra.binary.is_file() {
            return Err(format!(
                "no {}: run `cargo xtask bootstrap` to build Ghidra's decompiler (decision-25)",
                ghidra.binary.display()
            ));
        }
        self.with_opened_of(session, measured, Vec::new(), |opened, naming| {
            let image = &opened.image;
            let mut written = ghidra_image::binary_image(image, naming);
            // The image's own library: the current one, or one nothing measures (ps4-abi ABI-136.22),
            // whose names/ holds nothing.
            let own = measured["library"].as_str().unwrap_or("");
            let imports: BTreeSet<String> = ghidra_image::imported_libraries(image)
                .into_iter()
                .filter(|l| l != own)
                .collect();
            let names = if atlas_measure::module_cache::is_unmeasured(measured) {
                serde_json::Map::new()
            } else {
                session.names().clone()
            };
            let mut parts = vec![(measured.clone(), names)];
            let firmware = measured["image"]["firmware"]
                .as_str()
                .unwrap_or(&session.selection().firmware);
            parts.extend(
                imports
                    .iter()
                    .filter_map(|l| session.library_parts_at(l, firmware)),
            );
            let libraries: Vec<Library> = parts
                .iter()
                .map(|(measured, names)| Library { measured, names })
                .collect();
            // atl-107.56: before anything is told by name.
            ghidra_facts::distinct_names(image, naming, &libraries, &mut written);
            // ps4-abi ABI-159: libc's declaration of each function linked by libc whose page agrees.
            let types = session.header_types();
            let report = crate::generator::LibcReport {
                pages: session.freebsd_pages(),
            };
            let families = session.tools().families();
            let libc = ghidra_facts::Libc {
                pages: Some(&report),
                types: match types {
                    Some(t) => t,
                    None => &ghidra_facts::NoHeaders,
                },
                families: &families,
            };
            // ATL-39: a person's prototype of each unexported function, this image's only.
            let annotations = session
                .annotations_for(measured)
                .and_then(Result::ok)
                .unwrap_or_default();
            let mut facts = ghidra_facts::facts_annotated(
                image,
                naming,
                &libraries,
                &written,
                &crate::generator::Generated,
                &libc,
                &annotations,
            );
            // ATL-16: the data objects it exports and imports, named by their NIDs.
            let objects = data_objects(session, opened, naming, &written, &parts, &self.ps5rs);
            for o in objects.iter().filter(|o| o.imported) {
                written.data_imports.insert(o.address, o.name.clone());
            }
            let person = match code_annotations(session, measured, &objects) {
                Some(Ok(a)) => a.globals,
                _ => Vec::new(),
            };
            let (commands, notes) = atlas_decomp::objects::commands(&objects, &person, &facts);
            // Before any function is loaded: mapped after them, decomp printed the datum by its
            // address still (ATL-16's trace).
            facts.commands.splice(0..0, commands);
            facts.object_notes = notes;
            facts.objects = objects;
            // ATL-90: Sony's error codes of the store, shown by name in the C.
            facts.errors = Some(self.error_codes(session, measured));
            Ok((written, facts, imports))
        })
    }

    /// The address of an exported data object by its NID.
    pub fn exported_object_address(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        nid: &str,
    ) -> Result<Option<u64>, String> {
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            Ok(opened
                .objects
                .iter()
                .find(|o| o.nids.iter().any(|n| n == nid))
                .map(|o| o.address))
        })
    }

    /// The data object of the image `measured` names at `address` (an export's, or an import's
    /// synthetic address in decomp's image), as decomp is told of it (ATL-16); `None` where there
    /// is none. Nothing is decompiled.
    pub fn object_at(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Option<atlas_decomp::objects::Object>, String> {
        let library = image_key(measured);
        if let Some((key, Ok(open))) = self.reader.borrow().open.get(&library) {
            if Self::is_current(session, measured, key) {
                return Ok(open
                    .facts
                    .objects
                    .iter()
                    .find(|o| o.address == address)
                    .cloned());
            }
        }
        let (_, facts, _) = self.facts_for(session, measured)?;
        Ok(facts.objects.into_iter().find(|o| o.address == address))
    }

    /// decomp's C of `address`, each of its names and types told what it rests on.
    fn read(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Result<Arc<Pseudo>, String> {
        let library = image_key(measured);
        let (decompiler_image, extern_base) = match self.reader.borrow().open.get(&library) {
            Some((_, Ok(o))) => (o.decompiler_image.clone(), o.extern_base),
            Some((_, Err(e))) => return Err(e.clone()),
            None => return Err("the image is not open".into()),
        };
        self.asked.set(self.asked.get() + 1);
        let decompiled = {
            let mut reader = self.reader.borrow_mut();
            let decompiler = reader.decompiler.as_mut().ok_or(NO_GHIDRA)?;
            decompiler
                .decompile(&decompiler_image, address)
                .map_err(|e| e.to_string())?
        };
        let reader = self.reader.borrow();
        let Some((_, Ok(open))) = reader.open.get(&library) else {
            return Err("the image is not open".into());
        };
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            Ok(Arc::new(shaped(
                &decompiled,
                &open.facts,
                measured,
                &open.given,
                opened,
                extern_base,
                address,
            )))
        })
    }

    /// ATL-59.12: what reads the C of the image `measured` names apart from the session, on a
    /// thread of its own: decomp told what it is told here, now, and the C read already. The
    /// image is opened in decomp first where it is not open for what the session says now.
    pub fn apart(&self, session: &Session, measured: &serde_json::Value) -> Result<Apart, String> {
        let library = image_key(measured);
        let fresh = self
            .reader
            .borrow()
            .open
            .get(&library)
            .is_some_and(|(key, open)| open.is_ok() && Self::is_current(session, measured, key));
        if !fresh {
            self.open_image(session, measured);
        }
        let ghidra = self.ghidra.clone().ok_or(NO_GHIDRA)?;
        let starts = self.with_image_of(session, measured, Vec::new(), |image, _| {
            let mut out: Vec<(u64, Vec<String>)> = image
                .exports()
                .iter()
                .map(|(a, nids)| (*a, nids.clone()))
                .chain(image.unexported_starts().map(|a| (a, Vec::new())))
                .collect();
            out.sort_by_key(|(a, _)| *a);
            Ok(out)
        })?;
        let reader = self.reader.borrow();
        let (key, open) = reader.open.get(&library).ok_or("the image is not open")?;
        let open = open.as_ref().map_err(Clone::clone)?;
        Ok(Apart {
            ghidra,
            timeout: self.timeout,
            print_options: self.print_options,
            cache: self.cache.clone(),
            home: self.home.clone(),
            measured: measured.clone(),
            decompiler_image: open.decompiler_image.clone(),
            written: open.written.clone(),
            facts: open.facts.clone(),
            given: open.given.clone(),
            extern_base: open.extern_base,
            key: key.clone(),
            starts,
            read: open
                .c
                .iter()
                .filter_map(|(a, c)| c.as_ref().ok().map(|c| (*a, c.clone())))
                .collect(),
        })
    }

    /// ATL-59.12: the C an [`Apart`] read taken into what the session keeps, where what decomp
    /// is told is still what it was told then (`key`, [`Apart::key`]); else nothing is kept,
    /// and how many were kept.
    pub fn adopt(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        key: &ReadKey,
        read: BTreeMap<u64, Arc<Pseudo>>,
    ) -> usize {
        let library = image_key(measured);
        if !Self::is_current(session, measured, key) {
            return 0;
        }
        let mut reader = self.reader.borrow_mut();
        let Some((k, Ok(open))) = reader.open.get_mut(&library) else {
            return 0;
        };
        if k != key {
            return 0;
        }
        let mut kept = 0;
        for (a, c) in read {
            if let std::collections::btree_map::Entry::Vacant(e) = open.c.entry(a) {
                e.insert(Ok(c));
                kept += 1;
            }
        }
        kept
    }
}

/// decomp's answer for `address` as the C shows it: each name and type told what it rests on, an
/// address taken named, a person's split, the stack protector folded, what a global points at.
/// The one shaping of the C: the session's reader and an [`Apart`] one both shape it here.
fn shaped(
    decompiled: &atlas_decomp::decomp::Decompiled,
    facts: &Facts,
    measured: &serde_json::Value,
    given: &atlas_decomp::c::Given,
    opened: &Opened,
    extern_base: u64,
    address: u64,
) -> Pseudo {
    let image = &opened.image;
    let mut p = atlas_decomp::c::c_of(decompiled, facts, measured, given, |at| {
        ghidra_image::destination(image, extern_base, at)
    });
    let effects = atlas_decomp::effects::of(image, address).ok();
    // ATL-48: an address printed as a number, taken by the line's instructions, is the global or
    // the function there.
    if let Some(effects) = &effects {
        atlas_decomp::addresses::mark(&mut p, image, effects, facts, |at| {
            ghidra_image::destination(image, extern_base, at)
        });
    }
    // ATL-45: a person's split as the C shows it: shared names once, a slot's ranges, and a value
    // decomp keeps in no register, each by the display.
    atlas_decomp::split::show(&mut p, effects.as_ref(), facts, given);
    // ATL-24: the stack protector, by its pattern in the instructions, folded in the C.
    let guard = compiler::Guard::of(image, &opened.objects);
    if let Some(sp) = compiler::stack_protector(image, address, &guard) {
        p.folds.extend(compiler::fold(&p, &sp));
    }
    // ATL-28: what a global nothing writes points at, beside it.
    atlas_decomp::cells::show(&mut p, image, measured, facts);
    p
}

/// ATL-59.12: the C of one image read apart from the session (a library searched whole, on a
/// thread of its own): what decomp is told there, the C the session had read already, and the
/// image opened again from the module cache for its own decomp.
pub struct Apart {
    ghidra: Decomp,
    timeout: std::time::Duration,
    print_options: bool,
    cache: PathBuf,
    home: Option<PathBuf>,
    measured: serde_json::Value,
    decompiler_image: String,
    written: BinaryImage,
    facts: Facts,
    given: atlas_decomp::c::Given,
    extern_base: u64,
    /// What decomp was told rests on, at the time: [`Code::adopt`] keeps the C read only where it
    /// still does.
    pub key: ReadKey,
    /// The function starts of its image: each export with its NIDs, and each start `.eh_frame`
    /// lists that is no export (no NID), in address order.
    pub starts: Vec<(u64, Vec<String>)>,
    /// The C the session had read already, by address.
    pub read: BTreeMap<u64, Arc<Pseudo>>,
}

/// An [`Apart`] opened: its image and its own decomp.
pub struct ApartReader {
    apart: Apart,
    opened: Opened,
    decompiler: Decompiler,
}

impl Apart {
    /// Its image opened and decomp started on it; nothing is read until asked.
    pub fn open(self) -> Result<ApartReader, String> {
        let opened = open_from(&self.cache, self.home.as_deref(), &self.measured)?;
        let mut decompiler = Decompiler::new(self.ghidra.clone());
        decompiler.set_timeout(self.timeout);
        decompiler.set_print_options(self.print_options);
        decompiler.open_annotated(
            &self.decompiler_image,
            self.written.clone(),
            self.facts.commands.clone(),
            self.facts.recoverable.clone(),
            self.given.decomp.clone(),
        );
        decompiler.set_tables(&self.decompiler_image, Arc::clone(&opened.tables));
        Ok(ApartReader {
            apart: self,
            opened,
            decompiler,
        })
    }
}

impl ApartReader {
    /// The C of the function at `address`: the session's where it had read it, else read now and
    /// shaped as the session shapes it ([`shaped`]); whether it was read now.
    pub fn c(&mut self, address: u64) -> Result<(Arc<Pseudo>, bool), String> {
        if let Some(c) = self.apart.read.get(&address) {
            return Ok((c.clone(), false));
        }
        let a = &self.apart;
        let decompiled = self
            .decompiler
            .decompile(&a.decompiler_image, address)
            .map_err(|e| e.to_string())?;
        Ok((
            Arc::new(shaped(
                &decompiled,
                &a.facts,
                &a.measured,
                &a.given,
                &self.opened,
                a.extern_base,
                address,
            )),
            true,
        ))
    }
}

impl Code {
    /// The split panel of the local at `storage` of the function at `address` of the image
    /// `measured` names (ATL-45): its definitions and uses, or its ranges, from the instructions,
    /// the C read first. Refused where the C prints no use of it.
    pub fn split_panel(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
        storage: atlas_choices::annotations::Storage,
    ) -> Result<atlas_decomp::split::Panel, String> {
        let p = self.decompile_of(session, measured, address)?;
        let (line, token) = p
            .lines
            .iter()
            .enumerate()
            .find_map(|(i, l)| {
                l.tokens
                    .iter()
                    .position(|t| t.local == Some(storage) && t.address.is_some())
                    .map(|j| (i, j))
            })
            .ok_or_else(|| format!("the C prints no use of the local at {storage}"))?;
        let reader = self.reader.borrow();
        let Some((_, Ok(open))) = reader.open.get(&image_key(measured)) else {
            return Err("the image is not open".into());
        };
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            let e = atlas_decomp::effects::of(&opened.image, address)?;
            atlas_decomp::split::panel(&p, &e, &open.facts, &open.given.globals, line, token)
        })
    }

    /// Where the image `measured` names keeps the stack protector's guard, by its NID (ATL-24);
    /// none where the image cannot be read.
    pub fn guard(&self, session: &Session, measured: &serde_json::Value) -> compiler::Guard {
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            Ok(compiler::Guard::of(&opened.image, &opened.objects))
        })
        .unwrap_or_default()
    }

    /// The stack protector of the function starting at `address` of the image `measured` names,
    /// by its pattern in the instructions (ATL-24); `None` where it has none, or the image cannot
    /// be read. Nothing is decompiled.
    pub fn stack_protector(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        address: u64,
    ) -> Option<compiler::StackProtector> {
        self.with_opened_of(session, measured, Vec::new(), |opened, _| {
            let guard = compiler::Guard::of(&opened.image, &opened.objects);
            Ok(compiler::stack_protector(&opened.image, address, &guard))
        })
        .ok()
        .flatten()
    }

    /// `f` over the image `measured` names and the names its code calls, for what its
    /// instructions alone say (ATL-29, ATL-30: [`atlas_decomp::effects`]). Nothing is decompiled.
    /// ATL-59.11: how many direct calls and jumps of the image `measured` names reach the
    /// function starting at `start`, an export or not; `None` where the image lists no function
    /// starting there.
    pub fn direct_callers(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        start: u64,
    ) -> Option<usize> {
        self.with_opened_of(session, measured, Vec::new(), |o, _| {
            Ok(o.direct_callers.get(&start).copied())
        })
        .ok()
        .flatten()
    }

    /// Call-site reads of an explicit image use its own instructions, never the base NID index.
    pub(crate) fn image_call_sites(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        function: &atlas_api::FunctionId,
        start: u64,
    ) -> Result<atlas_api::CallSites, String> {
        self.with_opened_of(session, measured, Vec::new(), |o, naming| {
            use atlas_api::{CallSite, NotReached, SiteGroup, SiteKind, SiteRecord, SiteSource};
            use atlas_image::callsites::Class;
            let sites = o
                .evidence
                .sites_to(start)
                .map(|site| {
                    let caller = site.function.map(|(at, _)| {
                        let nid = o.image.exports().get(&at).and_then(|n| n.first());
                        let name = nid.and_then(|nid| naming.image.name(nid));
                        let name = crate::xrefs::caller_name(
                            name.as_deref(),
                            nid.map(String::as_str),
                            &naming.image.labels,
                            at,
                        );
                        (name, at)
                    });
                    CallSite {
                        image: record_image(measured, &serde_json::Value::Null).into(),
                        library: Some((function.library.clone(), true)),
                        title: None,
                        caller,
                        caller_nid: site
                            .function
                            .and_then(|(at, _)| o.image.exports().get(&at))
                            .and_then(|n| n.first())
                            .cloned(),
                        at: site.at,
                        kind: match site.class {
                            Class::Call => SiteKind::Call,
                            Class::Tail => SiteKind::Tail,
                            Class::Indirect => SiteKind::Indirect,
                            Class::Ref => SiteKind::Reference,
                        },
                        record: SiteRecord::NotReached(NotReached::NotMeasured),
                        // Caller-site navigation has no retained caller identity in this query.
                        opens: None,
                    }
                })
                .collect();
            Ok(atlas_api::CallSites {
                function: function.clone(),
                groups: vec![SiteGroup {
                    source: SiteSource::Own,
                    name: None,
                    sites,
                    not_run: Vec::new(),
                }],
                problems: Vec::new(),
            })
        })
    }

    /// The global's range, separating loaded pointers from the data laid in place (ATL-92).
    /// A person's existing instance or variable is kept; the instruction evidence is still read.
    pub fn global_proposal(
        &self,
        session: &Session,
        address: u64,
    ) -> Result<crate::globals::Proposal, String> {
        self.global_proposal_if_accessed(session, address)?
            .ok_or_else(|| crate::globals::no_proposal(address).0)
    }

    pub(crate) fn global_proposal_if_accessed(
        &self,
        session: &Session,
        address: u64,
    ) -> Result<Option<crate::globals::Proposal>, String> {
        let Some(mut p) = session
            .global_proposal_if_accessed(address)
            .map_err(|r| r.0)?
        else {
            return Ok(None);
        };
        let accesses = self.pointer_accesses(session)?;
        p.pointer = accesses
            .iter()
            .filter(|a| a.global == address)
            .cloned()
            .collect();
        if p.instance.is_some() || p.scalar.is_some() {
            return Ok(Some(p));
        }
        if !p.pointer.is_empty() {
            p.start = address;
            p.size = 8;
            p.offset = 0;
            p.width = 8;
            p.candidate = None;
            p.from =
                "the loaded value is accessed: a pointer to a structure, at its own address".into();
        } else if let Some((mut start, mut end)) = p.candidate {
            let original = (start, end);
            // A neighbouring pointer is a separate variable, never part of this candidate.
            for a in &accesses {
                if (start..address).contains(&a.global) {
                    start = start.max(a.global.saturating_add(8));
                } else if a.global > address && a.global < end {
                    end = a.global;
                }
            }
            if (start, end) == original {
                return Ok(Some(p));
            }
            let own = session.accesses_in(session.shown_measured()?, start, end);
            let addresses: BTreeSet<_> = own.iter().map(|a| a.address).collect();
            if addresses.len() > 1 {
                p.start = start;
                p.size = end - start;
                p.offset = address - start;
                p.candidate = Some((start, end));
                p.from = format!(
                    "the candidate range [{start:#x}, {end:#x}) of accesses to the data itself, \
                     excluding neighbouring pointers: a proposal, never a structure"
                );
            } else {
                p.start = address;
                p.size = p.width;
                p.offset = 0;
                p.candidate = None;
                p.from = "the address alone: neighbouring pointers are separate variables".into();
            }
        }
        p.accesses = session.accesses_in(
            session.shown_measured()?,
            p.start,
            p.start.saturating_add(p.size),
        );
        Ok(Some(p))
    }

    /// Runtime walk over the measured global cross-references, shared with field proposals.
    pub fn pointer_accesses(
        &self,
        session: &Session,
    ) -> Result<Vec<crate::pointer_access::Access>, String> {
        let view = self.image_view(session, session.shown_measured()?)?;
        let measured = view.as_ref();
        if !measured["globals"].is_object() {
            return Err(
                "This image has no measured global cross-references; regenerate its globals."
                    .into(),
            );
        }
        let key = Self::key(session, measured, &BTreeSet::new());
        if let Some(found) = self.pointer_accesses.borrow().get(&key) {
            return Ok(found.clone());
        }
        let mut functions = std::collections::BTreeMap::<u64, Vec<(u64, u64)>>::new();
        for a in session.accesses_in(measured, 0, u64::MAX) {
            if a.width == Some(8) && a.access == "read" {
                functions
                    .entry(a.function)
                    .or_default()
                    .push((a.at, a.address));
            }
        }
        let found = if functions.is_empty() {
            Vec::new()
        } else {
            self.with_opened_of(session, measured, Vec::new(), |opened, _| {
                let mut found = Vec::new();
                for (function, loads) in functions {
                    let (start, end) = opened.bounds(function).ok_or_else(|| {
                        format!("No function bounds for global loads in {function:#x}")
                    })?;
                    found.extend(crate::pointer_access::walk(
                        &opened.image.bytes_from(start)?,
                        start,
                        end,
                        &loads,
                    )?);
                }
                Ok(found)
            })?
        };
        self.pointer_accesses
            .borrow_mut()
            .insert(key, found.clone());
        Ok(found)
    }

    pub fn instructions<R>(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        f: impl FnOnce(&Image, &Naming) -> Result<R, String>,
    ) -> Result<R, String> {
        self.with_image_of(session, measured, Vec::new(), f)
    }

    /// As [`Self::instructions`], with [`Self::direct_callers`] of every function start.
    pub(crate) fn instructions_and_callers<R>(
        &self,
        session: &Session,
        measured: &serde_json::Value,
        f: impl FnOnce(&Image, &Naming, &BTreeMap<u64, usize>) -> Result<R, String>,
    ) -> Result<R, String> {
        self.with_opened_of(session, measured, Vec::new(), |o, naming| {
            f(&o.image, naming, &o.direct_callers)
        })
    }
}

use atlas_decomp::compiler;

// An exported pointer's name stays in names/, while its pointed-to type is this image's.
// Map it after those types, through the same path as annotated pointer variables.
fn code_annotations(
    session: &Session,
    measured: &serde_json::Value,
    objects: &[atlas_decomp::objects::Object],
) -> Option<Result<atlas_choices::annotations::Annotations, String>> {
    session.annotations_for(measured).map(|a| {
        a.map(|mut a| {
            for o in objects.iter().filter(|o| !o.imported) {
                let Some(ty) =
                    o.ty.as_deref()
                        .filter(|t| atlas_shared::types::is_pointer(t))
                else {
                    continue;
                };
                let Some(held) = atlas_api::pointed_structure(ty) else {
                    continue;
                };
                if !a.structures.iter().any(|s| s.name == held)
                    || a.globals.iter().any(|g| {
                        g.at < o.address.saturating_add(8)
                            && o.address < g.at.saturating_add(g.size)
                    })
                {
                    continue;
                }
                a.globals.push(atlas_choices::annotations::Global::scalar(
                    &o.name,
                    o.address,
                    8,
                    Some(ty.to_string()),
                ));
            }
            a
        })
    })
}

/// The data objects of `opened` decomp is told of (ATL-16), each named by its NID: an export of the
/// image by a person's name in this library's names/, else ps4libdoc's, else its NID; an import
/// that only data words refer to (what decomp reads through a GOT slot) by a person's name in this
/// library's names/ for the exporting library, else in that library's own names/, else
/// ps4libdoc's, else its NID. `parts` are the names files of this library and those it imports
/// from, as decomp's facts read them; `ps5rs` the NIDs ps5rs names, where ps4libdoc does not.
fn data_objects(
    session: &Session,
    opened: &Opened,
    naming: &Naming,
    written: &BinaryImage,
    parts: &[(
        serde_json::Value,
        serde_json::Map<String, serde_json::Value>,
    )],
    ps5rs: &BTreeSet<String>,
) -> Vec<atlas_decomp::objects::Object> {
    use atlas_decomp::objects::{identifier, NameFrom, Object};
    let own = parts.first().map(|(_, n)| n);
    let own_lib = parts
        .first()
        .and_then(|(m, _)| m["library"].as_str())
        .unwrap_or("")
        .to_string();
    let person = |names: Option<&serde_json::Map<String, serde_json::Value>>,
                  nid: &str,
                  library: Option<&str>| {
        names.and_then(|n| {
            atlas_choices::entries::Names::objects_of(n)
                .into_iter()
                .find(|o| o.nid == nid && o.library.as_deref() == library)
        })
    };
    let list = |nid: &str| {
        NameFrom::Known(if ps5rs.contains(nid) {
            atlas_external::ps5rs::NAME
        } else {
            atlas_external::ps4libdoc::NAME
        })
    };
    let known = |nid: &str| {
        naming
            .image
            .name(nid)
            .or_else(|| session.known_name(nid).map(|k| k.name.clone()))
    };
    let mut out = Vec::new();
    for e in &opened.objects {
        let mine = e.nids.iter().find_map(|n| Some((n, person(own, n, None)?)));
        let (nid, name, ty, from) = match mine {
            Some((n, o)) => (
                n.clone(),
                o.name,
                o.ty,
                NameFrom::Names(format!("names/{own_lib}.yaml")),
            ),
            None => match e.nids.iter().find_map(|n| Some((n, known(n)?))) {
                Some((n, k)) => (n.clone(), k, None, list(n)),
                None => {
                    let n = e.nids.first().cloned().unwrap_or_default();
                    (n.clone(), n, None, NameFrom::Nid)
                }
            },
        };
        out.push(Object {
            address: e.address,
            size: Some(e.size).filter(|s| *s > 0),
            nid,
            imported: false,
            imported_from: None,
            words: Vec::new(),
            name: identifier(&name),
            ty,
            from,
        });
    }
    for (i, import) in opened.image.imports().iter().enumerate() {
        if !import.slots.is_empty() || import.data.is_empty() {
            continue;
        }
        let at = written.extern_base + 8 * i as u64;
        let library = import.library.clone();
        let theirs = parts
            .iter()
            .skip(1)
            .find(|(m, _)| m["library"].as_str() == library.as_deref())
            .map(|(_, n)| n);
        let chosen = person(own, &import.nid, library.as_deref())
            .map(|o| (o, format!("names/{own_lib}.yaml")))
            .or_else(|| {
                let l = library.as_deref()?;
                person(theirs, &import.nid, None).map(|o| (o, format!("names/{l}.yaml")))
            });
        let (name, ty, from) = match chosen {
            Some((o, path)) => (o.name, o.ty, NameFrom::Names(path)),
            None => match known(&import.nid) {
                Some(k) => (k, None, list(&import.nid)),
                None => (import.nid.clone(), None, NameFrom::Nid),
            },
        };
        out.push(Object {
            address: at,
            size: None,
            nid: import.nid.clone(),
            imported: true,
            imported_from: library,
            words: import.data.clone(),
            name: identifier(&name),
            ty,
            from,
        });
    }
    out
}

/// Which read view an image belongs to. Identical bytes at different image identities may
/// have different measurements and annotations. Use the same image id as `measured_image`,
/// together with its library, platform, firmware and digest; never the digest alone.
pub fn image_key(measured: &serde_json::Value) -> String {
    format!(
        "{:?}",
        (
            measured["library"].as_str().unwrap_or(""),
            measured["image"]["platform"].as_str().unwrap_or(""),
            measured["image"]["firmware"].as_str().unwrap_or(""),
            record_image(measured, &serde_json::Value::Null),
            measured["image"]["source_path"].as_str().unwrap_or(""),
            measured["image"]["sha256"].as_str().unwrap_or("")
        )
    )
}

/// A graph vertex belongs to a physical image within its platform and firmware. Libraries
/// sharing that image share vertices; identical bytes at different paths do not.
pub(crate) fn graph_image_key(measured: &serde_json::Value) -> String {
    format!(
        "{:?}",
        (
            record_image(measured, &serde_json::Value::Null),
            &measured["image"]["source_path"],
            &measured["image"]["sha256"]
        )
    )
}

/// Evidence accepts the historical SDK image stem and its .sprx filename as one identity.
/// Keep alternate suffixes intact: libTiny and libTiny_sys remain distinct images.
pub(crate) fn canonical_image(image: &str) -> &str {
    image.strip_suffix(".sprx").unwrap_or(image)
}

/// The measurement of the image the code panel shows: the selected firmware's, else the declared
/// one's.
fn shown(session: &Session) -> &serde_json::Value {
    session.shown_measured().unwrap_or(session.measured())
}

/// The record's image, falling back to the base only when no alternate is recorded.
pub(crate) fn record_image<'a>(
    measured: &'a serde_json::Value,
    record: &'a serde_json::Value,
) -> &'a str {
    record["only_in"].as_str().unwrap_or_else(|| {
        measured["image"]["source_path"]
            .as_str()
            .and_then(|p| std::path::Path::new(p).file_name())
            .and_then(|p| p.to_str())
            .unwrap_or_default()
    })
}

/// The recorded identity of a public row in this complete firmware measurement.
/// Listing a measurement needs no binary; opening resolves its address through `resolve_identity`.
pub(crate) fn recorded_function(
    measured: &serde_json::Value,
    nid: &str,
) -> Option<atlas_api::FunctionId> {
    let record = measured["functions"].get(nid)?;
    let name = record_image(measured, record);
    Some(atlas_api::FunctionId {
        library: measured["library"].as_str().unwrap_or_default().into(),
        function: nid.into(),
        image: (name != record_image(measured, &serde_json::Value::Null)).then(|| name.into()),
    })
}

pub(crate) fn unavailable_image(
    session: &Session,
    image: &str,
    reason: String,
) -> atlas_api::UnavailableImage {
    let selection = session.selection();
    atlas_api::UnavailableImage {
        library: session.library().into(),
        platform: selection.platform.clone(),
        firmware: selection.firmware.clone(),
        image: image.into(),
        reason,
    }
}

/// The library's own images, read from typed owners, plus explicit queue identities.
/// Caller evidence can name foreign images; it never makes them owners of this library.
pub(crate) fn function_images(
    measured: &serde_json::Value,
    additional: impl IntoIterator<Item = impl AsRef<str>>,
) -> Result<BTreeSet<String>, String> {
    use atlas_format::measured::Measured;
    use serde::Deserialize;

    let measured = Measured::deserialize(measured).map_err(|why| why.to_string())?;
    let base = measured
        .image
        .source_path
        .as_deref()
        .and_then(|path| std::path::Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    let mut images = BTreeSet::from([base]);
    images.extend(
        measured
            .other_images
            .into_iter()
            .flatten()
            .map(|(name, _)| name),
    );
    images.extend(
        measured
            .functions
            .into_values()
            .filter_map(|record| record.only_in),
    );
    images.extend(
        measured
            .structures
            .into_values()
            .filter_map(|record| record.only_in),
    );
    images.extend(additional.into_iter().map(|name| name.as_ref().to_string()));
    Ok(images)
}

/// The image owning unqualified measurements. ABI-154 records that the library was
/// ingested wholly from another image; its base identity is only a header identity.
pub(crate) fn measurement_image(measured: &serde_json::Value) -> &str {
    measured["other_images"]
        .as_object()
        .into_iter()
        .flatten()
        .find(|(_, provenance)| provenance["task"] == "ABI-154")
        .map(|(name, _)| name.as_str())
        .unwrap_or_else(|| record_image(measured, &serde_json::Value::Null))
}

/// A record's explicit owner (including kernel's image provenance), otherwise the
/// image the document was measured from. Comparison metadata is not a measurement.
pub(crate) fn measurement_owner<'a>(record: &'a serde_json::Value, default: &'a str) -> &'a str {
    record["only_in"]
        .as_str()
        .or_else(|| record["image"].as_str())
        .unwrap_or(default)
}

/// A lookup uses either the public NID or an exact internal/export start.
pub(crate) enum IdentityTarget<'a> {
    Function(&'a str),
    Address(u64),
}

pub(crate) struct FunctionIdentity {
    pub id: atlas_api::FunctionId,
    pub start: Option<u64>,
    pub end: Option<u64>,
}

/// The one address/NID identity resolver. `complete` is the unfiltered library measurement;
/// `image` is its selected image view. Alternate addresses come from that binary, never the
/// base record's address. Measurement facts remain filtered separately from export identity.
pub(crate) fn resolve_identity(
    complete: &serde_json::Value,
    image: &serde_json::Value,
    explicit: bool,
    target: IdentityTarget<'_>,
    binary: Option<&Image>,
) -> Result<FunctionIdentity, String> {
    use atlas_format::conventions::address;
    let name = record_image(image, &serde_json::Value::Null);
    let library = complete["library"].as_str().unwrap_or_default();
    let missing = |function: &str| {
        if explicit {
            format!("{library} measures no function {function} in image {name}")
        } else {
            format!("{library} measures no function {function}")
        }
    };
    let resolved = |function: String, start, end| FunctionIdentity {
        id: atlas_api::FunctionId {
            library: complete["library"].as_str().unwrap_or_default().into(),
            image: explicit.then(|| name.to_string()),
            function,
        },
        start,
        end,
    };
    let exports = complete["functions"].as_object().ok_or("no functions")?;
    let measured_at = |nid: &str| {
        let record = &image["functions"][nid];
        (record_image(image, record) == name)
            .then(|| record["address"].as_str().and_then(address))
            .flatten()
    };
    let (function, start) = match target {
        IdentityTarget::Function(function) if !function.starts_with("fn_") => {
            if !exports.contains_key(function) {
                return Err(missing(function));
            }
            let start = if explicit {
                Some(
                    binary
                        .and_then(|b| b.export_address(function))
                        .ok_or_else(|| {
                            format!("{library} image {name} has no export {function}")
                        })?,
                )
            } else {
                let record = &image["functions"][function];
                if !record.is_object() || record_image(image, record) != name {
                    return Err(missing(function));
                }
                // Public forms can name a measured export before its address is established.
                measured_at(function)
            };
            return Ok(resolved(function.into(), start, None));
        }
        IdentityTarget::Function(function) => {
            let start =
                u64::from_str_radix(function.strip_prefix("fn_").expect("internal identity"), 16)
                    .map_err(|_| format!("{function} is no function start: fn_<hex address>"))?;
            (Some(function), start)
        }
        IdentityTarget::Address(start) => (None, start),
    };
    let mut nids: Vec<_> = if let Some(binary) = binary.filter(|_| explicit) {
        binary
            .exports()
            .get(&start)
            .into_iter()
            .flatten()
            .filter(|nid| exports.contains_key(*nid))
            .cloned()
            .collect()
    } else {
        exports
            .keys()
            .filter(|nid| measured_at(nid) == Some(start))
            .cloned()
            .collect()
    };
    nids.sort();
    nids.dedup();
    if !nids.is_empty() {
        if function.is_some() {
            return Err(format!(
                "{library} has no unexported function starting at {start:#x}"
            ));
        }
        // Several names of one function: the first is its identity, as a jump to it takes it
        // (`Workbench::jump_destination`), but for a name the image opens at another address.
        let several = nids.len() > 1;
        let nid = nids
            .into_iter()
            .find(|nid| {
                !several || !explicit || binary.is_none_or(|b| b.export_address(nid) == Some(start))
            })
            .ok_or_else(|| {
                format!("image {name} opens every export at {start:#x} at another address")
            })?;
        return Ok(resolved(nid, Some(start), None));
    }
    let end = match binary {
        Some(binary) => Some(
            binary
                .unexported(start)
                .ok_or_else(|| {
                    format!("{library} has no unexported function starting at {start:#x}")
                })?
                .0,
        ),
        None if explicit => {
            return Err(format!(
                "image {name} needs its binary to resolve {start:#x}"
            ))
        }
        None => None,
    };
    Ok(resolved(format!("fn_{start:x}"), Some(start), end))
}

/// Review and commit ownership have no decompiler session. Read only the selected binary.
pub(crate) fn identity_in_store(
    complete: &serde_json::Value,
    image: &serde_json::Value,
    target: IdentityTarget<'_>,
    store: Option<&Path>,
) -> Result<FunctionIdentity, String> {
    let explicit = record_image(complete, &serde_json::Value::Null)
        != record_image(image, &serde_json::Value::Null);
    let binary = if explicit {
        store
            .map(|store| {
                let raw = atlas_measure::module_cache::find(store, None, image)?;
                Image::read(atlas_image::sce::unwrap_self(raw)?)
            })
            .transpose()?
    } else {
        None
    };
    resolve_identity(complete, image, explicit, target, binary.as_ref())
}

/// Whether the image `measured` was measured from holds function `nid`: what [`measured_image`]'s
/// view of it answers, without making the view. A form asks this many times per function, and a
/// view of libkernel is a copy of the whole measurement (atl-107.61).
pub(crate) fn is_own_function(measured: &serde_json::Value, nid: &str) -> bool {
    measured["functions"].get(nid).is_some_and(|record| {
        measurement_owner(record, measurement_image(measured))
            == record_image(measured, &serde_json::Value::Null)
    })
}

/// Build the complete read view of one image. Every measurement follows its recorded
/// owner or the document's measurement provenance, regardless of the kind of fact.
/// Platform and firmware describe the selection; addresses and facts describe this image only.
pub(crate) fn measured_image<'a>(
    measured: &'a serde_json::Value,
    name: &str,
) -> Result<std::borrow::Cow<'a, serde_json::Value>, String> {
    #[cfg(test)]
    IMAGE_PROJECTIONS.with(|count| count.set(count.get() + 1));
    let base = record_image(measured, &serde_json::Value::Null);
    let name = std::iter::once(base)
        .chain(
            measured["other_images"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(name, _)| name.as_str()),
        )
        .find(|candidate| canonical_image(candidate) == canonical_image(name))
        .ok_or_else(|| format!("no measured image for {name}"))?;
    let owner = measurement_image(measured);
    if name == base
        && measured.as_object().is_some_and(|sections| {
            sections.iter().all(|(field, value)| match field.as_str() {
                "image" | "module" | "library" | "schema" | "other_images" => true,
                "functions" | "structures" | "objects" => value.as_object().is_none_or(|records| {
                    records
                        .values()
                        .all(|record| measurement_owner(record, owner) == name)
                }),
                _ => measurement_owner(value, owner) == name,
            })
        })
    {
        return Ok(std::borrow::Cow::Borrowed(measured));
    }
    let mut source = measured.clone();
    if name != base {
        let other = measured["other_images"][name]
            .as_object()
            .ok_or_else(|| format!("no measured image for {name}"))?;
        let mut image = serde_json::Map::new();
        for field in ["platform", "firmware"] {
            if let Some(value) = measured["image"].get(field) {
                image.insert(field.into(), value.clone());
            }
        }
        for field in ["name", "source_path", "sha256", "firmware"] {
            if let Some(value) = other.get(field).filter(|v| !v.is_null()) {
                image.insert(field.into(), value.clone());
            }
        }
        source["image"] = serde_json::Value::Object(image);
        source["module"] = other.get("module").cloned().unwrap_or_default();
    }
    source
        .as_object_mut()
        .expect("measured document")
        .retain(|field, value| {
            match field.as_str() {
                "image" | "module" | "library" | "schema" => true,
                "other_images" => name == base,
                // These sections hold independently owned records, rather than one scan.
                "functions" | "structures" | "objects" => {
                    if let Some(records) = value.as_object_mut() {
                        records.retain(|_, record| measurement_owner(record, owner) == name);
                    }
                    field != "objects" || value.as_object().is_some_and(|r| !r.is_empty())
                }
                _ => measurement_owner(value, owner) == name,
            }
        });
    if source == *measured {
        Ok(std::borrow::Cow::Borrowed(measured))
    } else {
        Ok(std::borrow::Cow::Owned(source))
    }
}

#[cfg(test)]
#[path = "../tests/image_reads/unit.rs"]
mod image_view_tests;

#[cfg(test)]
thread_local! {
    static IMAGE_PROJECTIONS: Cell<usize> = const { Cell::new(0) };
    static OPENED_VIEWS: Cell<usize> = const { Cell::new(0) };
    pub(crate) static LIBRARY_PARTS_READS: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
#[path = "../tests/image_reads/performance.rs"]
mod performance;

#[cfg(test)]
#[path = "../tests/thunk_callers/cache.rs"]
mod caller_cache_tests;
