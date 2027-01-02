// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A source asked as a form (ps4-abi ABI-136.19): for one part of a function's entry, the sources already
//! on the entry to reuse, and the kinds of clean source that part accepts, each with the choices
//! serve knows — the pinned trees, their pages and their sections, the image and the function's
//! address, the callers, the console runs that called it, the strings the image references — as
//! levels a front end draws without computing any of them. A person's pick is read back here into
//! the source names/ writes ([`Session::source_of`]), each wrong field refused by name. Which kinds
//! a part accepts is check's ([`atlas_choices::names::DOC_KINDS`], [`atlas_choices::names::ARITY_KINDS`]).

use std::path::Path;

use atlas_choices::names::{self, ARITY_KINDS, DOC_KINDS, PROSE_PARTS, SOURCE_KINDS};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::cite::{self, Cited};
use crate::{Session, Sourced};

/// A kind of source as the form offers it: the words a person reads, never the kind's syntax.
const KINDS: &[(&str, &str, &str)] = &[
    ("freebsd", "FreeBSD", "a manual page or syscalls.master"),
    ("reading", "Code I read", "an address in Sony's image"),
    (
        "model-reading",
        "A model's reading",
        "an instruction read by a named model",
    ),
    ("call-site", "A call site", "a caller serve lists"),
    ("console-run", "A console run", "what the console printed"),
    (
        "sony-string",
        "Sony's string",
        "a log or error text in the image",
    ),
    (
        "argument-flow",
        "An argument's path",
        "the chain an argument follows, written out",
    ),
    (
        "measurement",
        "A measurement",
        "a measured fact, for a type",
    ),
];

/// The file of syscalls.master in a tree.
pub const SYSCALLS_MASTER: &str = "sys/kern/syscalls.master";

/// How a console run is made, where none called the function.
pub const NO_RUN: &str =
    "none yet. A run is recorded in hardware/ and read by atlas-cli ingest-klog; the \
                          Experiments tab lists what one would measure.";

/// Whether `part` may cite a source of `kind`: check's rule ([`names::check`]), asked before the
/// person picks.
pub fn accepts(part: &str, kind: &str) -> bool {
    if PROSE_PARTS.contains(&part) {
        return DOC_KINDS.contains(&kind);
    }
    // decision-25: a name in Sony's image backs an error code's name alone, which is written by the
    // errors step's proposal, never through this form.
    // The name of a set's value has its own place for a constant of the system's files.
    if matches!(kind, names::SONY_NAME | names::SONY_CONSTANT) {
        return false;
    }
    // A run shows a model a field's type or a constant's number, never a name.
    if kind == names::MODEL_RUN {
        return matches!(part, "type" | "value");
    }
    match part {
        "arity" => ARITY_KINDS.contains(&kind),
        // The prologue's reading is a measurement (ps4-abi ABI-6), so it may back the variadic.
        "type" | "returns" | "variadic" => true,
        _ => kind != "measurement",
    }
}

/// One choice of a level: what it reads as, and the fields of the pick it sets.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub label: String,
    /// A line more: how a page was matched, the text a section begins with.
    pub detail: Option<String>,
    pub set: Map<String, Value>,
    /// What is asked once this is chosen.
    pub next: Option<Level>,
}

/// A call site the form offers as a ready `call-site` source (ATL-84): as the list labels it, the
/// caller corpus it lies in where it is one (never the system modules'), its image and the call's
/// address. Nothing of the caller's code: the source names where to look, not what is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteOffer {
    pub label: String,
    pub corpus: Option<String>,
    pub image: String,
    pub at: u64,
}

impl SiteOffer {
    /// The fields of the pick it sets.
    pub fn set(&self) -> Map<String, Value> {
        let mut set = Map::new();
        if let Some(c) = &self.corpus {
            set.insert("corpus".into(), json!(c));
        }
        set.insert("image".into(), json!(self.image));
        set.insert("at".into(), json!(format!("{:#x}", self.at)));
        set
    }
}

/// A value a person types where no choice gives it, labelled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Typed {
    pub key: String,
    pub label: String,
    /// The address of the line under the code's cursor gives it, with one key.
    pub cursor: bool,
}

/// One question of a kind: its choices, the one taken unless another is, a value typed instead,
/// and why there is nothing to choose.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    pub label: String,
    pub choices: Vec<Choice>,
    pub picked: usize,
    pub typed: Option<Typed>,
    /// A search of the pinned trees' pages may add one ([`Session::freebsd_page_search`]).
    pub search: bool,
    pub none: Option<String>,
}

impl Level {
    fn of(label: &str, choices: Vec<Choice>) -> Level {
        Level {
            label: label.to_string(),
            choices,
            picked: 0,
            typed: None,
            search: false,
            none: None,
        }
    }

    fn typed(mut self, key: &str, label: impl Into<String>, cursor: bool) -> Level {
        self.typed = Some(Typed {
            key: key.to_string(),
            label: label.into(),
            cursor,
        });
        self
    }

    fn none(mut self, why: impl Into<String>) -> Level {
        if self.choices.is_empty() {
            self.none = Some(why.into());
        }
        self
    }
}

/// A kind the part accepts, and what it asks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KindForm {
    pub kind: String,
    pub label: String,
    pub says: String,
    pub level: Level,
}

/// A source already on the entry, offered with one click: as serve labels it, what it backs, and
/// the pick that writes it again for this part.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reuse {
    pub cited: Cited,
    pub backs: Vec<String>,
    pub set: Map<String, Value>,
}

/// Another part of the entry the same source may back too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Backs {
    /// As a front end sends it back: `returns_doc`, `0.doc` (parameter 0's doc), `arity`.
    pub id: String,
    pub label: String,
    /// The kinds it accepts.
    pub kinds: Vec<String>,
}

/// What the text line of a part asks, where the text is set with its source in one edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TextAsk {
    pub label: String,
    /// Two fields, an error's code and when it is returned.
    pub pair: Option<[String; 2]>,
}

/// The form for the source of `part`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Form {
    pub part: String,
    /// What of a function the part is; `None` for a subject that is no function's, a constant set's
    /// value or binding (ps4-abi ABI-136.21).
    pub what: Option<Sourced>,
    /// `the doc of sceKernelUnlink`.
    pub title: String,
    /// Prose, whose text is set with its source in one edit: what its line asks.
    pub text: Option<TextAsk>,
    pub reuse: Vec<Reuse>,
    pub kinds: Vec<KindForm>,
    pub backs: Vec<Backs>,
}

/// A field of a pick refused, in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldRefusal {
    /// The pick's key it is about (`line`, `at`, `run`), `text`, `kind`, or `None` for the whole.
    pub field: Option<String>,
    pub message: String,
}

impl FieldRefusal {
    pub fn on(field: &str, message: impl Into<String>) -> FieldRefusal {
        FieldRefusal {
            field: Some(field.to_string()),
            message: message.into(),
        }
    }

    pub fn whole(message: impl Into<String>) -> FieldRefusal {
        FieldRefusal {
            field: None,
            message: message.into(),
        }
    }
}

/// What a pick would write: the source, as serve labels it and as the names file writes it, the
/// line it cites quoted; or the field refused.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Checked {
    pub source: Option<Value>,
    pub cited: Option<Cited>,
    /// The names/ line it becomes.
    pub line: Option<String>,
    pub quote: Option<String>,
    pub refused: Option<FieldRefusal>,
}

/// A part of the entry a front end names: `doc`, `0.doc`, `arity`.
pub fn parse_part(id: &str) -> Option<(Sourced, &'static str)> {
    let (what, part) = match id.split_once('.') {
        Some((i, p)) => (Sourced::Param(i.parse().ok()?), p),
        None if id == "arity" => (Sourced::Arity, id),
        None => (Sourced::Function, id),
    };
    let part = crate::workbench::SOURCE_PARTS
        .iter()
        .find(|p| **p == part)?;
    Some((what, part))
}

/// The id [`parse_part`] reads.
pub fn part_id(what: Sourced, part: &str) -> String {
    match what {
        Sourced::Param(i) => format!("{i}.{part}"),
        _ => part.to_string(),
    }
}

/// `file:line`, or the file alone.
fn at_of(file: &str, line: Option<u64>) -> String {
    match line {
        Some(n) => format!("{file}:{n}"),
        None => file.to_string(),
    }
}

/// A pick's string field `key`, trimmed; `None` where it is missing or empty.
fn field<'a>(pick: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    pick.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// How many characters of what follows a section's heading its quote keeps.
const QUOTE: usize = 100;

/// `<file>:<n>  <the line>`; after a section's heading, the words that follow it up to the next
/// section, each macro's name left out.
fn quote_line(file: &str, lines: &[&str], n: usize) -> Option<String> {
    let line = lines.get(n.checked_sub(1)?)?;
    let name = file.rsplit('/').next().unwrap_or(file);
    let mut out = format!("{name}:{n}  {line}");
    if line.starts_with(".Sh") {
        let mut words: Vec<&str> = Vec::new();
        for l in lines.iter().skip(n).take_while(|l| !l.starts_with(".Sh")) {
            let mut w = l.split_whitespace();
            if l.starts_with('.') {
                w.next();
            }
            words.extend(w);
        }
        let text = words.join(" ");
        if !text.is_empty() {
            let cut: String = text.chars().take(QUOTE).collect();
            let more = if text.chars().count() > QUOTE {
                "…"
            } else {
                ""
            };
            out += &format!(" — {cut}{more}");
        }
    }
    Some(out)
}

impl Session {
    fn function_value(&self, nid: &str) -> Option<&Value> {
        self.function_entry(nid)
            .map(|i| &self.lib.names["functions"][i])
    }

    /// The form asking the source of `part` of `what` of the function `nid`; `page`, a
    /// `name(section)` a search found, is offered among the FreeBSD pages. `callers` are the sites
    /// serve lists for it, `(label, image, address)`, or why there are none.
    pub fn source_form(
        &self,
        nid: &str,
        what: Sourced,
        part: &'static str,
        page: Option<&str>,
        callers: Result<Vec<SiteOffer>, String>,
    ) -> Form {
        let name = self
            .function_value(nid)
            .and_then(|f| f["function"].as_str())
            .map(str::to_string)
            .or_else(|| self.known_name(nid).map(|k| k.name.clone()))
            .unwrap_or_else(|| nid.to_string());
        let param_name = |i: usize| {
            self.function_value(nid)
                .and_then(|f| f["params"][i]["name"].as_str())
                .map_or_else(|| format!("argument {i}"), str::to_string)
        };
        let of = match what {
            Sourced::Param(i) => format!("{}'s {part}", param_name(i)),
            Sourced::Arity => "the arity".to_string(),
            _ => format!("the {part}"),
        };
        let text = match (what, part) {
            (_, "doc") => Some(TextAsk {
                label: if matches!(what, Sourced::Param(_)) {
                    "What is it?".into()
                } else {
                    "What does it do?".into()
                },
                pair: None,
            }),
            (_, "returns_doc") => Some(TextAsk {
                label: "What does a success return?".into(),
                pair: None,
            }),
            (_, "errors") => Some(TextAsk {
                label: "An error it returns".into(),
                pair: Some(["error code".into(), "when it is returned".into()]),
            }),
            _ => None,
        };
        let kinds = KINDS
            .iter()
            .filter(|(k, _, _)| accepts(part, k))
            .map(|(kind, label, says)| KindForm {
                kind: kind.to_string(),
                label: label.to_string(),
                says: says.to_string(),
                level: match *kind {
                    "freebsd" => self.freebsd_level(nid, part, page),
                    "reading" => self.reading_level(nid),
                    "model-reading" => Level::of("model", Vec::new()).none(
                        "A model records its source with its choice; reuse one already given.",
                    ),
                    "call-site" => callers_level(&callers),
                    "console-run" => self.runs_level(nid),
                    "sony-string" => self.strings_level(nid, &name),
                    "argument-flow" => Level::of("chain", Vec::new()).typed(
                        "chain",
                        "the chain, hop by hop",
                        false,
                    ),
                    _ => Level::of("fact", Vec::new()).typed("fact", "the measured fact", false),
                },
            })
            .collect();
        Form {
            part: part.to_string(),
            what: Some(what),
            title: format!("{of} of {name}"),
            text,
            reuse: self.reuse(nid, part, &param_name),
            kinds,
            backs: self.backs(nid, what, part, &param_name),
        }
    }

    /// Every source on the function's entry, its parameters and its arity that `part` accepts,
    /// each once.
    fn reuse(&self, nid: &str, part: &str, param_name: &dyn Fn(usize) -> String) -> Vec<Reuse> {
        let Some(f) = self.function_value(nid) else {
            return Vec::new();
        };
        let trees = self.freebsd_trees();
        let mut holders: Vec<(Option<usize>, &Value)> = vec![(None, f)];
        for (i, p) in f["params"].as_array().into_iter().flatten().enumerate() {
            holders.push((Some(i), p));
        }
        if f["arity"].is_object() {
            holders.push((None, &f["arity"]));
        }
        let mut out: Vec<Reuse> = Vec::new();
        for (param, holder) in holders {
            for s in holder["sources"].as_array().into_iter().flatten() {
                let kind = s["kind"].as_str().unwrap_or("");
                if !accepts(part, kind) {
                    continue;
                }
                let Some(set) = pick_of(s) else { continue };
                let backs: Vec<String> = s["for"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(|p| match param {
                        Some(i) => format!("{}'s {p}", param_name(i)),
                        None => p.to_string(),
                    })
                    .collect();
                match out.iter_mut().find(|r| r.set == set) {
                    Some(r) => r.backs.extend(backs),
                    None => out.push(Reuse {
                        cited: cite::cite(s, trees),
                        backs,
                        set,
                    }),
                }
            }
        }
        out
    }

    /// The other parts of the function's entry written now, which the source may back too.
    fn backs(
        &self,
        nid: &str,
        what: Sourced,
        part: &str,
        param_name: &dyn Fn(usize) -> String,
    ) -> Vec<Backs> {
        let Some(f) = self.function_value(nid) else {
            return Vec::new();
        };
        let kinds = |p: &str| -> Vec<String> {
            KINDS
                .iter()
                .filter(|(k, _, _)| accepts(p, k))
                .map(|(k, _, _)| k.to_string())
                .collect()
        };
        let mut out = Vec::new();
        let mut add = |w: Sourced, p: &str, label: String| {
            if (w, p) != (what, part) {
                out.push(Backs {
                    id: part_id(w, p),
                    label,
                    kinds: kinds(p),
                });
            }
        };
        for p in [
            "returns",
            "variadic",
            "doc",
            "returns_doc",
            "errors",
            "freebsd_page",
        ] {
            if f.get(p).is_some() {
                add(Sourced::Function, p, p.to_string());
            }
        }
        for (i, param) in f["params"].as_array().into_iter().flatten().enumerate() {
            for p in ["name", "type", "doc"] {
                if param.get(p).is_some() {
                    add(Sourced::Param(i), p, format!("{}'s {p}", param_name(i)));
                }
            }
        }
        if f["arity"].is_object() {
            add(Sourced::Arity, "arity", "arity".to_string());
        }
        out
    }

    /// The pinned trees, each with its pages: the one matched to the function first, then
    /// syscalls.master, then a page a search found, picked; each page with its sections, or a line
    /// typed.
    fn freebsd_level(&self, nid: &str, part: &str, page: Option<&str>) -> Level {
        let docs = match &self.docs {
            Ok(d) => d,
            Err(why) => return Level::of("tree", Vec::new()).none(why.clone()),
        };
        let matched = self.freebsd_match(nid);
        let record = &self.lib.measured["functions"][nid];
        let syscall = (record["wrapper"]["value"] == true)
            .then(|| record["wrapper"]["syscall"].as_u64())
            .flatten();
        let choices = docs
            .trees
            .iter()
            .map(|tree| {
                let mut pages: Vec<(String, Option<String>, String)> = Vec::new();
                let mut picked = 0;
                if let Some(m) = matched.as_ref().filter(|m| m.commit == tree.commit) {
                    let how = if m.by_person {
                        "matched: yours (freebsd_page)".to_string()
                    } else {
                        format!("matched: {}", m.how)
                    };
                    pages.push((m.reference(), Some(how), m.page.clone()));
                }
                if tree.dir.join(SYSCALLS_MASTER).is_file() {
                    pages.push(("syscalls.master".into(), None, SYSCALLS_MASTER.into()));
                }
                if let Some((n, s)) = page.and_then(atlas_external::page_ref) {
                    for path in atlas_external::freebsd_doc::page_paths(tree, n, s) {
                        let Ok(rel) = path.strip_prefix(&tree.dir) else {
                            continue;
                        };
                        let rel = rel.to_string_lossy().to_string();
                        if let Some(i) = pages.iter().position(|p| p.2 == rel) {
                            picked = i;
                            continue;
                        }
                        picked = pages.len();
                        pages.push((format!("{n}({s})"), Some("searched".into()), rel));
                    }
                }
                let choices: Vec<Choice> = pages
                    .into_iter()
                    .map(|(label, detail, file)| Choice {
                        next: Some(places(&tree.dir, &file, part, syscall)),
                        set: map(json!({"file": file})),
                        label,
                        detail,
                    })
                    .collect();
                let mut level = Level::of("page", choices)
                    .none("no page of this tree: search every page, or pick another tree");
                level.picked = picked;
                level.search = true;
                Choice {
                    label: tree.label.clone(),
                    detail: None,
                    set: map(json!({"commit": tree.commit})),
                    next: Some(level),
                }
            })
            .collect();
        Level::of("tree", choices).none("no FreeBSD tree is read: pins.toml pins none")
    }

    /// The image the function was measured in, then the other firmwares' images of the library,
    /// each with the function's address there; the address typed, or the cursor's.
    fn reading_level(&self, nid: &str) -> Level {
        let mut choices: Vec<Choice> = Vec::new();
        let measured =
            std::iter::once(&self.lib.measured).chain(self.lib.older.iter().map(|(_, d)| d));
        for (i, m) in measured.enumerate() {
            let image = m["image"]["name"].as_str().unwrap_or("").to_string();
            if image.is_empty() || choices.iter().any(|c| c.set["image"] == image.as_str()) {
                continue;
            }
            let firmware = m["image"]["firmware"].as_str().unwrap_or("");
            let address = m["functions"][nid]["address"].as_str().map(str::to_string);
            let mut set = map(json!({"image": image}));
            if let Some(a) = &address {
                set.insert("at".into(), json!(a));
            }
            choices.push(Choice {
                label: format!(
                    "{image} · {firmware}{}",
                    if i == 0 { " (this function's)" } else { "" }
                ),
                detail: address.map(|a| format!("the function's entry is {a}")),
                set,
                next: Some(Level::of("address", Vec::new()).typed("at", "address", true)),
            });
        }
        Level::of("image", choices).none("no image is measured for this library")
    }

    /// The console runs that called the function, oldest first, each with its tags.
    fn runs_level(&self, nid: &str) -> Level {
        let mut choices: Vec<Choice> = Vec::new();
        for call in self.runs_calling(nid) {
            match choices
                .iter_mut()
                .find(|c| c.set["run"] == call.run.as_str())
            {
                Some(c) => {
                    if let Some(d) = c.detail.as_mut() {
                        *d += &format!(", {}", call.tag);
                    }
                }
                None => choices.push(Choice {
                    label: call.run.clone(),
                    detail: Some(format!("{}: {}", call.method, call.tag)),
                    set: map(json!({"run": call.run})),
                    next: None,
                }),
            }
        }
        Level::of("run", choices).none(NO_RUN)
    }

    /// The strings of the image that name the function, as `ps4-abi hints` read them.
    fn strings_level(&self, nid: &str, name: &str) -> Level {
        let choices = self.lib.hints[nid]["strings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| {
                let text = s["string"].as_str()?;
                let image = s["image"].as_str()?;
                let at = s["offset"].as_str().or_else(|| s["at"].as_str())?;
                Some(Choice {
                    label: format!("\"{text}\""),
                    detail: Some(format!("{image} {at}")),
                    set: map(json!({"image": image, "at": at, "text": text})),
                    next: None,
                })
            })
            .collect();
        Level::of("string", choices).none(format!(
            "{name} references no string the hints read: atlas-cli hints reads them"
        ))
    }

    /// What `pick` would write as the source of `part` of `what` (and of `also`, the other parts
    /// of the same entry it names), with the line it cites quoted; or its field refused. `quote`
    /// quotes an address of the code shown.
    pub fn source_of(
        &self,
        part: &str,
        also: &[String],
        pick: &Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> Result<(Value, Option<String>), FieldRefusal> {
        let kind = field(pick, "kind").unwrap_or("");
        let Some((kind, keys)) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind) else {
            return Err(FieldRefusal::on(
                "kind",
                "how do you know? pick what you read it from",
            ));
        };
        if !accepts(part, kind) {
            return Err(FieldRefusal::on(
                "kind",
                format!(
                    "the {part} cannot cite {}: {}",
                    KINDS
                        .iter()
                        .find(|(k, _, _)| k == kind)
                        .map_or(*kind, |(_, l, _)| l),
                    if PROSE_PARTS.contains(&part) {
                        "a call site backs a name or a type, never prose"
                    } else {
                        "check refuses it"
                    }
                ),
            ));
        }
        for other in also {
            let Some((_, p)) = parse_part(other) else {
                return Err(FieldRefusal::on(
                    "also",
                    format!("{other:?} is no part of the entry"),
                ));
            };
            if !accepts(p, kind) {
                return Err(FieldRefusal::on(
                    "also",
                    format!("the {p} cannot cite a {kind} source: leave it out"),
                ));
            }
        }
        let mut source = Map::new();
        let mut parts = vec![Value::from(part)];
        parts.extend(
            also.iter()
                .map(|a| Value::from(a.rsplit('.').next().unwrap_or(a))),
        );
        source.insert("for".into(), Value::Array(parts));
        source.insert("kind".into(), json!(kind));
        let mut quoted = None;
        if *kind == "freebsd" {
            let (at, q) = self.freebsd_at(pick)?;
            source.insert("commit".into(), json!(field(pick, "commit").unwrap_or("")));
            source.insert("at".into(), json!(at));
            quoted = q;
        } else {
            for key in *keys {
                let Some(v) = field(pick, key) else {
                    let what = match *key {
                        "at" => "the address",
                        "run" => "a run",
                        "text" => "the string",
                        "image" => "the image",
                        other => other,
                    };
                    return Err(FieldRefusal::on(key, format!("pick {what}")));
                };
                source.insert(
                    (*key).into(),
                    if *key == "insn" {
                        pick[*key].clone()
                    } else {
                        json!(v)
                    },
                );
            }
            // ATL-84: a reading or a call site in a caller corpus names it.
            if let Some(c) = field(pick, "corpus").filter(|_| names::CORPUS_KINDS.contains(kind)) {
                if !names::is_corpus_id(c) {
                    return Err(FieldRefusal::on(
                        "corpus",
                        format!("{c:?} is no corpus: the store's id of one, cusa-05952 or npxs"),
                    ));
                }
                if !source["image"]
                    .as_str()
                    .is_some_and(names::is_image_below_corpus)
                {
                    return Err(FieldRefusal::on(
                        "image",
                        "a corpus's image is its path below the corpus's root: eboot.bin",
                    ));
                }
                source.insert("corpus".into(), json!(c));
            }
        }
        if let Some(at) = source
            .get("at")
            .and_then(Value::as_str)
            .filter(|_| *kind != "freebsd")
        {
            let hex = at.strip_prefix("0x").unwrap_or("");
            let Ok(address) = u64::from_str_radix(hex, 16) else {
                return Err(FieldRefusal::on(
                    "at",
                    format!("{at:?} is not an address: 0x followed by hex digits"),
                ));
            };
            // The code shown is the library's: a line of a corpus's is not quoted from it.
            if *kind == "reading" && !source.contains_key("corpus") {
                quoted = quote(address);
            }
        }
        if *kind == "console-run" {
            let run = field(pick, "run").unwrap_or("");
            if !self.console_runs().iter().any(|r| r == run) {
                return Err(FieldRefusal::on(
                    "run",
                    format!(
                        "no run {run} in {}: pick one of the runs listed",
                        atlas_format::runs::shown_dir(&self.lib.platform)
                    ),
                ));
            }
        }
        Ok((Value::Object(source), quoted))
    }

    /// A FreeBSD pick's `at`, the file and its line checked against the pinned tree, and the line
    /// quoted.
    fn freebsd_at(
        &self,
        pick: &Map<String, Value>,
    ) -> Result<(String, Option<String>), FieldRefusal> {
        let commit = field(pick, "commit").unwrap_or("");
        // The trees the descriptions were read from, else a tree pins.toml pins, as a constant
        // set's family is read from it (ps4-abi decision-41).
        let read = self.docs.as_ref().ok().and_then(|docs| {
            docs.trees
                .iter()
                .find(|t| !commit.is_empty() && t.commit == commit)
                .map(|t| (t.dir.clone(), t.label.clone()))
        });
        let pinned = || {
            self.tools()
                .settings()
                .ok()?
                .trees
                .iter()
                .find(|t| !commit.is_empty() && t.commit == commit)
                .and_then(|t| Some((t.checkout().ok()?.to_path_buf(), t.label())))
        };
        let (dir, label) = read
            .or_else(pinned)
            .ok_or_else(|| FieldRefusal::on("commit", "pick a pinned tree"))?;
        let tree = FoundTree { dir, label };
        let file = field(pick, "file").ok_or_else(|| FieldRefusal::on("file", "pick a page"))?;
        if file.split('/').any(|c| c == "..") || Path::new(file).is_absolute() {
            return Err(FieldRefusal::on(
                "file",
                "a page of the tree, by its path in it",
            ));
        }
        let text = tree_text(&tree.dir, file).ok_or_else(|| {
            FieldRefusal::on("file", format!("{file} is no file of {}", tree.label))
        })?;
        let lines: Vec<&str> = text.lines().collect();
        let name = file.rsplit('/').next().unwrap_or(file);
        let line = match pick.get("line") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let n = v
                    .as_u64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                    .filter(|n| *n >= 1)
                    .ok_or_else(|| FieldRefusal::on("line", format!("{v} is not a line number")))?;
                if n as usize > lines.len() {
                    return Err(FieldRefusal::on(
                        "line",
                        format!(
                            "{name} has {} lines: pick a section above, or a line within them",
                            lines.len()
                        ),
                    ));
                }
                Some(n)
            }
        };
        let quote = line.and_then(|n| quote_line(file, &lines, n as usize));
        Ok((at_of(file, line), quote))
    }

    /// What [`Self::source_of`] answers, as the form shows it.
    pub fn check_pick(
        &self,
        part: &str,
        also: &[String],
        pick: &Map<String, Value>,
        quote: &dyn Fn(u64) -> Option<String>,
    ) -> Checked {
        match self.source_of(part, also, pick, quote) {
            Ok((source, quoted)) => Checked {
                cited: Some(cite::cite(&source, self.freebsd_trees())),
                line: Some(names::source_line(&source)),
                source: Some(source),
                quote: quoted,
                refused: None,
            },
            Err(r) => Checked {
                source: None,
                cited: None,
                line: None,
                quote: None,
                refused: Some(r),
            },
        }
    }
}

mod annotation;
mod constant;

pub use annotation::*;
pub use constant::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// A run backs a model's type alone. The control is a person's run, which may back a name.
    #[test]
    fn a_models_run_is_offered_for_a_type_and_a_number_alone() {
        let parts = [
            "type", "value", "name", "binding", "returns", "arity", "doc", "variadic",
        ];
        let run = parts.map(|part| accepts(part, names::MODEL_RUN));
        assert_eq!(run, [true, true, false, false, false, false, false, false]);
        assert!(accepts("name", "console-run"));
    }
}
