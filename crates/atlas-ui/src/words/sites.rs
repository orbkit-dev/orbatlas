//! The words of the code view's Call sites (ATL-84): what atlas-api answers of a function's call
//! sites, by source, said as the code view says the facts of the code: arguments counted from 1,
//! the measurement's records as facts, a corpus's image as a title's or Sony's application.

use atlas_api::{
    ArgumentAt, CallSite, CallSites, CorpusImage, CorpusKind, Extension, ImageNotRun, NotReached,
    ResultAt, SiteGroup, SiteKind, SiteRecord, SiteSource, SystemImage, WrittenBy,
};

/// The tab's name, beside C, Assembly, Both and Manual page.
pub const SITES_TAB: &str = "Call sites";
/// What the tab is, in the material's head.
pub const SITES_WHAT: &str = "every call the measurement records, nothing decompiled";
/// The search's label and what it finds by.
pub const SITES_SEARCH: &str = "Find a call site";
pub const SITES_HINT: &str = "a caller, an image or a title";
/// What it says while the list is read.
pub const SITES_READING: &str = "Reading the call sites…";
/// What it says where a search finds nothing.
pub const SITES_NONE_FOUND: &str = "No call site matches this search.";
/// What a click on a site does, under the list.
pub const SITES_HINT_ROW: &str = "Click a site to read its caller's C and assembly at the call: \
                                  only that function is decompiled, once.";
/// ATL-84: over a caller's C kept from an earlier run whose image's names changed since, shown
/// while it is decompiled again.
pub const KEPT_STALE: &str = "Names changed since; decompiling again.";

/// What the list says of the store's images that could not be read.
pub fn sites_unread(n: usize) -> String {
    match n {
        1 => "1 image of the store could not be read: its calls are not listed.".into(),
        n => format!("{n} images of the store could not be read: their calls are not listed."),
    }
}

/// What a corpus is: "retail title CUSA05952", "Sony's applications".
pub fn corpus_words(kind: &CorpusKind) -> String {
    match kind {
        CorpusKind::Title { title } => format!("retail title {title}"),
        CorpusKind::Sony => "Sony's applications".into(),
        CorpusKind::Other { id } => format!("corpus {id}"),
    }
}

/// A source as a group's head says it.
pub fn site_source(source: &SiteSource) -> String {
    match source {
        SiteSource::Own => "In its own image".into(),
        SiteSource::Libraries => "In the other libraries".into(),
        SiteSource::Corpus { kind, .. } => {
            let mut w = corpus_words(kind);
            if let Some(first) = w.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            w
        }
    }
}

/// A source as the summary counts it: "in its own image", "in retail title CUSA99999".
fn source_in(source: &SiteSource) -> String {
    match source {
        SiteSource::Own => "in its own image".into(),
        SiteSource::Libraries => "in the other libraries".into(),
        SiteSource::Corpus { kind, .. } => format!("in {}", corpus_words(kind)),
    }
}

fn sites_n(n: usize) -> String {
    if n == 1 {
        "1 call site".into()
    } else {
        format!("{n} call sites")
    }
}

/// How many sites there are, every source counted, before any is listed: "8 call sites: none in
/// its own image, 4 in the other libraries, 1 in retail title CUSA03173, …".
pub fn sites_summary(s: &CallSites) -> String {
    let per: Vec<String> = s
        .groups
        .iter()
        .map(|g| match g.sites.len() {
            0 => format!("none {}", source_in(&g.source)),
            n => format!("{n} {}", source_in(&g.source)),
        })
        .collect();
    format!("{}: {}.", sites_n(s.count()), per.join(", "))
}

/// A group's note: how many a run reached, and the images it did not run.
pub fn group_note(g: &SiteGroup) -> String {
    let reached = g
        .sites
        .iter()
        .filter(|s| matches!(s.record, SiteRecord::Reached { .. }))
        .count();
    let mut parts = Vec::new();
    if let Some(name) = &g.name {
        parts.push(format!("Measured over {name}."));
    }
    if !g.sites.is_empty() {
        parts.push(format!(
            "A run reached {reached} of {}; what each records is beside it.",
            g.sites.len()
        ));
    }
    if matches!(g.source, SiteSource::Corpus { .. }) {
        parts.push("Its code is read only: nothing of it is named or saved.".into());
    }
    if !g.not_run.is_empty() {
        let images: Vec<String> = g.not_run.iter().map(not_run).collect();
        parts.push(format!(
            "Not run, so their calls are not known: {}.",
            images.join("; ")
        ));
    }
    parts.join(" ")
}

/// An image the sweep did not run: "libX.sprx, 2 relocations land nowhere".
pub fn not_run(i: &ImageNotRun) -> String {
    match i.nowhere {
        1 => format!("{}, 1 relocation lands nowhere", i.image),
        n => format!("{}, {n} relocations land nowhere", i.image),
    }
}

/// The caller as a row's title: its function, or that it lies in none.
pub fn site_caller(s: &CallSite) -> String {
    s.caller
        .as_ref()
        .map_or_else(|| "in no function".into(), |(name, _)| name.clone())
}

/// Where the site is, as a row's right side: its address.
pub fn site_at(s: &CallSite) -> String {
    format!("{:#x}", s.at)
}

/// How the site refers to the function.
fn kind_words(k: SiteKind) -> &'static str {
    match k {
        SiteKind::Call => "a call",
        SiteKind::Tail => "a jump whose return is the caller's",
        SiteKind::Indirect => "a call through its import's slot",
        SiteKind::Reference => "its address taken",
    }
}

/// An argument as the run saw it: "argument 1 written at 0x1234 (64 bits), an address".
pub fn argument(a: &ArgumentAt) -> String {
    let by = match &a.written {
        WrittenBy::Instruction { at, bits, from } => match from {
            Some(f) if f != bits => format!("written at {at:#x} ({bits} bits, from {f})"),
            _ => format!("written at {at:#x} ({bits} bits)"),
        },
        WrittenBy::Callee { call } => format!("the result of the call at {call:#x}"),
    };
    let mut held = Vec::new();
    if a.address {
        held.push("an address");
    }
    if a.zero {
        held.push("zero");
    }
    let held = if held.is_empty() {
        String::new()
    } else {
        format!(", {}", held.join(", "))
    };
    format!("argument {} {by}{held}", a.position + 1)
}

/// The result's first use: "result read as 32 bits", "result returned unread".
pub fn result_use(r: &ResultAt) -> String {
    match r {
        ResultAt::Read {
            bits,
            extend,
            address,
            at,
        } => {
            let ext = match extend {
                Some(Extension::Sign) => ", sign-extended",
                Some(Extension::Zero) => ", zero-extended",
                None => "",
            };
            let addr = if *address { ", as an address" } else { "" };
            format!("result read as {bits} bits{ext}{addr} at {at:#x}")
        }
        ResultAt::Overwritten { at } => format!("result written over unread at {at:#x}"),
        ResultAt::Returned { at } => format!("result returned unread at {at:#x}"),
        ResultAt::CallFirst { call } => format!("another call first, at {call:#x}"),
    }
}

/// Why no run is recorded at a site.
pub fn not_reached(n: &NotReached, kind: SiteKind) -> String {
    match n {
        NotReached::NotACall => format!(
            "no run: a run is made only at a direct call, and this is {}",
            kind_words(kind)
        ),
        NotReached::NoFunction => "no run: it lies in no function the image lists".into(),
        NotReached::NotMeasured => "no run: nothing measured this library's callers here".into(),
        NotReached::NotRecorded => "no run reached it".into(),
        NotReached::OtherImage { .. } => {
            "no run of this image: the measurement read another copy of it".into()
        }
        NotReached::Excluded { read } => {
            let words: Vec<String> = read.iter().map(|a| format!("{a:#x}")).collect();
            format!(
                "left out: its run read {} that a relocation the measurement could not apply leaves \
                 unwritten",
                if words.is_empty() {
                    "a word".to_string()
                } else {
                    words.join(", ")
                }
            )
        }
    }
}

/// What the measurement records at a site, in one line: its arguments and how the result is used,
/// or why it records nothing.
pub fn site_record(s: &CallSite) -> String {
    match &s.record {
        SiteRecord::Reached {
            arguments,
            result,
            counted,
        } => {
            let mut parts: Vec<String> = Vec::new();
            if let Some(r) = result {
                parts.push(result_use(r));
            }
            if arguments.is_empty() {
                parts.push("no argument set here".into());
            } else {
                parts.extend(arguments.iter().map(argument));
            }
            if !counted {
                parts.push("not counted for the argument count".into());
            }
            parts.join(" · ")
        }
        SiteRecord::NotReached(n) => not_reached(n, s.kind),
    }
}

/// A row's note: the image (its library, its title) and what the measurement records.
pub fn site_note(s: &CallSite) -> String {
    let mut place = s.image.clone();
    if let Some(t) = &s.title {
        if !s.image.starts_with(t.as_str()) {
            place = format!("{t} · {place}");
        }
    }
    format!("{place} · {}", site_record(s))
}

/// What a search finds a site by: its caller, image, title and library, and its address.
pub fn site_matches(s: &CallSite, typed: &str) -> bool {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return true;
    }
    let mut hay = vec![site_caller(s), s.image.clone(), site_at(s)];
    hay.extend(s.title.clone());
    hay.extend(s.library.as_ref().map(|(l, _)| l.clone()));
    hay.iter().any(|h| h.to_lowercase().contains(&typed))
}

/// The library a code view's banner and head name: a corpus image as a title's or Sony's
/// application ("eboot.bin of retail title CUSA05952"), a system image by its file, a library as it
/// is.
pub fn code_library(library: &str) -> String {
    if let Some(s) = SystemImage::of(library) {
        return s.file().to_string();
    }
    match CorpusImage::of(library) {
        Some(c) => match c.kind() {
            CorpusKind::Title { title } => format!("{} of retail title {title}", c.image),
            CorpusKind::Sony => format!("{}, Sony's application", c.image),
            CorpusKind::Other { .. } => format!("{} of {}", c.image, corpus_words(&c.kind())),
        },
        None => library.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corpus_image_is_said_to_be_a_titles_or_sonys_application() {
        assert_eq!(
            "eboot.bin of retail title CUSA99999",
            code_library("corpus:cusa-99999/eboot.bin")
        );
        assert_eq!(
            "NPXS99999/eboot.bin, Sony's application",
            code_library("corpus:npxs/NPXS99999/eboot.bin")
        );
        assert_eq!(
            "libSceTiny.sprx",
            code_library("image:/system/common/lib/libSceTiny.sprx")
        );
        // The control: a library is said as it is.
        assert_eq!("libSceTiny", code_library("libSceTiny"));
    }

    #[test]
    fn a_reached_site_says_its_arguments_from_1_and_its_result() {
        let s = CallSite {
            caller_nid: None,
            image: "eboot.bin".into(),
            library: None,
            title: Some("CUSA99999".into()),
            caller: Some(("fn_10".into(), 0x10)),
            at: 0x14,
            kind: SiteKind::Call,
            record: SiteRecord::Reached {
                arguments: vec![ArgumentAt {
                    position: 0,
                    written: WrittenBy::Instruction {
                        at: 0x12,
                        bits: 64,
                        from: None,
                    },
                    address: true,
                    zero: false,
                }],
                result: Some(ResultAt::Read {
                    at: 0x19,
                    bits: 32,
                    extend: None,
                    address: false,
                }),
                counted: true,
            },
            opens: None,
        };
        let note = site_note(&s);
        assert!(note.starts_with("CUSA99999 · eboot.bin · "), "{note}");
        assert!(note.contains("result read as 32 bits at 0x19"), "{note}");
        assert!(
            note.contains("argument 1 written at 0x12 (64 bits), an address"),
            "{note}"
        );
        assert!(site_matches(&s, "cusa99999"));
        assert!(site_matches(&s, "fn_10"));
        // The control: a search for another title finds it not.
        assert!(!site_matches(&s, "CUSA11111"));
    }
}
