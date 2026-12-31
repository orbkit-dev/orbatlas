// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The findings (ps4-abi doc-5 §7.3).

use super::*;

/// What a findings line is, which a front end shows by colour and mark (ps4-abi doc-5 §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Heading,
    Measured,
    Sourced,
    Unsourced,
    Unknown,
    Dim,
    Plain,
}

/// Which part of a layout's findings a line is in: what the steps of the layout read to show each
/// step only the lines that bear on it (ps4-abi ABI-136.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    #[default]
    Progress,
    /// The extent, what was reached, a console's size and read floor.
    Extent,
    Accesses,
    /// The same layout elsewhere: bound, or one object with it.
    Same,
    /// Where the function passes the pointer on.
    CarriedOn,
    /// Where the fields' contents go, and the log strings printing them.
    Contents,
    /// What callers wrote before the call.
    Callers,
    Freebsd,
}

/// One findings line, and where going from it leads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub text: String,
    pub tone: Tone,
    pub go: Option<Go>,
    /// The access it is, an index of [`Model::accesses`].
    pub access: Option<usize>,
    /// The part of the findings it is in.
    pub part: Part,
    /// The byte it is about, where it is about one.
    pub offset: Option<u64>,
}

pub(crate) fn item(text: impl Into<String>, tone: Tone) -> Item {
    Item {
        text: text.into(),
        tone,
        go: None,
        access: None,
        part: Part::Progress,
        offset: None,
    }
}

/// The lines of `out` from `from` on marked as in `part`.
pub(crate) fn mark(out: &mut [Item], from: usize, part: Part) {
    for i in out.iter_mut().skip(from) {
        i.part = part;
    }
}

/// `i` about byte `offset`.
pub(crate) fn at(mut i: Item, offset: Option<u64>) -> Item {
    i.offset = offset;
    i
}

pub(crate) fn heading(text: &str) -> Item {
    item(format!("── {text} "), Tone::Heading)
}

pub(crate) fn going(text: String, go: Option<Go>) -> Item {
    Item {
        go,
        ..item(text, Tone::Plain)
    }
}

/// The findings of layout `m`: its progress, its extent and how it was measured, a console's size and
/// read floor beside the image's, every access, the same layout elsewhere, the flows carrying the
/// pointer on, the fields' contents, what callers wrote, and FreeBSD's layout where it agrees.
pub fn findings(session: &Session, marks: &Marks, m: &Model, proposal: &Proposal) -> Vec<Item> {
    let measured = session.measured();
    let key = &m.keys[0];
    let record = &measured["structures"][key];
    let mut out = Vec::new();
    // ps4-abi ABI-105: how complete it is, and what could still establish each missing element.
    if let Some(entry) = marks.layout_progress(key, None) {
        let mut lines = marks::progress_lines(entry).into_iter();
        if let Some(first) = lines.next() {
            out.push(heading(&format!("progress — {first}")));
        }
        for line in lines {
            out.push(item(format!("  {line}"), Tone::Dim));
        }
    }
    let mut extent = extent_items(record);
    extent.extend(read_items(m));
    part(&mut out, Part::Extent, extent);
    part(&mut out, Part::Accesses, access_items(session, m));
    part(&mut out, Part::Same, same_items(session, m, key));
    part(&mut out, Part::CarriedOn, carried_items(session, record));
    part(&mut out, Part::Contents, contents_items(session, m));
    part(&mut out, Part::Callers, caller_items(measured, m));
    part(&mut out, Part::Freebsd, freebsd_items(m, proposal));
    out
}

/// `items` added to `out`, each marked as `p`.
pub(crate) fn part(out: &mut Vec<Item>, p: Part, items: Vec<Item>) {
    let from = out.len();
    out.extend(items);
    mark(out, from, p);
}

/// The extent and how it was measured, how far any access reached, and a console's size and read
/// floor beside the image's.
pub(crate) fn extent_items(record: &Value) -> Vec<Item> {
    let mut out = Vec::new();
    let size = &record["write_extent"];
    let image = if record["image_write_extent"].is_object() {
        &record["image_write_extent"]
    } else if size["console"].is_string() {
        &Value::Null
    } else {
        size
    };
    out.push(item(
        format!(
            "extent   {}",
            match image["bytes"].as_u64() {
                Some(b) => format!(
                    "{b} B · {} ({})",
                    method_word(image),
                    image["task"].as_str().unwrap_or("no task")
                ),
                None => "none: nothing was seen written, so only opaque may be declared".into(),
            }
        ),
        Tone::Measured,
    ));
    // ps4-abi ABI-151: how far any access reached, reads included: a lower bound, never the size.
    if let Some(reach) = names::access_extent(record) {
        out.push(item(
            format!(
                "accessed {reach} B · {} ({}): a lower bound, never the size",
                method_word(&record["access_extent"]),
                record["access_extent"]["task"]
                    .as_str()
                    .unwrap_or("no task")
            ),
            Tone::Measured,
        ));
    }
    // A console's exact size, beside the image's; where they disagree, neither is taken.
    match (size["console"].as_str(), size["bytes"].as_u64()) {
        (Some(runs), Some(exact)) => {
            out.push(item(
                format!("console  {exact} B exact · {}", method_word(size)),
                Tone::Measured,
            ));
            out.push(item(format!("         {runs}"), Tone::Dim));
            if let Some(input) = atlas_format::hardware::input_said(size) {
                out.push(item(format!("         {input}"), Tone::Dim));
            }
            if let Some(e) = image["bytes"].as_u64() {
                out.push(agreement(
                    e <= exact,
                    e == exact,
                    format!("image {e} B, a floor, within the console's {exact} B"),
                    format!("image {e} B > console {exact} B: they disagree, neither taken"),
                ));
            }
        }
        _ => out.push(item(
            "console  — no console run measured this layout",
            Tone::Dim,
        )),
    }
    if let Some(floor) = record["console_read_floor"]["bytes"].as_u64() {
        out.push(item(
            format!(
                "read     ≥ {floor} B read on a console ({}): a floor on reads, not a size",
                record["console_read_floor"]["task"]
                    .as_str()
                    .unwrap_or("no task")
            ),
            Tone::Measured,
        ));
        let exact = size["console"]
            .is_string()
            .then(|| size["bytes"].as_u64())
            .flatten();
        match (exact, image["bytes"].as_u64()) {
            (Some(exact), _) => out.push(agreement(
                floor <= exact,
                floor == exact,
                format!("reads within the console's exact {exact} B"),
                format!("reads {floor} B > console {exact} B: they disagree, neither taken"),
            )),
            (None, Some(e)) if e != floor => out.push(item(
                format!(
                    "         ≠ image {e} B: they measure different things, neither is the size"
                ),
                Tone::Unknown,
            )),
            _ => {}
        }
    }
    out
}

/// Every access, each going to the code at its instruction.
pub(crate) fn access_items(session: &Session, m: &Model) -> Vec<Item> {
    let mut out = Vec::new();
    out.push(heading(
        "accesses — each goes to the code at its instruction",
    ));
    if m.accesses.is_empty() {
        out.push(item("  none measured through this layout", Tone::Dim));
    }
    for (i, a) in m.accesses.iter().enumerate() {
        let tag = if m.keys.len() > 1 {
            format!(" [{}]", a.key + 1)
        } else {
            String::new()
        };
        let what = match (a.kind, a.clear) {
            (_, true) => "▒ clear",
            (Kind::Write, _) => "W value",
            (Kind::Zero, _) => "0 zero ",
            (Kind::Read, _) => "R read ",
        };
        out.push(Item {
            go: Some(a.go(session, m)),
            access: Some(i),
            offset: Some(a.offset),
            ..item(
                format!(
                    " +{:<4} {:>3} B {what} {}{tag}  ⏎",
                    a.offset,
                    a.width,
                    a.said.as_ref().unwrap_or(&a.at)
                ),
                Tone::Measured,
            )
        });
    }
    for known in &m.known {
        let tone = match known.proved {
            Some(_) => Tone::Measured,
            None => Tone::Dim,
        };
        for (i, line) in known.lines().into_iter().enumerate() {
            let line = format!("{} {line}", if i == 0 { "" } else { "     " });
            let tone = if i == 0 { tone } else { Tone::Dim };
            out.push(at(item(line, tone), Some(known.offset)));
        }
    }
    if !m.unplaced.is_empty() {
        out.push(item(
            "  in an array inside, whose index the code does not name: evidence of no field",
            Tone::Dim,
        ));
    }
    for a in &m.unplaced {
        out.push(Item {
            go: Some(a.go(session, m)),
            offset: Some(a.offset),
            ..item(
                format!(" +{:<4} {:>3} B {}, {}  ⏎", a.offset, a.width, a.word(), {
                    a.said.as_ref().unwrap_or(&a.at)
                }),
                Tone::Dim,
            )
        });
    }
    out
}

/// What the size is where only the code was read reaching that far, and what of the pointer was
/// not followed where the reading gives none.
fn read_items(m: &Model) -> Vec<Item> {
    let said = m.extent_said.iter();
    let said = said.map(|said| item(format!("read     {said}"), Tone::Measured));
    let handed = m.lengths.iter();
    said.chain(handed.map(|l| item(format!("handed   {l}"), Tone::Dim)))
        .collect()
}

/// The same layout elsewhere: the layouts bound with it, and those one object is passed to.
pub(crate) fn same_items(session: &Session, m: &Model, key: &str) -> Vec<Item> {
    let measured = session.measured();
    let library = session.library().to_string();
    let record = &measured["structures"][key];
    let mut out = Vec::new();
    out.push(heading("same layout — each goes to its function"));
    let mut same = 0;
    if m.keys.len() > 1 {
        out.push(item(format!("  [1] this layout: {key}"), Tone::Plain));
    }
    for (k, other) in m.keys.iter().enumerate().skip(1) {
        let nid = measured["structures"][other]["from"]["function_nid"]
            .as_str()
            .unwrap_or("");
        out.push(going(
            format!(
                "  [{}] bound: {other} · {}  ⏎",
                k + 1,
                function_name(session, nid)
            ),
            Some(Go::Function {
                library: library.clone(),
                nid: nid.to_string(),
            }),
        ));
        same += 1;
    }
    for w in record["shared_objects"]["with"]
        .as_array()
        .into_iter()
        .flatten()
    {
        let other = w["key"].as_str().unwrap_or("");
        let nid = measured["structures"][other]["from"]["function_nid"]
            .as_str()
            .unwrap_or("");
        let bound = if m.keys.iter().any(|k| k == other) {
            " (bound)"
        } else {
            ""
        };
        out.push(going(
            format!(
                "  one object with {other}{bound} · {} · {} site(s), e.g. {}  ⏎",
                function_name(session, nid),
                w["sites"],
                w["call_sites"][0]["caller"].as_str().unwrap_or("?")
            ),
            (!nid.is_empty()).then(|| Go::Function {
                library: library.clone(),
                nid: nid.to_string(),
            }),
        ));
        same += 1;
    }
    if same == 0 {
        out.push(item("  (none found)", Tone::Dim));
    }
    out
}

/// Where the function passes the pointer on (ps4-abi ABI-53).
pub(crate) fn carried_items(session: &Session, record: &Value) -> Vec<Item> {
    let measured = session.measured();
    let library = session.library().to_string();
    let mut out = Vec::new();
    // ps4-abi ABI-53: where the function passes this pointer on.
    let from = &record["from"];
    let (nid, arg) = (
        from["function_nid"].as_str().unwrap_or(""),
        from["arg"].as_u64(),
    );
    let edges: Vec<&Value> = measured["functions"][nid]["flows"]["edges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["position"].as_u64() == arg && arg.is_some())
        .collect();
    if !edges.is_empty() {
        out.push(heading("carried on — the pointer passed to"));
        for e in edges {
            let callee = e["nids"][0].as_str().unwrap_or("");
            let to = e["to"].as_str().unwrap_or("");
            let target = match to {
                "syscall" => format!("syscall {}", e["syscall"]),
                _ if !callee.is_empty() => function_name(session, callee),
                _ => e["target"].as_str().unwrap_or("?").to_string(),
            };
            let go = callee_go(&library, to, e["library"].as_str(), callee);
            let moved = if e["moved"] == false {
                " · still in its register, not proved passed"
            } else {
                ""
            };
            out.push(going(
                format!(
                    "  arg{} → {target} #{} at {} ({to}){moved}{}",
                    arg.unwrap_or(0),
                    e["callee_position"],
                    e["at"].as_str().unwrap_or("?"),
                    if go.is_some() { "  ⏎" } else { "" }
                ),
                go,
            ));
        }
    }
    out
}

/// Where the fields' contents go, and the strings printing them (ps4-abi ABI-77).
pub(crate) fn contents_items(session: &Session, m: &Model) -> Vec<Item> {
    let measured = session.measured();
    let library = session.library().to_string();
    let mut out = Vec::new();
    // ps4-abi ABI-77: where the fields' contents go, and the strings printing them.
    let mut contents: Vec<Item> = Vec::new();
    for key in &m.keys {
        let record = &measured["structures"][key];
        for e in record["field_flows"]["edges"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let to = e["to"].as_str().unwrap_or("");
            let callee = match to {
                "internal" => e["nids"][0].as_str(),
                "import" => e["nid"].as_str(),
                _ => None,
            }
            .unwrap_or("");
            let target = match to {
                "syscall" => format!("syscall {}", e["nr"]),
                _ if !callee.is_empty() => function_name(session, callee),
                _ => e["target"].as_str().unwrap_or("?").to_string(),
            };
            let go = callee_go(&library, to, e["library"].as_str(), callee);
            contents.push(at(
                going(
                    format!(
                        "  +{} {} B → {target} #{} at {} ({to}){}",
                        e["offset"],
                        e["width"],
                        e["callee_position"],
                        e["at"].as_str().unwrap_or("?"),
                        if go.is_some() { "  ⏎" } else { "" }
                    ),
                    go,
                ),
                e["offset"].as_u64(),
            ));
        }
        for l in record["field_logs"]["logs"]
            .as_array()
            .into_iter()
            .flatten()
        {
            contents.push(at(
                item(
                    format!(
                        "  +{} {} B printed as {} at {}: {:?}",
                        l["offset"],
                        l["width"],
                        l["word"].as_str().unwrap_or("(no word)"),
                        l["at"].as_str().unwrap_or("?"),
                        l["string"].as_str().unwrap_or("")
                    ),
                    Tone::Measured,
                ),
                l["offset"].as_u64(),
            ));
        }
    }
    if !contents.is_empty() {
        out.push(heading("the fields' contents — passed to, printed by"));
        out.extend(contents);
    }
    out
}

/// What callers wrote before the call (ps4-abi ABI-24): never a size.
pub(crate) fn caller_items(measured: &Value, m: &Model) -> Vec<Item> {
    let mut out = Vec::new();
    let callers: Vec<(String, Option<u64>)> = m
        .keys
        .iter()
        .flat_map(|k| {
            measured["structures"][k]["caller_writes"]["writes"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| {
                    (
                        format!(
                            "  +{} {} B at {} site(s){}",
                            w["offset"],
                            w["width"],
                            w["sites"],
                            if w["import_value"] == true {
                                " · an imported address"
                            } else {
                                ""
                            }
                        ),
                        w["offset"].as_u64(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect();
    if !callers.is_empty() {
        out.push(heading(
            "written by callers before the call (ABI-24) — never a size",
        ));
        for (c, offset) in callers.into_iter().take(8) {
            out.push(at(item(c, Tone::Measured), offset));
        }
    }
    out
}

/// Where a flow's callee leads: an internal function of `library`, or an import of another.
pub(crate) fn callee_go(
    library: &str,
    to: &str,
    imported: Option<&str>,
    callee: &str,
) -> Option<Go> {
    match (to, imported) {
        ("internal", _) if !callee.is_empty() => Some(Go::Function {
            library: library.to_string(),
            nid: callee.to_string(),
        }),
        ("import", Some(lib)) if !callee.is_empty() => Some(Go::Function {
            library: lib.to_string(),
            nid: callee.to_string(),
        }),
        _ => None,
    }
}

/// A console's number beside another: `=` agree, `≤` within, `⚠` they disagree.
pub(crate) fn agreement(agrees: bool, equal: bool, within: String, disagree: String) -> Item {
    match (agrees, equal) {
        (true, true) => item("         = they agree", Tone::Sourced),
        (true, false) => item(format!("         ≤ {within}"), Tone::Sourced),
        (false, _) => item(format!("         ⚠ {disagree}"), Tone::Unsourced),
    }
}

/// How a size was measured, in a few words: `write extent`, `console, two fills`.
pub fn method_word(size: &Value) -> String {
    let method = size["method"].as_str().unwrap_or("");
    let short: String = method
        .split([':', '.', ';'])
        .next()
        .unwrap_or("")
        .chars()
        .take(40)
        .collect();
    if short.is_empty() {
        "method not recorded".into()
    } else {
        short
    }
}

/// FreeBSD's layout (ps4-abi decision-20): shown only where every access agrees with the header, each
/// member marked by the access that agrees with it.
pub(crate) fn freebsd_items(m: &Model, proposal: &Proposal) -> Vec<Item> {
    let mut out = Vec::new();
    match proposal {
        Ok((layout, fields)) => {
            out.push(heading(&format!(
                "FreeBSD proposes struct {} — taking it writes it with its sources",
                layout.tag
            )));
            out.push(item(
                format!(
                    "  {} at {}, every access agrees (decision-20)",
                    layout.at(layout.line),
                    layout.tree
                ),
                Tone::Dim,
            ));
            for f in fields {
                let Some((o, e)) = span(f) else {
                    continue;
                };
                let exact = m
                    .accesses
                    .iter()
                    .any(|a| a.is_boundary() && a.offset == o && a.end() == e);
                let inside = m.accesses.iter().any(|a| a.offset <= o && e <= a.end());
                let mark = if exact {
                    "● an access is this member"
                } else if inside {
                    "▒ within an access, no boundary measured"
                } else {
                    "· no access reached it"
                };
                out.push(at(
                    item(
                        format!(
                            "  +{o:<4} {} {}  {mark}",
                            f["type"].as_str().unwrap_or("?"),
                            f["name"].as_str().unwrap_or("?")
                        ),
                        Tone::Measured,
                    ),
                    Some(o),
                ));
            }
        }
        Err(crate::LayoutRefusal::NoPrototype | crate::LayoutRefusal::NotPinned) => {}
        Err(why) => {
            out.push(heading("FreeBSD proposes nothing"));
            out.push(item(format!("  {why}"), Tone::Dim));
        }
    }
    out
}
