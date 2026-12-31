// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A source of names/ or annotations/ as a front end shows it (ps4-abi ABI-136.16): a short label read at a
//! glance, derived from the source's own fields, beside its whole local description
//! ([`atlas_choices::names::describe_source`]), including model instruction quotations. The one place
//! a source's label is made: serve serialises it, and no front end builds one.

use atlas_external::Tree;
use serde::Serialize;
use serde_json::Value;

/// One source: what it backs, its kind, its label, and its whole text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cited {
    #[serde(rename = "for")]
    pub parts: Vec<String>,
    pub kind: String,
    /// Short, from the source's fields: `FreeBSD 11 syscalls.master:270`, `flow → syscall 128`,
    /// `console run 2026-09-27-nonsce1`. A commit in it is cut to 12 hex.
    pub label: String,
    /// The whole source, every key of its kind in full.
    pub text: String,
}

/// How many characters of prose a label keeps before it is cut at a word.
const PROSE: usize = 40;

/// `source` as a front end shows it; `trees` name the commits it cites (pins.toml's FreeBSD trees).
pub fn cite(source: &Value, trees: &[Tree]) -> Cited {
    let field = |k: &str| source[k].as_str().unwrap_or("");
    let kind = source["kind"].as_str().unwrap_or("?").to_string();
    let label = match kind.as_str() {
        "freebsd" => format!("{} {}", tree(field("commit"), trees), place(field("at"))),
        "console-run" => format!("console run {}", field("run")),
        "measurement" => format!("measured: {}", clip(field("fact"), PROSE)),
        "sony-string" => format!("Sony string \"{}\"", clip(field("text"), PROSE)),
        "call-site" => format!("call site {} {}", image_of(source), field("at")),
        "reading" => format!("reading {} {}", image_of(source), field("at")),
        "model-reading" => format!(
            "model {} read {} {}: {}",
            field("model"),
            field("image"),
            field("at"),
            field("insn")
        ),
        "model-run" => format!(
            "model {} by a console run, {} of {}",
            field("model"),
            field("tag"),
            field("run")
        ),
        "argument-flow" => flow(field("chain"), trees),
        // decision-25 amended 2026-12-31: a name of Sony's image a model took says which.
        other => match source["model"].as_str() {
            Some(model) => format!("{other}, taken by model {model}"),
            None => other.to_string(),
        },
    };
    Cited {
        parts: source["for"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        kind,
        label,
        text: atlas_choices::names::describe_source(source),
    }
}

/// Who `source` says proposes a value, as a fact a front end words (ATL-55.12): the same fields
/// [`cite`] labels, read once here.
pub fn by(source: &Value, trees: &[Tree]) -> atlas_api::By {
    use atlas_api::By;
    let field = |k: &str| source[k].as_str().unwrap_or("").to_string();
    match source["kind"].as_str().unwrap_or("") {
        "model-reading" => By::ModelReading {
            model: field("model"),
            image: field("image"),
            at: field("at"),
            insn: field("insn"),
        },
        "freebsd" => By::Page {
            page: place(&field("at")),
            tree: tree(&field("commit"), trees),
        },
        "console-run" => By::Run { run: field("run") },
        "model-run" => By::ModelRun {
            model: field("model"),
            run: field("run"),
            tag: field("tag"),
        },
        "sony-string" => By::SonyString {
            text: field("text"),
            image: field("image"),
        },
        "call-site" => By::CallSite {
            corpus: source["corpus"].as_str().map(str::to_string),
            image: field("image"),
            at: field("at"),
        },
        "reading" => By::Reading {
            corpus: source["corpus"].as_str().map(str::to_string),
            image: field("image"),
            at: field("at"),
        },
        "argument-flow" => {
            let chain = field("chain");
            let (hops, tail) = match chain.find(THAT_PARAMETER) {
                Some(i) => (&chain[..i], Some(&chain[i + THAT_PARAMETER.len()..])),
                None => (chain.as_str(), None),
            };
            By::Flow {
                callees: hops
                    .split("; then ")
                    .filter_map(callee)
                    .map(str::to_string)
                    .collect(),
                named: tail
                    .and_then(|t| t.split_once(" from "))
                    .map(|(_, w)| named_from(w, trees)),
            }
        }
        _ => By::Measured,
    }
}

/// Every source of `entry`, in its order.
pub fn cited(entry: &Value, trees: &[Tree]) -> Vec<Cited> {
    entry["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| cite(s, trees))
        .collect()
}

/// Every source of a typed names entry, in its order, labelled as [`cite`] labels it.
pub fn cited_sources(sources: &[atlas_choices::entries::Source], trees: &[Tree]) -> Vec<Cited> {
    sources
        .iter()
        .map(|s| cite(&serde_json::to_value(s).unwrap_or(Value::Null), trees))
        .collect()
}

/// The image a reading or a call site names, with the title it is of where it lies in a caller
/// corpus (ATL-84): `libSceTiny.sprx`, `CUSA05952 eboot.bin`, `npxs NPXS20001/eboot.bin`.
fn image_of(source: &Value) -> String {
    let image = source["image"].as_str().unwrap_or("");
    match source["corpus"].as_str() {
        Some(c) => match atlas_api::CorpusKind::of(c) {
            atlas_api::CorpusKind::Title { title } => format!("{title} {image}"),
            _ => format!("{c} {image}"),
        },
        None => image.to_string(),
    }
}

/// The tree a commit is pinned as (`FreeBSD 11`), or the commit cut to 12 hex where none is.
fn tree(commit: &str, trees: &[Tree]) -> String {
    let short = commit.get(..12).unwrap_or(commit);
    trees
        .iter()
        .find(|t| !short.is_empty() && t.commit.starts_with(short))
        .map_or_else(
            || format!("FreeBSD {short}"),
            |t| format!("FreeBSD {}", t.name),
        )
}

/// A place in a tree: a manual page as `rename(2)`, any other file by its name and line.
fn place(at: &str) -> String {
    let (path, line) = at.rsplit_once(':').unwrap_or((at, ""));
    let file = path.rsplit('/').next().unwrap_or(path);
    if let Some((page, section)) = file.rsplit_once('.') {
        if section.len() == 1 && section.chars().all(|c| c.is_ascii_digit()) {
            return format!("{page}({section})");
        }
    }
    if line.is_empty() {
        file.to_string()
    } else {
        format!("{file}:{line}")
    }
}

/// `text` cut at a word to about `max` characters, marked `…` where cut.
fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out = String::new();
    for word in text.split(' ') {
        if !out.is_empty() && out.chars().count() + 1 + word.chars().count() > max {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    format!("{}…", out.trim_end_matches([',', ';']))
}

/// The words between a proposal's hops and the name the last hop's parameter has
/// ([`atlas_generate::flows::proposal_chain`]).
const THAT_PARAMETER: &str = "; that parameter is ";

/// An `argument-flow` chain as `flow → <callee> → … → <where the name came from>`: each hop's
/// callee as [`atlas_generate::flows::Hop::text`] writes it, joined by `; then `, and the tail
/// [`atlas_generate::flows::proposal_chain`] writes. A chain in other words (a structure's, ps4-abi ABI-77's
/// `the layout is …`) is its first words.
fn flow(chain: &str, trees: &[Tree]) -> String {
    let (hops, tail) = match chain.find(THAT_PARAMETER) {
        Some(i) => (&chain[..i], Some(&chain[i + THAT_PARAMETER.len()..])),
        None => (chain, None),
    };
    let callees: Vec<&str> = hops.split("; then ").filter_map(callee).collect();
    if callees.is_empty() {
        return format!("flow: {}", clip(chain, PROSE));
    }
    let mut steps: Vec<String> = callees.iter().map(|c| c.to_string()).collect();
    if let Some(whence) = tail.and_then(|t| t.split_once(" from ")).map(|(_, w)| w) {
        steps.push(named_from(whence, trees));
    }
    format!("flow → {}", steps.join(" → "))
}

/// The callee one hop reaches: `… reaches parameter <n> of <callee>, …`.
fn callee(hop: &str) -> Option<&str> {
    let at = hop
        .find(" reaches parameter ")
        .map(|i| i + " reaches parameter ".len())
        .or_else(|| {
            hop.find(" reach parameter ")
                .map(|i| i + " reach parameter ".len())
        })?;
    let rest = hop[at..].split_once(" of ")?.1;
    Some(rest.split_once(", ").map_or(rest, |(c, _)| c))
}

/// Where a callee parameter's name came from ([`atlas_generate::flows::Named`]'s `whence`), short:
/// `FreeBSD 11 syscalls.master:270`, `FreeBSD 9 rename(2)`, `names`.
fn named_from(whence: &str, trees: &[Tree]) -> String {
    if whence.starts_with("its names entry") {
        return "names".into();
    }
    let Some(rest) = whence.strip_prefix("FreeBSD's ") else {
        return clip(whence, PROSE);
    };
    let (at, of) = rest.split_once(" at ").unwrap_or((rest, ""));
    let of = of.split_once(", ").map_or(of, |(t, _)| t);
    // A page's tree is named as pins.toml's trees are (`FreeBSD 11 @ 5ed7eb0d97ba`); the syscall
    // table's by its commit.
    let tree = match of
        .strip_prefix("FreeBSD ")
        .and_then(|t| t.split_once(" @ "))
    {
        Some((name, _)) => format!("FreeBSD {name}"),
        None => tree(of, trees),
    };
    format!("{tree} {}", place(at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_generate::flows::{proposal_chain, Chain, Hop, Target};
    use serde_json::json;

    const COMMIT: &str = "5ed7eb0d97ba4436218e810f61bd059acba984c2";

    fn trees() -> Vec<Tree> {
        vec![
            Tree {
                name: "11".into(),
                commit: COMMIT.into(),
                dir: std::path::PathBuf::new(),
            },
            Tree {
                name: "9".into(),
                commit: "4e26149e5c0c0000000000000000000000000000".into(),
                dir: std::path::PathBuf::new(),
            },
        ]
    }

    fn hop(callee: &str, to: Target) -> Hop {
        Hop {
            library: "libkernel".into(),
            nid: "n".into(),
            shown: "sceKernelRename".into(),
            position: 0,
            to,
            callee: callee.into(),
            callee_position: 0,
            at: "0xdba".into(),
            bits: None,
            moved: false,
            argument: ", unmoved, an argument because it is below the measured floor 2".into(),
        }
    }

    fn label(source: Value) -> String {
        cite(&source, &trees()).label
    }

    /// Each kind's label, from its fields; its text is the whole source, as generate writes it.
    #[test]
    fn each_kind_of_source_has_a_short_label_and_its_whole_text() {
        let freebsd = json!({"for": ["name", "type"], "kind": "freebsd", "commit": COMMIT,
            "at": "sys/kern/syscalls.master:270"});
        let c = cite(&freebsd, &trees());
        assert_eq!("FreeBSD 11 syscalls.master:270", c.label);
        assert_eq!(atlas_choices::names::describe_source(&freebsd), c.text);
        assert!(c.text.contains(COMMIT), "{}", c.text);
        assert_eq!(vec!["name", "type"], c.parts);
        let page = json!({"for": ["name"], "kind": "freebsd", "commit": COMMIT,
            "at": "lib/libc/sys/rename.2:42"});
        assert_eq!("FreeBSD 11 rename(2)", label(page));
        // Control: a commit no tree pins is shown by its first 12 hex, never whole.
        let unpinned = json!({"kind": "freebsd", "commit": "0123456789abcdef0123456789abcdef01234567",
            "at": "sys/kern/syscalls.master:1"});
        assert_eq!("FreeBSD 0123456789ab syscalls.master:1", label(unpinned));
        assert_eq!(
            "console run 2026-09-27-nonsce1",
            label(json!({"kind": "console-run", "run": "2026-09-27-nonsce1"}))
        );
        assert_eq!(
            "reading libSceTiny.sprx 0x4",
            label(json!({"kind": "reading", "image": "libSceTiny.sprx", "at": "0x4"}))
        );
        assert_eq!(
            "call site libc.sprx 0x10",
            label(json!({"kind": "call-site", "image": "libc.sprx", "at": "0x10"}))
        );
        // ATL-84: a line read in a caller corpus says its title; the control, a library's image
        // above, says none.
        assert_eq!(
            "reading CUSA99999 eboot.bin 0x40",
            label(
                json!({"kind": "reading", "corpus": "cusa-99999", "image": "eboot.bin",
                         "at": "0x40"})
            )
        );
        assert_eq!(
            "call site npxs NPXS99999/eboot.bin 0x44",
            label(
                json!({"kind": "call-site", "corpus": "npxs", "image": "NPXS99999/eboot.bin",
                         "at": "0x44"})
            )
        );
        let fact =
            "returns: a 32-bit write to eax before the ret (ABI-18); the signedness is a choice";
        let m = label(json!({"kind": "measurement", "fact": fact}));
        assert!(
            m.starts_with("measured: returns: a 32-bit") && m.ends_with('…'),
            "{m}"
        );
        assert!(m.chars().count() < fact.chars().count(), "{m}");
        let s = label(
            json!({"kind": "sony-string", "image": "a", "at": "0x1", "text": "open failed: %s"}),
        );
        assert_eq!("Sony string \"open failed: %s\"", s);
    }

    /// An argument-flow chain as abi-core writes it, one hop and two: each callee, then where the
    /// name came from. Control: a chain whose hops say something else is its first words, so the
    /// label is read from the hops and not made up.
    #[test]
    fn a_flow_chain_is_labelled_by_its_hops_as_abi_core_writes_them() {
        let one = Chain {
            hops: vec![hop("syscall 128", Target::Syscall(128))],
        };
        let whence = "FreeBSD's sys/kern/syscalls.master:270 at 5ed7eb0d97ba";
        let chain = proposal_chain(&one.text(), "from", whence);
        assert_eq!(
            "flow → syscall 128 → FreeBSD 11 syscalls.master:270",
            label(json!({"kind": "argument-flow", "chain": chain}))
        );
        let to = Target::Function {
            library: "libkernel".into(),
            nid: "r".into(),
        };
        let two = Chain {
            hops: vec![hop("rename", to), hop("syscall 128", Target::Syscall(128))],
        };
        let page = "FreeBSD's lib/libc/sys/rename.2:42 at FreeBSD 9 @ 4e26149e5c0c, agreeing with \
                    its measurement";
        let chain = proposal_chain(&two.text(), "to", page);
        assert_eq!(
            "flow → rename → syscall 128 → FreeBSD 9 rename(2)",
            label(json!({"kind": "argument-flow", "chain": chain}))
        );
        let names = proposal_chain(
            &one.text(),
            "fd",
            "its names entry, whose name: reading a 0x1",
        );
        assert_eq!(
            "flow → syscall 128 → names",
            label(json!({"kind": "argument-flow", "chain": names}))
        );
        // Control: prose with no hop in it.
        let prose = "the layout is what sceImeParamInit (NID WmYDzdC4EHI, the name verified by \
                     its hash) writes through its first argument";
        let l = label(json!({"kind": "argument-flow", "chain": prose}));
        assert!(
            l.starts_with("flow: the layout is what") && l.ends_with('…'),
            "{l}"
        );
        assert!(!l.contains('→'), "{l}");
    }
}
