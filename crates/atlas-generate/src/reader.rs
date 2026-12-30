// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the reader shows (ps4-abi decision-34, ABI-135): the library index with its progress, each library's
//! groups, each declared function's page with its facts, the changelog between versions, and the
//! search index. Plain data that serializes: `ps4-abi site` renders it into static pages
//! ([`crate::site`]), and the local workbench's read API serves the same structs (ps4-abi ABI-136).
//! docs/site.md.
//!
//! ⚠ Nothing here is a rule of its own, and nothing here renders. Every fact is asked of the code that
//! decides it everywhere else: the groups and percentages of [`crate::progress`], the pages of
//! [`crate::manuals`], the differences of [`crate::versions`], the availability the generator wrote.
//! A page's address is a function of what it is about alone ([`function_url`]), never of the data.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use atlas_format::measured as model;

use crate::progress::{self, Group};
use atlas_choices::names::Kind;

// --- addresses ------------------------------------------------------------------------------------

/// The site's front page.
pub const INDEX: &str = "index.html";
/// The changelog between versions.
pub const CHANGELOG: &str = "changelog/index.html";
/// The search index, every named row.
pub const SEARCH: &str = "search.json";
/// The libc report as a page: every export without the sce prefix held to FreeBSD's pages
/// ([`crate::libc_report`]), each at its [`crate::libc_report::anchor`].
pub const LIBC_REPORT: &str = "libc-report.html";
/// The kernel interfaces each platform's measured libraries use (ATL-88), a section per platform
/// and, where there are two, what is on both and on one only ([`crate::kernel_summary`]).
pub const KERNEL_INTERFACES: &str = "kernel-interfaces.html";
/// Every file of `include/` as one `.tar.gz` ([`crate::archive`], ATL-18): what the site offers to
/// download whole.
pub const ARCHIVE: &str = "orbis-headers.tar.gz";
/// FreeBSD's manual pages on the web, which a FreeBSD reference links to (ps4-abi decision-34 §5).
pub const FREEBSD_MAN: &str = "https://man.freebsd.org/cgi/man.cgi";

/// A library's page, `<library>/index.html`.
pub fn library_url(library: &str) -> String {
    format!("{library}/index.html")
}

/// A function's page, `<library>/<function>.html`: its library and its declared name, nothing else,
/// so a link to it stays good whatever is measured or named later.
pub fn function_url(library: &str, function: &str) -> String {
    format!("{library}/{function}.html")
}

/// Where the site is published: what a header's evidence link names (ATL-34).
pub const SITE: &str = "orbkit.dev";

/// The id of a page's evidence: a function page's list, or a type page's (ATL-35).
pub const EVIDENCE: &str = "evidence";

/// A function's evidence on `target` on the site, `orbkit.dev/<library>/<function>.html#evidence`
/// (PS4's; `#evidence-ps5` PS5's, decision-20: one page, a section per platform), as its header's
/// declaration links it (ATL-34).
pub fn evidence_url(target: crate::platform::Target, library: &str, function: &str) -> String {
    format!(
        "{SITE}/{}#{}",
        function_url(library, function),
        target.evidence_id()
    )
}

/// The libc report's entry for export `name` of `library` ([`LIBC_REPORT`]): where a row linked by
/// libc links (ps4-abi ABI-145).
pub fn libc_url(library: &str, name: &str) -> String {
    format!(
        "{LIBC_REPORT}#{}",
        crate::libc_report::anchor(library, name)
    )
}

/// A header to download, `include/<header>`, as `#include <header>` names it.
pub fn header_url(header: &str) -> String {
    format!("include/{header}")
}

/// A function's manual page source on `target` to download, `man/<tree>/man3/<function>.3`, as
/// `atlas-cli manuals` names it.
pub fn manual_url(target: crate::platform::Target, function: &str) -> String {
    format!(
        "{}/{}",
        crate::manuals::DIR,
        crate::manuals::file(target, function)
    )
}

/// FreeBSD's page `name(section)` on man.freebsd.org.
pub fn freebsd_url(name: &str, section: &str) -> String {
    format!("{FREEBSD_MAN}?query={name}&sektion={section}")
}

// --- what is shown --------------------------------------------------------------------------------

/// A file to download: where it is served and its size.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Download {
    pub url: String,
    pub name: String,
    pub bytes: usize,
}

/// The headers as one archive ([`ARCHIVE`]): where it is served, its size and its sha256.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Archive {
    pub url: String,
    pub bytes: usize,
    pub sha256: String,
}

/// How many rows of a library are in one group.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupCount {
    pub group: String,
    pub count: usize,
}

/// One library as the index lists it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibrarySummary {
    pub library: String,
    pub url: String,
    /// The module's path on the console.
    pub module: String,
    pub firmware: String,
    pub sha256: String,
    /// Whether a person started a names file for it.
    pub named: bool,
    pub entries: usize,
    pub groups: Vec<GroupCount>,
    pub mean_percent: f64,
    /// How many of its functions have a manual page.
    pub pages: usize,
    pub headers: Vec<Download>,
}

/// The front page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Index {
    pub platform: String,
    /// The firmware the headers declare.
    pub declared: String,
    /// Every firmware measured, oldest first.
    pub firmwares: Vec<String>,
    pub libraries: Vec<LibrarySummary>,
    pub downloads: Vec<Download>,
    /// Every file of `include/`, the libc report too, as one archive; always there on the site,
    /// `None` only where no site was read (the launcher's summary without one).
    pub archive: Option<Archive>,
}

/// One row of a library's progress.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RowView {
    pub kind: String,
    /// The NID of a function, the layout key of a structure.
    pub key: String,
    pub name: String,
    /// Its page, where it has one.
    pub url: Option<String>,
    pub percent: f64,
    pub established: usize,
    pub applicable: usize,
    /// [`progress::next_text`].
    pub next: String,
    /// Its progress group's word.
    pub group: String,
    /// How much is known of it (ATL-34): the order a library's page lists functions in.
    pub known: progress::Known,
}

/// A group and its rows, in [`progress::Library::group`]'s order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroupRows {
    pub group: String,
    pub rows: Vec<RowView>,
}

/// A function with a page, as a library's list links it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageLink {
    pub name: String,
    pub url: String,
    pub group: Option<String>,
    pub percent: Option<f64>,
    /// How much is known of it (ATL-34), where it is measured.
    pub known: Option<progress::Known>,
}

/// A names/ structure's evidence and its header's asserts, as its type's page lists them (ATL-34,
/// ATL-35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructureEvidence {
    pub name: String,
    pub evidence: Vec<String>,
    pub asserts: Vec<String>,
}

/// A library's page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LibraryPage {
    pub summary: LibrarySummary,
    pub groups: Vec<GroupRows>,
    /// Its functions, the most known first, by name within each [`progress::Known`] (ATL-34).
    pub functions: Vec<RowView>,
    /// Its layouts and structures, by name; a structure's row links its type's page (ATL-35).
    pub structures: Vec<RowView>,
    /// Every function of it with a page, the most known first, by name within each.
    pub pages: Vec<PageLink>,
    /// The roots its rows come from, where there is more than one ([`progress::Rooted::roots`]).
    pub roots: Vec<String>,
}

/// A page a manual page's SEE ALSO names, and where it links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Xref {
    pub name: String,
    pub section: String,
    pub url: String,
    /// A page of this site, rather than FreeBSD's.
    pub ours: bool,
}

/// A missing element of a checklist, with what could still establish it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Open {
    pub what: String,
    /// A person's part rather than a measurement.
    pub person: bool,
    pub methods: String,
}

/// A function's progress, as [`progress`] assesses its row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntryView {
    pub group: String,
    pub percent: f64,
    pub established: usize,
    pub applicable: usize,
    pub person_established: usize,
    pub person_applicable: usize,
    pub ready: bool,
    /// How much is known of it (ATL-34).
    pub known: progress::Known,
    pub exhausted: bool,
    pub next: String,
    pub open: Vec<Open>,
    pub faults: Vec<String>,
    pub not_applicable: Vec<String>,
}

/// What `include/orbis/availability.json` says of an export.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Availability {
    pub exists_since: Option<String>,
    pub as_declared_since: Option<String>,
    pub sdk_since: Option<String>,
    pub gates: usize,
    pub ps4libdoc: Option<String>,
}

/// A declared function's page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FunctionPage {
    pub library: String,
    pub name: String,
    pub nid: String,
    pub url: String,
    /// As `#include` names it.
    pub header: String,
    pub header_url: String,
    pub manual_url: String,
    /// The manual page, in mdoc, as `ps4-abi manuals` writes it.
    pub manual: String,
    /// The evidence behind the page's facts ([`crate::manuals::evidence`]), which the page leaves out.
    pub evidence: Vec<String>,
    pub xrefs: Vec<Xref>,
    pub progress: Option<EntryView>,
    pub availability: Option<Availability>,
    /// The page of each type its prototype and its page use, in the page's order (ATL-35).
    pub types: Vec<crate::type_pages::TypeLink>,
}

/// One way a version differs from the declared one ([`crate::versions::Difference`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    pub version: String,
    pub what: String,
}

/// A function's differences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FunctionChanges {
    pub name: String,
    pub nid: String,
    pub url: Option<String>,
    pub changes: Vec<Change>,
}

/// A library's differences: from older firmwares, and between the SDK arms of its gated functions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LibraryChanges {
    pub library: String,
    pub firmwares: Vec<FunctionChanges>,
    pub arms: Vec<FunctionChanges>,
}

/// The changelog: only what both sides measured and measured otherwise ([`crate::roots::differences`],
/// [`atlas_format::conventions::measured_differ`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Changelog {
    /// Every firmware measured, oldest first; with one there is nothing to compare between firmwares.
    pub firmwares: Vec<String>,
    pub declared: String,
    pub libraries: Vec<LibraryChanges>,
}

impl Site {
    /// The platform it is of (decision-20): the one its index names.
    pub fn target(&self) -> crate::platform::Target {
        crate::platform::Target::of_platform(&self.index.platform).unwrap_or(crate::platform::ORBIS)
    }
}

impl Changelog {
    /// Whether two firmwares are measured, so that firmwares can be compared at all.
    pub fn comparable(&self) -> bool {
        self.firmwares.len() > 1
    }
}

/// One entry of the search index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchEntry {
    pub name: String,
    pub key: String,
    pub library: String,
    pub kind: String,
    pub url: String,
}

/// Everything the site shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Site {
    #[serde(skip)]
    pub notices: atlas_external::freebsd_notice::Notices,
    pub index: Index,
    pub libraries: Vec<LibraryPage>,
    pub functions: Vec<FunctionPage>,
    pub changelog: Changelog,
    pub search: Vec<SearchEntry>,
    /// A page for every type a declaration uses (ATL-35), by name.
    pub types: Vec<crate::type_pages::TypePage>,
    /// The libc report ([`LIBC_REPORT`]), as `include/libc-report.md` holds it.
    pub libc: crate::libc_report::Report,
    /// The platform's kernel interfaces ([`KERNEL_INTERFACES`]), as its tree's
    /// kernel-interfaces.json holds it; `None` where `include/` holds none.
    pub kernel: Option<crate::kernel_summary::Summary>,
    /// Every file offered to download, by its address: the headers and availability.json as
    /// `include/` holds them, each manual page's source, and [`ARCHIVE`].
    #[serde(skip)]
    pub downloads: BTreeMap<String, Vec<u8>>,
    /// The file of every FreeBSD page a manual page references: what may not be copied (ps4-abi decision-34 §5).
    #[serde(skip)]
    pub freebsd_pages: Vec<PathBuf>,
    /// Every section a manual page carries from FreeBSD's, in mdoc as the page has it: what may be
    /// published, marked and under its notice (ps4-abi decision-40).
    #[serde(skip)]
    pub carried: Vec<String>,
    /// Whether an export here has its name from ps5rs, whom the footer then thanks (atl-107.78).
    #[serde(skip)]
    pub ps5rs: bool,
}

// --- reading --------------------------------------------------------------------------------------

/// Where the site is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub measured: PathBuf,
    pub names: PathBuf,
    pub external: PathBuf,
    pub freebsd_man: PathBuf,
    /// `include/`, whose `orbis/` and `prospero/` hold each platform's headers and availability.json.
    pub include: PathBuf,
}

impl Paths {
    /// The repository's own trees, relative to its root.
    pub fn repository() -> Paths {
        Paths {
            measured: "measured".into(),
            names: "names".into(),
            external: "external/ps4libdoc".into(),
            freebsd_man: atlas_external::freebsd_doc::DIR.into(),
            include: "include".into(),
        }
    }

    /// `target`'s trees of a repository whose trees are these: its `measured/<p>/` (decision-26)
    /// and `names/<p>/` (PS4's names/ itself); the one NID list (external/ps4libdoc), FreeBSD's pages
    /// and include/ are both platforms' (decision-20).
    pub fn on(&self, target: crate::platform::Target) -> Paths {
        Paths {
            measured: target.measured_under(&self.measured),
            names: target.under(&self.names),
            ..self.clone()
        }
    }

    /// The platforms these trees hold anything of, PS4's first (decision-20): each whose
    /// measured/ or names/ has a file of a library; PS4 alone where none has, so what it refuses is
    /// said.
    pub fn targets(&self) -> Vec<crate::platform::Target> {
        let held: Vec<crate::platform::Target> = crate::platform::TARGETS
            .iter()
            .copied()
            .filter(|t| {
                let on = self.on(*t);
                !crate::generate::measured_libraries(&on.measured).is_empty()
                    || !crate::generate::libraries(&on.names).is_empty()
            })
            .collect();
        match held.is_empty() {
            true => vec![crate::platform::ORBIS],
            false => held,
        }
    }
}

/// A row as the reader shows it; `url` its page, where it has one.
fn row_view(e: &progress::Entry, url: Option<String>) -> RowView {
    let p = &e.row.progress;
    RowView {
        kind: e.row.kind.word().to_string(),
        key: e.row.key.clone(),
        name: e.row.shown(),
        url,
        percent: p.percent(),
        established: p.established(),
        applicable: p.applicable(),
        next: progress::next_text(e),
        group: e.group.word().to_string(),
        known: e.row.known,
    }
}

/// `rows` the most known first, by name within each [`progress::Known`], then by key: the site's
/// order (ATL-34), the same on every run.
pub fn by_known(rows: &mut [RowView]) {
    rows.sort_by(|a, b| (a.known, &a.name, &a.key).cmp(&(b.known, &b.name, &b.key)));
}

/// A function's row, assessed.
pub fn entry_view(e: &progress::Entry) -> EntryView {
    let p = &e.row.progress;
    let (person_established, person_applicable) = p.person();
    EntryView {
        group: e.group.word().to_string(),
        percent: p.percent(),
        established: p.established(),
        applicable: p.applicable(),
        person_established,
        person_applicable,
        ready: e.row.ready,
        known: e.row.known,
        exhausted: p.exhausted(),
        next: progress::next_text(e),
        open: p
            .missing()
            .map(|el| Open {
                what: el.what.clone(),
                person: el.person,
                methods: el.methods_text(),
            })
            .collect(),
        faults: e
            .faults
            .iter()
            .map(|f| format!("{}: {}: {}", f.at, f.code, f.message))
            .collect(),
        not_applicable: p.not_applicable.clone(),
    }
}

/// What `availability` (the document `include/orbis/availability.json` holds) says of `nid` of
/// `library`.
pub fn availability_of(availability: &Value, library: &str, nid: &str) -> Option<Availability> {
    let e = availability["libraries"][library]["exports"].get(nid)?;
    let s = |v: &Value| v.as_str().map(str::to_string);
    Some(Availability {
        exists_since: s(&e["exists_since"]["firmware"]),
        as_declared_since: s(&e["as_declared_since"]),
        sdk_since: s(&e["sdk_since"]),
        gates: e["gates"].as_array().map_or(0, Vec::len),
        ps4libdoc: s(&e["ps4libdoc"]["firmware"]),
    })
}

/// Where each page a manual page names links: a declared function to its page here, anything else
/// to FreeBSD's on the web.
pub fn xrefs(
    see_also: &[(String, String)],
    declared: &BTreeMap<String, crate::manuals::Declared>,
) -> Vec<Xref> {
    see_also
        .iter()
        .map(|(section, name)| {
            let ours = declared
                .get(name)
                .filter(|_| section == atlas_choices::see_also::SECTION);
            Xref {
                name: name.clone(),
                section: section.clone(),
                url: ours.map_or_else(
                    || freebsd_url(name, section),
                    |d| function_url(&d.library, name),
                ),
                ours: ours.is_some(),
            }
        })
        .collect()
}

/// Every difference of `library` over `roots` (oldest first): each older firmware against the
/// declared one, and each SDK arm of a gated function against the declared arm, as
/// [`crate::versions::differences`] finds them. `external` is ps4libdoc's, for a name nobody wrote;
/// `pages` is the page of each function with one, by NID.
pub fn library_changes<'n>(
    roots: &[crate::roots::Root],
    names_dir: impl Into<crate::names_dir::NamesDir<'n>>,
    external: &Path,
    library: &str,
    pages: &BTreeMap<String, String>,
) -> Result<Option<LibraryChanges>, String> {
    let Some(newest) = roots.last() else {
        return Ok(None);
    };
    let Some(measured) = crate::roots::measured_in(newest, library)? else {
        return Ok(None);
    };
    let older = crate::roots::older_measured(roots, library)?;
    let names = progress::names_of(names_dir, library)?;
    let platform = model::read::<model::Image>(&measured["image"])
        .and_then(|i| i.platform)
        .unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.to_string());
    let platform = platform.as_str();
    let known = atlas_external::known::known_names_of(library, &measured, external)?;
    let changes = |with: &[(String, Value)], arms: bool| -> Vec<FunctionChanges> {
        crate::versions::differences(&names, &measured, platform, &newest.firmware, with, arms)
            .into_iter()
            .map(|(nid, ds)| {
                let name = names_entry(&names, &nid)
                    .or_else(|| known.get(&nid).map(|k| k.name.clone()))
                    .unwrap_or_else(|| nid.clone());
                FunctionChanges {
                    url: pages.get(&nid).cloned(),
                    name,
                    nid,
                    changes: ds
                        .into_iter()
                        .map(|d| Change {
                            version: d.version,
                            what: d.what,
                        })
                        .collect(),
                }
            })
            .collect()
    };
    Ok(Some(LibraryChanges {
        library: library.to_string(),
        firmwares: changes(&older, false),
        arms: changes(&[], true),
    }))
}

/// The name `names` gives the function `nid`.
fn names_entry(names: &serde_json::Map<String, Value>, nid: &str) -> Option<String> {
    names
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| e["function"].as_str())
        .find(|n| atlas_shared::nid(n) == nid)
        .map(str::to_string)
}

/// Every file of `target`'s tree of `include/` (`include/orbis/`), by its address ([`header_url`]).
fn include_files(
    include: &Path,
    target: crate::platform::Target,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let dir = include.join(target.tree);
    let mut out = BTreeMap::new();
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if !path.is_file() || name.starts_with('.') {
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.insert(header_url(&target.header(&name)), bytes);
    }
    let licence = include.join("LICENSE-FreeBSD");
    let bytes = std::fs::read(&licence).map_err(|e| format!("{}: {e}", licence.display()))?;
    out.insert(header_url("LICENSE-FreeBSD"), bytes);
    Ok(out)
}

/// [`ARCHIVE`]: `include` ([`include_of`]: the headers and availability.json) and `libc_report`,
/// `include/libc-report.md` ([`Fixed::libc_markdown`]), the whole `include/` as `atlas-cli
/// generate` and `libc-report` write it, each at its path under `include/`.
pub fn archive_of(
    include: &BTreeMap<String, Vec<u8>>,
    libc_report: &[u8],
) -> Result<Vec<u8>, String> {
    let mut files = include.clone();
    files.insert("UNLICENSE".into(), crate::UNLICENSE.as_bytes().to_vec());
    files.insert(header_url("libc-report.md"), libc_report.to_vec());
    crate::archive::tar_gz(&files)
}

fn download(url: &str, bytes: &[u8]) -> Download {
    Download {
        url: url.to_string(),
        name: url.rsplit('/').next().unwrap_or(url).to_string(),
        bytes: bytes.len(),
    }
}

/// The text of every section a manual page carries from a FreeBSD page, each with the origin that
/// follows it on Sony's page, as the page reads on.
fn carried(manuals: &[crate::manuals::Manual]) -> Vec<String> {
    manuals
        .iter()
        .filter_map(|m| m.carried.as_ref())
        .flat_map(|c| {
            c.sections.iter().map(|(s, _)| {
                format!(
                    ".Sh {s}\n{}\n.Pp\n{}\n",
                    c.lines(s).join("\n"),
                    c.origin(s).join("\n")
                )
            })
        })
        .collect()
}

/// A function's page: its manual page, its evidence, what it links to, its progress in `rooted`
/// and its availability.
fn function_page(
    m: &crate::manuals::Manual,
    url: String,
    rooted: &BTreeMap<String, &progress::Rooted>,
    declared: &BTreeMap<String, crate::manuals::Declared>,
    availability: &Value,
) -> FunctionPage {
    let entry = rooted.get(&m.library).and_then(|r| {
        r.library
            .entries
            .iter()
            .find(|e| e.row.kind == Kind::Function && e.row.key == m.nid)
    });
    FunctionPage {
        library: m.library.clone(),
        name: m.name.clone(),
        nid: m.nid.clone(),
        url,
        header: m.header.clone(),
        header_url: header_url(&m.header),
        manual_url: manual_url(m.target, &m.name),
        manual: m.text.clone(),
        evidence: m.evidence.clone(),
        // ps4-abi decision-40: what a carried section names links like what SEE ALSO does.
        xrefs: xrefs(
            &m.see_also
                .iter()
                .cloned()
                .chain(m.carried.iter().flat_map(|c| c.xrefs()))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>(),
            declared,
        ),
        progress: entry.map(entry_view),
        availability: availability_of(availability, &m.library, &m.nid),
        types: Vec::new(),
    }
}

/// What a library's page shows beside its progress: its image, whether names/ names it, the
/// headers and the function pages.
struct Shown<'a> {
    image: &'a model::Image,
    named: bool,
    include: &'a BTreeMap<String, Vec<u8>>,
    functions: &'a [FunctionPage],
    /// The name of every type with a page.
    types: &'a BTreeSet<String>,
}

/// The page of `library`, its progress `r` and its function `pages` by NID; its entries' search
/// rows into `search`.
fn library_page(
    library: &str,
    r: &progress::Rooted,
    pages: &BTreeMap<String, String>,
    shown: &Shown,
    search: &mut Vec<SearchEntry>,
) -> LibraryPage {
    let lib = &r.library;
    let summary = LibrarySummary {
        library: library.to_string(),
        url: library_url(library),
        module: shown.image.source_path.clone().unwrap_or_default(),
        firmware: shown.image.firmware.clone().unwrap_or_default(),
        sha256: shown.image.sha256.clone().unwrap_or_default(),
        named: shown.named,
        entries: lib.queued(),
        groups: Group::ALL
            .iter()
            .map(|g| GroupCount {
                group: g.word().to_string(),
                count: lib.count(*g),
            })
            .collect(),
        mean_percent: lib.mean_percent(),
        pages: pages.len(),
        headers: shown
            .include
            .iter()
            .filter(|(url, _)| {
                let file = url.rsplit('/').next().unwrap_or("");
                file.strip_prefix(library)
                    .is_some_and(|rest| rest.starts_with('.') && rest.ends_with(".h"))
            })
            .map(|(url, bytes)| download(url, bytes))
            .collect(),
    };
    let url_of = |e: &progress::Entry| match e.row.kind {
        Kind::Function if e.group == Group::Linked => {
            e.row.name.as_deref().map(|n| libc_url(library, n))
        }
        Kind::Function => pages.get(&e.row.key).cloned(),
        Kind::Structure => e
            .row
            .name
            .as_deref()
            .filter(|n| shown.types.contains(*n))
            .map(crate::type_pages::type_url),
    };
    let mut functions: Vec<RowView> = lib
        .entries
        .iter()
        .filter(|e| e.row.kind == Kind::Function)
        .map(|e| row_view(e, url_of(e)))
        .collect();
    by_known(&mut functions);
    let mut structures: Vec<RowView> = lib
        .entries
        .iter()
        .filter(|e| e.row.kind == Kind::Structure)
        .map(|e| row_view(e, url_of(e)))
        .collect();
    structures.sort_by(|a, b| (&a.name, &a.key).cmp(&(&b.name, &b.key)));
    let groups = Group::ALL
        .iter()
        .map(|g| GroupRows {
            group: g.word().to_string(),
            rows: lib
                .group(*g)
                .into_iter()
                .map(|e| row_view(e, url_of(e)))
                .collect(),
        })
        .collect();
    for e in &lib.entries {
        let Some(name) = &e.row.name else {
            continue;
        };
        search.push(SearchEntry {
            name: name.clone(),
            key: e.row.key.clone(),
            library: library.to_string(),
            kind: e.row.kind.word().to_string(),
            url: url_of(e).unwrap_or_else(|| format!("{}#{}", library_url(library), e.row.key)),
        });
    }
    let mut links: Vec<PageLink> = shown
        .functions
        .iter()
        .filter(|f| f.library == library)
        .map(|f| PageLink {
            name: f.name.clone(),
            url: f.url.clone(),
            group: f.progress.as_ref().map(|p| p.group.clone()),
            percent: f.progress.as_ref().map(|p| p.percent),
            known: f.progress.as_ref().map(|p| p.known),
        })
        .collect();
    // An unmeasured page, with no progress, after every measured one.
    links.sort_by(|a, b| {
        (
            a.known.unwrap_or(progress::Known::Nothing),
            a.known.is_none(),
            &a.name,
        )
            .cmp(&(
                b.known.unwrap_or(progress::Known::Nothing),
                b.known.is_none(),
                &b.name,
            ))
    });
    LibraryPage {
        summary,
        groups,
        functions,
        structures,
        pages: links,
        roots: r.roots.clone(),
    }
}

/// What the site shows that no names file changes, read once: the platform's roots, oldest first,
/// FreeBSD's descriptions and prototypes, and the libc report.
pub struct Fixed {
    pub roots: Vec<crate::roots::Root>,
    pub docs: atlas_external::freebsd_doc::Docs,
    pub prototypes: Prototypes,
    pub libc: crate::libc_report::Report,
    /// [`Self::libc`] as `include/libc-report.md` holds it: what the archive carries (ATL-18).
    pub libc_markdown: String,
    /// The platform the roots are of (decision-20).
    pub target: crate::platform::Target,
}

impl Fixed {
    /// Read from `paths` (its names/ is not read) and the `pinned` inputs.
    pub fn load(paths: &Paths, pinned: &crate::Pinned) -> Result<Fixed, String> {
        let roots = crate::roots::of_root(&paths.measured)?;
        let target = crate::platform::Target::of_dir(&roots.last().ok_or("no root to read")?.dir);
        let docs = atlas_external::freebsd_doc::Docs::load(&pinned.trees, &paths.freebsd_man)?;
        // The libc report, as `atlas-cli libc-report` computes it (libc_report::current): over every
        // library of measured/, the reference root.
        let trees: Vec<(&str, &atlas_choices::libc::Pages)> = docs
            .trees
            .iter()
            .map(|t| (t.label.as_str(), &t.pages))
            .collect();
        let libc = crate::libc_report::compute(
            &paths.measured,
            &paths.external,
            &crate::generate::measured_libraries(&paths.measured),
            &trees,
            crate::libc_versions::Versions::load(&pinned.trees, &pinned.bin)?.as_ref(),
        )?;
        Ok(Fixed {
            libc_markdown: crate::libc_report::markdown(&libc),
            prototypes: docs.prototypes(),
            roots,
            docs,
            libc,
            target,
        })
    }

    /// The declared root: the newest.
    pub fn newest(&self) -> Result<&crate::roots::Root, String> {
        self.roots.last().ok_or_else(|| "no root to read".into())
    }
}

/// One library's part of the site: its manual pages, its image and progress where the declared
/// root measures it, and its differences between versions. What a change of its names alone
/// changes (ATL-17), with the functions every library declares.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub library: String,
    pub manuals: Vec<crate::manuals::Manual>,
    pub measured: Option<(model::Image, progress::Rooted)>,
    pub changes: Option<LibraryChanges>,
    /// The evidence and asserts of each structure its names file defines (ATL-34).
    pub structures: Vec<StructureEvidence>,
    /// What its names give the type pages (ATL-35).
    pub named: crate::type_pages::Named,
}

/// FreeBSD's prototypes by tree, as a library's progress reads them.
pub type Prototypes = Vec<(
    String,
    BTreeMap<String, Vec<atlas_external::freebsd_man::Prototype>>,
)>;

/// `library`'s image and progress over `names`, where the newest of `roots` measures it: what
/// the site's index and the project's summary show of it (ATL-31), and a [`Part`] holds. The
/// libraries its flows reach are read through `others` (over the newest root, `names` and
/// `external`), which every library read together shares.
pub fn measured(
    roots: &[crate::roots::Root],
    prototypes: &Prototypes,
    names: crate::names_dir::NamesDir,
    external: &Path,
    pinned: &crate::Pinned,
    library: &str,
    others: &progress::OnDisk,
) -> Result<Option<(model::Image, progress::Rooted)>, String> {
    let newest = roots.last().ok_or("no root to read")?;
    Ok(match crate::roots::measured_in(newest, library)? {
        None => None,
        Some(m) => Some((
            model::read(&m["image"]).unwrap_or_default(),
            progress::load_roots_with(
                roots,
                names,
                external,
                prototypes,
                pinned.headers(),
                library,
                others,
            )?,
        )),
    })
}

/// `library`'s part of the site over `names`, from its manual pages as
/// [`crate::manuals::library_manuals`] writes them and what [`measured`] reads of it.
pub fn part(
    fixed: &Fixed,
    names: crate::names_dir::NamesDir,
    external: &Path,
    library: &str,
    manuals: Vec<crate::manuals::Manual>,
    measured: Option<(model::Image, progress::Rooted)>,
) -> Result<Part, String> {
    let library = library.to_string();
    let urls: BTreeMap<String, String> = manuals
        .iter()
        .map(|m| (m.nid.clone(), function_url(&m.library, &m.name)))
        .collect();
    let changes = library_changes(&fixed.roots, names, external, &library, &urls)?;
    let (structures, named) = structures_evidence(&fixed.roots, names, &library)?;
    Ok(Part {
        library,
        manuals,
        measured,
        changes,
        structures,
        named,
    })
}

/// The evidence and asserts of every structure `library`'s names file defines, over the newest of
/// `roots`, by name: what the header's comment above each carried before ATL-34, and what its
/// header asserts. Empty where the newest root does not measure the library. With what its names
/// give the type pages (ATL-35).
fn structures_evidence(
    roots: &[crate::roots::Root],
    names: crate::names_dir::NamesDir,
    library: &str,
) -> Result<(Vec<StructureEvidence>, crate::type_pages::Named), String> {
    let doc = progress::names_of(names, library)?;
    let measured = match roots.last() {
        Some(newest) => crate::roots::measured_in(newest, library)?,
        None => None,
    };
    let named = crate::type_pages::Named::of(doc, measured.as_ref());
    let Some(measured) = measured else {
        return Ok((Vec::new(), named));
    };
    let older = crate::roots::older_measured(roots, library)?;
    let read = crate::generate::named(names, library, &measured, &older, None).map_err(|r| r.0)?;
    let sizes = atlas_choices::names::constant_set_sizes(&read.names_doc);
    let mut out: Vec<StructureEvidence> = read
        .names_doc
        .get("structures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|entry| {
            let evidence =
                crate::generate::structure_evidence(entry, &measured, &read.shown, &sizes)
                    .map_err(|r| r.0)?;
            let asserts = crate::generate::structure_asserts(entry, &measured, &read.shown, &sizes)
                .map_err(|r| r.0)?;
            Ok(StructureEvidence {
                name: entry["structure"].as_str().unwrap_or("").to_string(),
                evidence,
                asserts,
            })
        })
        .collect::<Result<_, String>>()?;
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((out, named))
}

/// Every file of `target`'s tree (`include/orbis/`) as `include` holds it, by its address
/// ([`header_url`]): what the site offers and its availability is read from.
pub fn include_of(
    target: crate::platform::Target,
    headers: &BTreeMap<String, String>,
) -> BTreeMap<String, Vec<u8>> {
    headers
        .iter()
        .map(|(name, text)| {
            (
                header_url(&if name == "LICENSE-FreeBSD" {
                    name.clone()
                } else {
                    target.header(name)
                }),
                text.clone().into_bytes(),
            )
        })
        .collect()
}

/// The site from its parts, each library's in `parts` in the order of every library: `named` the
/// libraries with a names file, `declared` every function declared, `include` the headers offered
/// ([`include_of`]) and `archive` all of `include/` ([`archive_of`]); each type's page described
/// over the `pinned` FreeBSD headers ([`crate::type_pages`]).
pub fn assemble(
    fixed: &Fixed,
    named: &BTreeSet<String>,
    declared: &BTreeMap<String, crate::manuals::Declared>,
    include: BTreeMap<String, Vec<u8>>,
    archive: Vec<u8>,
    parts: &[&Part],
    pinned: &crate::Pinned,
) -> Result<Site, String> {
    let newest = fixed.newest()?;
    let roots = &fixed.roots;
    let docs = &fixed.docs;
    let manuals: Vec<&crate::manuals::Manual> = parts.iter().flat_map(|p| &p.manuals).collect();
    let target = fixed.target;
    let availability_url = header_url(&target.header(crate::availability::FILE));
    let availability: Value = match include.get(&availability_url) {
        Some(bytes) => {
            serde_json::from_slice(bytes).map_err(|e| format!("{availability_url}: {e}"))?
        }
        None => Value::Null,
    };
    let kernel_url = header_url(&target.header(crate::kernel_summary::JSON_FILE));
    let kernel = include
        .get(&kernel_url)
        .map(|bytes| serde_json::from_slice(bytes).map_err(|e| format!("{kernel_url}: {e}")))
        .transpose()?;

    let mut downloads = include.clone();
    let archive_shown = Archive {
        url: ARCHIVE.to_string(),
        bytes: archive.len(),
        sha256: atlas_shared::sha256(&archive),
    };
    downloads.insert(ARCHIVE.to_string(), archive);
    for m in &manuals {
        downloads.insert(manual_url(m.target, &m.name), m.text.clone().into_bytes());
    }
    // ps4-abi decision-40: the notice of every FreeBSD page a manual page carries from, as man/ has it, and
    // the text carried, which the site may then publish.
    let owned: Vec<crate::manuals::Manual> = manuals.iter().map(|m| (*m).clone()).collect();
    let mut notices = crate::manuals::notices(docs, &owned)?;
    let header_text: BTreeMap<String, String> = include
        .iter()
        .map(|(name, text)| (name.clone(), String::from_utf8_lossy(text).into_owned()))
        .collect();
    notices.extend(&crate::generate::header_notices(docs, &header_text)?);
    let carried = carried(&owned);

    // Each library's progress, as `ps4-abi progress` reads it.
    let rooted: BTreeMap<String, &progress::Rooted> = parts
        .iter()
        .filter_map(|p| p.measured.as_ref().map(|(_, r)| (p.library.clone(), r)))
        .collect();

    let mut functions = Vec::new();
    let mut pages_of: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for m in &manuals {
        let url = function_url(&m.library, &m.name);
        pages_of
            .entry(m.library.clone())
            .or_default()
            .insert(m.nid.clone(), url.clone());
        functions.push(function_page(m, url, &rooted, declared, &availability));
    }
    functions.sort_by(|a, b| (&a.library, &a.name).cmp(&(&b.library, &b.name)));

    // ATL-35: a page for every type a prototype, a manual page or a field uses.
    let types = type_pages(parts, &mut functions, pinned);
    let typed: BTreeSet<String> = types.iter().map(|t| t.name.clone()).collect();

    let mut summaries = Vec::new();
    let mut libraries = Vec::new();
    let mut search = Vec::new();
    for p in parts {
        let Some((image, r)) = &p.measured else {
            continue;
        };
        let pages = pages_of.get(&p.library).cloned().unwrap_or_default();
        let shown = Shown {
            image,
            named: named.contains(&p.library),
            include: &include,
            functions: &functions,
            types: &typed,
        };
        let page = library_page(&p.library, r, &pages, &shown, &mut search);
        summaries.push(page.summary.clone());
        libraries.push(page);
    }
    for ty in &types {
        search.push(SearchEntry {
            name: ty.title.clone(),
            key: ty.name.clone(),
            library: String::new(),
            kind: "type".into(),
            url: ty.url.clone(),
        });
    }
    search.sort_by(|a, b| (&a.name, &a.library, &a.key).cmp(&(&b.name, &b.library, &b.key)));

    let changes: Vec<LibraryChanges> = parts.iter().filter_map(|p| p.changes.clone()).collect();

    // The FreeBSD pages the manual pages name: none of their text may be copied.
    let referenced: BTreeSet<(&str, &str)> = functions
        .iter()
        .flat_map(|f| f.xrefs.iter().filter(|x| !x.ours))
        .map(|x| (x.name.as_str(), x.section.as_str()))
        .collect();
    let mut freebsd_pages = BTreeSet::new();
    for (name, section) in referenced {
        for tree in &docs.trees {
            freebsd_pages.extend(atlas_external::freebsd_doc::page_paths(tree, name, section));
        }
    }

    let ps5rs = availability["libraries"]
        .as_object()
        .into_iter()
        .flat_map(|l| l.values())
        .filter_map(|l| l["exports"].as_object())
        .flat_map(|e| e.values())
        .any(|e| e.get("ps5rs").is_some());
    Ok(Site {
        ps5rs,
        notices,
        index: Index {
            platform: target.platform.to_string(),
            declared: newest.firmware.clone(),
            firmwares: roots.iter().map(|r| r.firmware.clone()).collect(),
            libraries: summaries,
            downloads: include.iter().map(|(u, b)| download(u, b)).collect(),
            archive: Some(archive_shown),
        },
        libraries,
        functions,
        changelog: Changelog {
            firmwares: roots.iter().map(|r| r.firmware.clone()).collect(),
            declared: newest.firmware.clone(),
            libraries: changes,
        },
        search,
        types,
        libc: fixed.libc.clone(),
        kernel,
        downloads,
        freebsd_pages: freebsd_pages.into_iter().collect(),
        carried,
    })
}

/// The type pages of `parts` ([`crate::type_pages::pages`]): every names/ structure, and each type
/// a manual page of `functions` uses, each function given the links to its types.
fn type_pages(
    parts: &[&Part],
    functions: &mut [FunctionPage],
    pinned: &crate::Pinned,
) -> Vec<crate::type_pages::TypePage> {
    use crate::type_pages::{manual_types, Measured, TypeLink, Use};
    let libraries: Vec<atlas_choices::described::Library> = parts
        .iter()
        .map(|p| atlas_choices::described::Library {
            measured: &p.named.measured,
            names: &p.named.names,
        })
        .collect();
    let measured: BTreeMap<String, Measured> = parts
        .iter()
        .flat_map(|p| &p.structures)
        .map(|s| {
            (
                s.name.clone(),
                Measured {
                    asserts: s.asserts.clone(),
                    evidence: s.evidence.clone(),
                },
            )
        })
        .collect();
    let spelled: Vec<(usize, Vec<String>)> = functions
        .iter()
        .enumerate()
        .map(|(i, f)| (i, manual_types(&f.manual)))
        .collect();
    let uses: Vec<(String, Use)> = spelled
        .iter()
        .flat_map(|(i, ts)| {
            let f = &functions[*i];
            ts.iter().map(move |t| {
                (
                    t.clone(),
                    Use {
                        what: f.name.clone(),
                        url: f.url.clone(),
                    },
                )
            })
        })
        .collect();
    let pages = crate::type_pages::pages(&libraries, &uses, &measured, pinned);
    let urls: BTreeMap<&str, &str> = pages
        .iter()
        .map(|p| (p.name.as_str(), p.url.as_str()))
        .collect();
    for (i, ts) in spelled {
        let mut links: Vec<TypeLink> = Vec::new();
        for t in ts {
            let Some((base, _, _)) = atlas_choices::described::type_base(&t) else {
                continue;
            };
            if let Some(url) = urls.get(base.as_str()) {
                let link = TypeLink {
                    name: base,
                    url: url.to_string(),
                };
                if !links.contains(&link) {
                    links.push(link);
                }
            }
        }
        functions[i].types = links;
    }
    pages
}

/// Everything the site shows of one platform, read from `paths` (that platform's trees) and the
/// `pinned` inputs, its archive of its own tree of include/. Refused where `atlas-cli manuals` would
/// refuse.
pub fn site(paths: &Paths, pinned: &crate::Pinned) -> Result<Site, String> {
    let fixed = Fixed::load(paths, pinned)?;
    let include = include_files(&paths.include, fixed.target)?;
    let archive = archive_of(&include, fixed.libc_markdown.as_bytes())?;
    site_with(paths, pinned, &fixed, include, archive)
}

/// The site of every platform `paths` (PS4's trees) holds anything of ([`Paths::targets`]), PS4's
/// first (decision-20), as [`crate::site::render_all`] renders them into one: each platform's
/// [`site`], its own tree of include/ offered, and one archive of the whole include/, every tree and
/// the libc report (PS4's, include/libc-report.md).
pub fn sites(paths: &Paths, pinned: &crate::Pinned) -> Result<Vec<Site>, String> {
    let mut read = Vec::new();
    for target in paths.targets() {
        let on = paths.on(target);
        let fixed = Fixed::load(&on, pinned)?;
        let include = include_files(&on.include, fixed.target)?;
        read.push((on, fixed, include));
    }
    let whole: BTreeMap<String, Vec<u8>> = read
        .iter()
        .flat_map(|(_, _, include)| include.clone())
        .collect();
    let libc = read
        .first()
        .map(|(_, f, _)| f.libc_markdown.clone())
        .unwrap_or_default();
    let archive = archive_of(&whole, libc.as_bytes())?;
    read.into_iter()
        .map(|(on, fixed, include)| site_with(&on, pinned, &fixed, include, archive.clone()))
        .collect()
}

/// One platform's site from `fixed` (read from `paths`), offering `include` (its tree) and `archive`.
fn site_with(
    paths: &Paths,
    pinned: &crate::Pinned,
    fixed: &Fixed,
    include: BTreeMap<String, Vec<u8>>,
    archive: Vec<u8>,
) -> Result<Site, String> {
    let names = crate::names_dir::NamesDir::from(&paths.names);
    let all = crate::manuals::libraries(names, &fixed.newest()?.dir);
    let named: BTreeSet<String> = crate::generate::libraries(names).into_iter().collect();
    let reads: Vec<crate::manuals::Read> = all
        .iter()
        .map(|l| crate::manuals::read_library(names, &fixed.roots, &paths.external, l))
        .collect::<Result<_, _>>()
        .map_err(|r| r.0)?;
    let declared = crate::manuals::declared_of(&reads).map_err(|r| r.0)?;
    let pages = crate::manuals::Pages {
        names,
        external: &paths.external,
        docs: &fixed.docs,
        headers: pinned.headers(),
        declared: &declared,
    };
    let others = progress::OnDisk::new(&fixed.newest()?.dir, names, &paths.external);
    let mut parts = Vec::new();
    for r in &reads {
        let manuals = crate::manuals::library_manuals(&pages, r).map_err(|r| r.0)?;
        let library = &r.m.library;
        let measured = measured(
            &fixed.roots,
            &fixed.prototypes,
            names,
            &paths.external,
            pinned,
            library,
            &others,
        )?;
        parts.push(part(
            fixed,
            names,
            &paths.external,
            library,
            manuals,
            measured,
        )?);
    }
    assemble(
        fixed,
        &named,
        &declared,
        include,
        archive,
        &parts.iter().collect::<Vec<_>>(),
        pinned,
    )
}
