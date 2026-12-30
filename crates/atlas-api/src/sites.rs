//! ATL-84: every call site of a function, as the measurement records them: in its own image, in
//! the other libraries of the store, and in each caller corpus (retail titles, Sony's
//! applications). The list is read from what the cross-reference index and the measurement hold,
//! nothing decompiled; a caller's code is read only when its site's [`CallSite::opens`] is asked
//! for, as the code view asks any function's (`function_c`, `listing`).

use serde::{Deserialize, Serialize};

use crate::FunctionId;

/// An image of a caller corpus as the library of a [`FunctionId`]: `corpus:<corpus>/<image>`
/// (`corpus:cusa-05952/eboot.bin`, `corpus:npxs/NPXS20001/eboot.bin`). A title's or Sony's
/// application, its code read only: nothing of it is named or annotated, and nothing of it is
/// saved. No library's name holds a `:`, so no library is read as one.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CorpusImage {
    /// The corpus's id: `npxs`, or `cusa-<title>` for a retail title.
    pub corpus: String,
    /// The image's path below the corpus's root, as the measurement names it (`eboot.bin`,
    /// `NPXS20001/eboot.bin`, `sce_module/libc.prx`).
    pub image: String,
}

impl CorpusImage {
    const PREFIX: &'static str = "corpus:";

    /// The library a [`FunctionId`] of it names.
    pub fn library(&self) -> String {
        format!("{}{}/{}", Self::PREFIX, self.corpus, self.image)
    }

    /// The corpus image `library` names, where it names one.
    pub fn of(library: &str) -> Option<CorpusImage> {
        let rest = library.strip_prefix(Self::PREFIX)?;
        let (corpus, image) = rest.split_once('/')?;
        (!corpus.is_empty() && !image.is_empty()).then(|| CorpusImage {
            corpus: corpus.to_string(),
            image: image.to_string(),
        })
    }

    /// The corpus's kind, by its id.
    pub fn kind(&self) -> CorpusKind {
        CorpusKind::of(&self.corpus)
    }

    /// The title the image is of: a retail title's id (`CUSA05952`), else the first part of its
    /// path where it names one of Sony's applications (`NPXS20001`).
    pub fn title(&self) -> Option<String> {
        title_of(&self.corpus, &self.image)
    }
}

/// A system image as the library of a [`FunctionId`]: `image:<console path>`
/// (`image:/system/common/lib/libSceTiny.sprx`), for a file whose library's name opens another one:
/// PS5 has some libraries in two files (atl-107.91). Its code is read only, as a corpus image's
/// ([`CorpusImage`]). No library's name holds a `:`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SystemImage {
    /// The image's path on the console, as a measurement names it.
    pub path: String,
}

impl SystemImage {
    const PREFIX: &'static str = "image:";

    /// The library a [`FunctionId`] of it names.
    pub fn library(&self) -> String {
        format!("{}{}", Self::PREFIX, self.path)
    }

    /// The system image `library` names, where it names one.
    pub fn of(library: &str) -> Option<SystemImage> {
        let path = library.strip_prefix(Self::PREFIX)?;
        path.starts_with('/').then(|| SystemImage {
            path: path.to_string(),
        })
    }

    /// The image's file name.
    pub fn file(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// What a corpus is, by its id (ps4-abi decision-10, decision-13).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CorpusKind {
    /// A retail title, `cusa-<title>`: a game's or an application's own code.
    Title { title: String },
    /// Sony's applications (`npxs`).
    Sony,
    /// A corpus of another id, as it is.
    Other { id: String },
}

impl CorpusKind {
    pub fn of(id: &str) -> CorpusKind {
        if id == "npxs" {
            return CorpusKind::Sony;
        }
        match id.split_once('-') {
            Some((prefix, number)) if !number.is_empty() && prefix.len() == 4 => {
                CorpusKind::Title {
                    title: format!("{}{number}", prefix.to_uppercase()),
                }
            }
            _ => CorpusKind::Other { id: id.to_string() },
        }
    }
}

/// The title an image of corpus `corpus` is of, as [`CorpusImage::title`] says it.
pub fn title_of(corpus: &str, image: &str) -> Option<String> {
    if let CorpusKind::Title { title } = CorpusKind::of(corpus) {
        return Some(title);
    }
    let first = image.split('/').next()?;
    (image.contains('/') && first.len() == 9).then(|| first.to_string())
}

/// Where a group of sites lies.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum SiteSource {
    /// The function's own image: a call or a jump of its own library to its export.
    Own,
    /// The other libraries of the firmware, as the store holds them.
    Libraries,
    /// A caller corpus, by its id.
    Corpus { corpus: String, kind: CorpusKind },
}

/// How a site refers to the function, as the index reads it from the instructions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteKind {
    /// A direct call.
    Call,
    /// A jump to it whose return is the caller's.
    Tail,
    /// A call or a jump through its import's slot.
    Indirect,
    /// Its address taken, not called there.
    Reference,
}

/// Who wrote an argument register last before the call, as the run saw it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum WrittenBy {
    /// An instruction of the caller at `at`, writing `bits` bits (from `from` bits, where it
    /// extended a narrower value).
    Instruction {
        at: u64,
        bits: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<u32>,
    },
    /// The result of an earlier call, at `call`.
    Callee { call: u64 },
}

/// One argument register as the run saw it at the call: its position (from 0), who wrote it, and
/// whether it held an address or zero.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArgumentAt {
    pub position: u32,
    pub written: WrittenBy,
    pub address: bool,
    pub zero: bool,
}

/// How the caller first used the function's result after the call, as the run saw it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "use", rename_all = "snake_case")]
pub enum ResultAt {
    /// Read at `at` as `bits` bits, sign- or zero-extended where it was, and whether as an
    /// address.
    Read {
        at: u64,
        bits: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extend: Option<Extension>,
        address: bool,
    },
    /// Written over at `at` before any read.
    Overwritten { at: u64 },
    /// Returned unread at `at`.
    Returned { at: u64 },
    /// Another call came first, at `call`.
    CallFirst { call: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extension {
    Sign,
    Zero,
}

/// Why the measurement records nothing at a site.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum NotReached {
    /// A run is made only at a direct call, and this site is no direct call.
    NotACall,
    /// The site lies in no function the image's unwind table lists.
    NoFunction,
    /// Nothing measured this library's callers in its corpus.
    NotMeasured,
    /// The measurement of its corpus records no run at it.
    NotRecorded,
    /// The measurement records it in an image of another sha256.
    OtherImage { sha256: String },
    /// Left out: a run its readings come from read words a relocation the sweep could not apply
    /// leaves unwritten, at these addresses (ps4-abi ABI-95).
    Excluded { read: Vec<u64> },
}

/// What the measurement records at a site.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case")]
pub enum SiteRecord {
    /// A run reached it: the arguments the caller set (a register it left as it was is not
    /// listed), how it used the result, and whether the site counts toward the bounds of the
    /// function's arguments.
    Reached {
        arguments: Vec<ArgumentAt>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<ResultAt>,
        counted: bool,
    },
    /// No run reached it, and why.
    NotReached(NotReached),
}

/// One call site.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallSite {
    /// The image, as the measurement names it below its corpus's root
    /// (`libSceInjectedBundle.sprx`, `eboot.bin`, `NPXS20001/eboot.bin`).
    pub image: String,
    /// The library the image is, among the store's libraries: its name, and whether the project
    /// measures it from this image. None in a corpus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<(String, bool)>,
    /// The title it is of, in a corpus: a retail title's id, Sony's application's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The function it lies in: its export name (names/ or the existing known name), else its
    /// NID; an internal function's annotations/ label, else `fn_<start>`. Paired with its start;
    /// none where it lies in no function.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<(String, u64)>,
    /// The export caller's NID, independent of whether it has a chosen name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller_nid: Option<String>,
    /// The instruction's address.
    pub at: u64,
    pub kind: SiteKind,
    pub record: SiteRecord,
    /// The caller as the code view opens it: a function of a library of the project, one of a
    /// library nothing measures, one of a system image that no library's name opens
    /// ([`SystemImage`]), or one of a corpus image ([`CorpusImage`]), read only: always code of
    /// [`Self::image`]. None where
    /// it lies in no function.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<FunctionId>,
}

/// An image of a source whose sites the measurement could not read: every relocation it could not
/// apply leaves a word unwritten that a run may read, and where one lands nowhere the image is not
/// run at all (ps4-abi ABI-95). Whether it calls the function is not known.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageNotRun {
    pub image: String,
    /// How many of its relocations land nowhere.
    pub nowhere: u64,
}

/// One source's sites, in the index's order: by image, then by address.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteGroup {
    pub source: SiteSource,
    /// The corpus's own description, where the measurement gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub sites: Vec<CallSite>,
    /// Its images the measurement did not run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_run: Vec<ImageNotRun>,
}

/// Every call site of a function, by source: its own image, the other libraries, each corpus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallSites {
    pub function: FunctionId,
    pub groups: Vec<SiteGroup>,
    /// What could not be read for the list (the index's images it could not read), each as it
    /// says it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

impl CallSites {
    /// Compact model context: the first three sites per source in index order, with totals.
    /// This projects the GUI's call sites; it performs no further measurement or inference.
    pub fn caller_summary(&self) -> CallerSummary {
        CallerSummary {
            groups: self
                .groups
                .iter()
                .map(|g| CallerGroup {
                    source: g.source.clone(),
                    total: g.sites.len(),
                    not_run: g.not_run.len(),
                    sites: g
                        .sites
                        .iter()
                        .take(CALLERS_PER_SOURCE)
                        .map(|s| CallerSite {
                            caller: s.caller.clone(),
                            nid: s.caller_nid.clone(),
                            image: s.image.clone(),
                            at: s.at,
                            function: s.opens.clone(),
                            record: s.record.clone(),
                        })
                        .collect(),
                })
                .collect(),
            problems: self.problems.clone(),
        }
    }

    /// How many sites there are, every source counted.
    pub fn count(&self) -> usize {
        self.groups.iter().map(|g| g.sites.len()).sum()
    }

    /// ATL-85: each site as a `call-site` source cites it, by source in the index's order, the
    /// first `each` of every source: in its corpus where it lies in one (ATL-84), its image and
    /// the call's address. A row of a type of its own proposes the first of each (its own image,
    /// the other libraries, each caller corpus) as its evidence.
    pub fn cited(&self, each: usize) -> Vec<(&CallSite, crate::Source)> {
        let mut out = Vec::new();
        for g in &self.groups {
            let corpus = match &g.source {
                SiteSource::Corpus { corpus, .. } => Some(corpus.clone()),
                _ => None,
            };
            for s in g.sites.iter().take(each) {
                out.push((
                    s,
                    crate::Source::CallSite {
                        corpus: corpus.clone(),
                        image: s.image.clone(),
                        at: format!("{:#x}", s.at),
                    },
                ));
            }
        }
        out
    }
}

/// Fixed limit for next_function and describe caller context.
pub const CALLERS_PER_SOURCE: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerSummary {
    pub groups: Vec<CallerGroup>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
}

impl CallerSummary {
    /// Keep a failed caller query visible without making readable code unanswerable.
    pub fn from_sites(sites: Result<CallSites, crate::Refusal>) -> Self {
        match sites {
            Ok(sites) => sites.caller_summary(),
            Err(why) => Self {
                problems: vec![why.to_string()],
                ..Default::default()
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerGroup {
    pub source: SiteSource,
    pub total: usize,
    /// Count of images that were not run; the full list remains available through xrefs.
    pub not_run: usize,
    pub sites: Vec<CallerSite>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallerSite {
    /// The GUI's caller name and function start, absent when no containing function is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caller: Option<(String, u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nid: Option<String>,
    pub image: String,
    pub at: u64,
    /// The caller's identity, including its NID for an export and its image context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<FunctionId>,
    /// Measured argument writers, widths, address/zero observations, or the reason no run reached it.
    pub record: SiteRecord,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caller_summary_bounds_each_source_and_preserves_run_facts_with_controls() {
        let site = CallSite {
            image: "invented.sprx".into(),
            library: None,
            title: None,
            caller: Some(("chosenCaller".into(), 0x100)),
            caller_nid: Some("invented-nid".into()),
            at: 0x110,
            kind: SiteKind::Call,
            opens: None,
            record: SiteRecord::Reached {
                arguments: vec![ArgumentAt {
                    position: 0,
                    written: WrittenBy::Instruction {
                        at: 0x108,
                        bits: 32,
                        from: None,
                    },
                    address: false,
                    zero: true,
                }],
                result: None,
                counted: true,
            },
        };
        let sites = CallSites {
            function: FunctionId::base("invented", "fn_200"),
            groups: [
                SiteSource::Own,
                SiteSource::Libraries,
                SiteSource::Corpus {
                    corpus: "synthetic".into(),
                    kind: CorpusKind::Other {
                        id: "synthetic".into(),
                    },
                },
            ]
            .into_iter()
            .map(|source| SiteGroup {
                source,
                name: None,
                sites: (0..CALLERS_PER_SOURCE + 2)
                    .map(|i| CallSite {
                        at: site.at + i as u64,
                        ..site.clone()
                    })
                    .collect(),
                not_run: vec![],
            })
            .collect(),
            problems: vec!["invented unreadable image".into()],
        };
        let summary = sites.caller_summary();
        assert_eq!(summary.problems, sites.problems);
        for (group, original) in summary.groups.iter().zip(&sites.groups) {
            assert_eq!(group.total, CALLERS_PER_SOURCE + 2);
            assert_eq!(group.sites.len(), CALLERS_PER_SOURCE);
            assert_eq!(group.sites[0].caller, site.caller);
            assert_eq!(group.sites[0].nid, site.caller_nid);
            assert_eq!(group.sites[0].image, site.image);
            assert_eq!(group.sites[0].record, site.record);
            assert_eq!(
                group.sites.last().unwrap().at,
                original.sites[CALLERS_PER_SOURCE - 1].at
            );
            assert!(
                original.sites.len() > group.sites.len(),
                "control: an unbounded projection fails the limit"
            );
        }
        let mut removed = sites.clone();
        removed.groups[0].sites.clear();
        assert_eq!(removed.caller_summary().groups[0].total, 0);
        assert!(removed.caller_summary().groups[0].sites.is_empty());
        removed.groups[1].sites[0].record = SiteRecord::NotReached(NotReached::NotRecorded);
        assert_ne!(
            removed.caller_summary().groups[1].sites[0].record,
            summary.groups[1].sites[0].record,
            "control: a missing run cannot supply measured arguments"
        );
    }

    #[test]
    fn a_corpus_image_is_a_library_no_library_name_is() {
        let i = CorpusImage {
            corpus: "npxs".into(),
            image: "NPXS99999/eboot.bin".into(),
        };
        assert_eq!("corpus:npxs/NPXS99999/eboot.bin", i.library());
        assert_eq!(Some(i.clone()), CorpusImage::of(&i.library()));
        assert_eq!(CorpusKind::Sony, i.kind());
        assert_eq!(Some("NPXS99999".to_string()), i.title());
        let t = CorpusImage::of("corpus:cusa-99999/eboot.bin").expect("a title's");
        assert_eq!(
            CorpusKind::Title {
                title: "CUSA99999".into()
            },
            t.kind()
        );
        assert_eq!(Some("CUSA99999".to_string()), t.title());
        // The control: a library's name is none, nor a corpus with no image.
        assert_eq!(None, CorpusImage::of("libSceTiny"));
        assert_eq!(None, CorpusImage::of("corpus:npxs"));
        assert_eq!(None, CorpusImage::of("corpus:/eboot.bin"));
    }

    #[test]
    fn a_system_image_is_a_library_no_library_name_is() {
        let i = SystemImage {
            path: "/system/common/lib/libSceTiny.sprx".into(),
        };
        assert_eq!("image:/system/common/lib/libSceTiny.sprx", i.library());
        assert_eq!(Some(i.clone()), SystemImage::of(&i.library()));
        assert_eq!("libSceTiny.sprx", i.file());
        // The controls: a library's name is none, nor a corpus's image.
        assert_eq!(None, SystemImage::of("libSceTiny.native"));
        assert_eq!(None, SystemImage::of("corpus:npxs/NPXS99999/eboot.bin"));
        assert_eq!(None, CorpusImage::of(&i.library()));
    }
}
