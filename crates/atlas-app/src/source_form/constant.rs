// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A constant set's value or binding (ps4-abi ABI-136.21, decision-41).

use super::*;

/// The parts of a constant set a source backs: a person's value, and a binding.
pub const CONSTANT_PARTS: &[&str] = &["value", "binding"];

/// The kinds a constant set's value or binding may cite: every clean kind but a measurement, which
/// names nothing (`constant_sets::check`); an argument's path and Sony's string ask what this
/// screen does not know, so they are left to the function view.
pub(crate) const CONSTANT_KINDS: &[&str] = &[
    "freebsd",
    "reading",
    "model-reading",
    "call-site",
    "console-run",
];

impl Session {
    /// The form asking the source of `part` (`value` or `binding`) of the constant set `set`: the
    /// same [`Form`] a function's part is asked in, its kinds, levels and reuse chips from what the
    /// session knows of the set — the pinned trees and the set's own header, its #define lines to
    /// cite; the library's images; the call sites that pass its values; the console runs; and the
    /// sources already on the set's values and bindings.
    pub fn constant_source_form(&self, set: &str, part: &str) -> Result<Form, String> {
        if !CONSTANT_PARTS.contains(&part) {
            return Err(format!(
                "{part:?} is no part of a set a source backs: value or binding"
            ));
        }
        let names = self.names();
        // A set not made yet has a form too: the one a dialog that makes it asks (ATL-15).
        let entry = names
            .get("constants")
            .and_then(Value::as_array)
            .and_then(|l| l.iter().find(|e| e["set"] == set))
            .unwrap_or(&Value::Null);
        let kinds = KINDS
            .iter()
            .filter(|(k, _, _)| CONSTANT_KINDS.contains(k) && accepts(part, k))
            .map(|(kind, label, says)| KindForm {
                kind: kind.to_string(),
                label: label.to_string(),
                says: says.to_string(),
                level: match *kind {
                    "freebsd" => constant_freebsd_level(self.tools(), entry),
                    "reading" => self.image_level(),
                    "model-reading" => Level::of("model", Vec::new()).none(
                        "A model records its source with its choice; reuse one already given.",
                    ),
                    "call-site" => callers_level(&Ok(self.constant_sites(set))),
                    _ => self.all_runs_level(),
                },
            })
            .collect();
        Ok(Form {
            part: part.to_string(),
            what: None,
            title: match part {
                "value" => format!("a value of the set {set}"),
                _ => format!("the binding of the set {set}"),
            },
            text: None,
            reuse: self.constant_reuse(set, part),
            kinds,
            backs: Vec::new(),
        })
    }

    /// ATL-85: the form asking the source of a value of a type of one's own made from a step of
    /// the function `nid`, the set not made yet: a value's form ([`Self::constant_source_form`]),
    /// its call sites the function's (`callers`: its callers', a caller corpus's with its corpus).
    pub fn own_value_source_form(
        &self,
        nid: &str,
        callers: Result<Vec<SiteOffer>, String>,
    ) -> Result<Form, String> {
        let mut form = self.constant_source_form("", "value")?;
        let name = crate::layouts::function_name(self, nid);
        form.title = format!("a value of a type of its own of {name}");
        for k in form.kinds.iter_mut().filter(|k| k.kind == "call-site") {
            k.level = callers_level(&callers);
        }
        Ok(form)
    }

    /// The library's measured images, the address typed.
    pub(crate) fn image_level(&self) -> Level {
        let mut choices: Vec<Choice> = Vec::new();
        let measured =
            std::iter::once(&self.lib.measured).chain(self.lib.older.iter().map(|(_, d)| d));
        for m in measured {
            let image = m["image"]["name"].as_str().unwrap_or("").to_string();
            if image.is_empty() || choices.iter().any(|c| c.set["image"] == image.as_str()) {
                continue;
            }
            let firmware = m["image"]["firmware"].as_str().unwrap_or("");
            choices.push(Choice {
                label: format!("{image} · {firmware}"),
                detail: None,
                set: map(json!({"image": image})),
                next: Some(Level::of("address", Vec::new()).typed("at", "address", false)),
            });
        }
        Level::of("image", choices).none("no image is measured for this library")
    }

    /// Every console run in hardware/.
    pub(crate) fn all_runs_level(&self) -> Level {
        let choices = self
            .console_runs()
            .into_iter()
            .map(|run| Choice {
                set: map(json!({"run": run})),
                label: run,
                detail: None,
                next: None,
            })
            .collect();
        Level::of("run", choices).none(NO_RUN)
    }

    /// The call sites that pass a constant to an argument `set` is bound to, `(label, image, at)`.
    pub(crate) fn constant_sites(&self, set: &str) -> Vec<SiteOffer> {
        let mut out: Vec<SiteOffer> = Vec::new();
        for (nid, record) in self.lib.measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
        {
            for a in record["call_constants"]["arguments"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let Some(position) = a["position"].as_u64() else {
                    continue;
                };
                let bound = crate::constants::bound_set(self, nid, position as usize);
                if bound.as_deref() != Some(set) {
                    continue;
                }
                for v in a["values"].as_array().into_iter().flatten() {
                    for s in v["sites"].as_array().into_iter().flatten() {
                        let id = s["id"].as_str().unwrap_or("");
                        let mut parts = id.split(':');
                        let (Some(image), _, Some(at)) = (parts.next(), parts.next(), parts.next())
                        else {
                            continue;
                        };
                        let Some(at) = u64::from_str_radix(at.trim_start_matches("0x"), 16).ok()
                        else {
                            continue;
                        };
                        let label = format!(
                            "{id} passes {} to argument {position}",
                            v["value"].as_str().unwrap_or("?")
                        );
                        if !out.iter().any(|o| o.label == label) {
                            out.push(SiteOffer {
                                label,
                                corpus: None,
                                image: image.to_string(),
                                at,
                            });
                        }
                    }
                }
            }
        }
        out
    }

    /// Every source on the set's values and bindings that `part` accepts, each once.
    pub(crate) fn constant_reuse(&self, set: &str, part: &str) -> Vec<Reuse> {
        let names = self.names();
        let trees = self.freebsd_trees();
        let mut holders: Vec<(String, &Value)> = Vec::new();
        if let Some(entry) = names
            .get("constants")
            .and_then(Value::as_array)
            .and_then(|l| l.iter().find(|e| e["set"] == set))
        {
            for v in entry["values"].as_array().into_iter().flatten() {
                holders.push((v["name"].as_str().unwrap_or("a value").to_string(), v));
            }
        }
        for b in names
            .get("bindings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|b| b["set"] == set)
        {
            holders.push(("a binding".into(), b));
        }
        let mut out: Vec<Reuse> = Vec::new();
        for (backs, holder) in holders {
            for s in holder["sources"].as_array().into_iter().flatten() {
                let kind = s["kind"].as_str().unwrap_or("");
                if !CONSTANT_KINDS.contains(&kind) || !accepts(part, kind) {
                    continue;
                }
                let Some(set) = pick_of(s) else { continue };
                match out.iter_mut().find(|r| r.set == set) {
                    Some(r) => r.backs.push(backs.clone()),
                    None => out.push(Reuse {
                        cited: cite::cite(s, trees),
                        backs: vec![backs.clone()],
                        set,
                    }),
                }
            }
        }
        out
    }
}

/// The pinned trees, each with the set's own header where it takes a family of that tree, its
/// #define lines to cite; a header typed otherwise.
pub(crate) fn constant_freebsd_level(tools: &crate::settings::Tools, entry: &Value) -> Level {
    let trees = tools
        .settings()
        .map(|s| s.trees.clone())
        .unwrap_or_default();
    let from = &entry["from"];
    let choices = trees
        .iter()
        .map(|t| {
            let mut headers = Vec::new();
            if from["tree"].as_str() == Some(t.name.as_str()) {
                if let (Some(header), Some(prefix), Ok(dir)) = (
                    from["header"].as_str(),
                    from["prefix"].as_str(),
                    t.checkout(),
                ) {
                    headers.push(Choice {
                        label: header.to_string(),
                        detail: Some(format!("the set's family, {prefix}*")),
                        set: map(json!({"file": header})),
                        next: Some(define_lines(dir, header, prefix)),
                    });
                }
            }
            Choice {
                label: t.label(),
                detail: None,
                set: map(json!({"commit": t.commit})),
                next: Some(Level::of("header", headers).typed(
                    "file",
                    "or a file of the tree, by its path in it",
                    false,
                )),
            }
        })
        .collect();
    Level::of("tree", choices).none("no FreeBSD tree is pinned")
}

/// The #define lines of `header` whose names begin with `prefix`, each a choice; a line typed.
pub(crate) fn define_lines(root: &Path, header: &str, prefix: &str) -> Level {
    let text = tree_text(root, header).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let choices = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            let l = l.trim_start();
            l.strip_prefix('#')
                .map(str::trim_start)
                .and_then(|l| l.strip_prefix("define"))
                .is_some_and(|r| r.trim_start().starts_with(prefix))
        })
        .map(|(i, l)| Choice {
            label: l.split_whitespace().nth(1).unwrap_or("").to_string(),
            detail: quote_line(header, &lines, i + 1),
            set: map(json!({"line": i + 1})),
            next: None,
        })
        .collect();
    let name = header.rsplit('/').next().unwrap_or(header);
    Level::of("where", choices).typed(
        "line",
        format!("or a line of {name} (1–{})", lines.len()),
        false,
    )
}

/// The sites serve lists for the function, as choices.
pub(crate) fn callers_level(callers: &Result<Vec<SiteOffer>, String>) -> Level {
    match callers {
        Err(why) => Level::of("caller", Vec::new()).none(why.clone()),
        Ok(rows) => Level::of(
            "caller",
            rows.iter()
                .map(|s| Choice {
                    label: s.label.clone(),
                    detail: s
                        .corpus
                        .as_ref()
                        .map(|c| format!("in the corpus {c}: its image and the call's address")),
                    set: s.set(),
                    next: None,
                })
                .collect(),
        )
        .none("no site calls it in the images indexed"),
    }
}

/// The sections of the page `file` of `root` with their lines, or syscall `syscall`'s entry of
/// syscalls.master; a line typed, checked against the file. A FreeBSD page matched to the function
/// may cite the page itself.
pub(crate) fn places(root: &Path, file: &str, part: &str, syscall: Option<u64>) -> Level {
    let text = tree_text(root, file).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    let mut choices = Vec::new();
    if part == "freebsd_page" && file != SYSCALLS_MASTER {
        choices.push(Choice {
            label: "the whole page".into(),
            detail: None,
            set: map(json!({"line": null})),
            next: None,
        });
    }
    if file == SYSCALLS_MASTER {
        let table = atlas_external::freebsd::parse(&text);
        if let Some(s) = syscall.and_then(|nr| table.get(&nr)) {
            choices.push(Choice {
                label: format!("syscall {}: {}", s.number, s.name().unwrap_or("?")),
                detail: quote_line(file, &lines, s.line),
                set: map(json!({"line": s.line})),
                next: None,
            });
        }
    } else {
        for (i, l) in lines.iter().enumerate() {
            if let Some(title) = l.strip_prefix(".Sh ") {
                choices.push(Choice {
                    label: title.trim().trim_matches('"').to_string(),
                    detail: quote_line(file, &lines, i + 1),
                    set: map(json!({"line": i + 1})),
                    next: None,
                });
            }
        }
    }
    let name = file.rsplit('/').next().unwrap_or(file);
    // The section a part is written from, where the page has it.
    let wanted = match part {
        "doc" => "DESCRIPTION",
        "returns_doc" => "RETURN VALUES",
        "errors" => "ERRORS",
        _ => "",
    };
    let picked = choices.iter().position(|c| c.label == wanted).unwrap_or(0);
    let mut level = Level::of("where", choices).typed(
        "line",
        format!("or a line of {name} (1–{})", lines.len()),
        false,
    );
    level.picked = picked;
    level
}

/// A pinned tree a FreeBSD pick cites: where it is, and how it is named.
pub(crate) struct FoundTree {
    pub(crate) dir: std::path::PathBuf,
    pub(crate) label: String,
}

/// The file `file` of the pinned tree at `root`, a page or syscalls.master: the one file the form
/// reads, to offer its sections and to quote the line cited.
pub(crate) fn tree_text(root: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(root.join(file)).ok()
}

pub(crate) fn map(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => Map::new(),
    }
}

/// A source of names/ as the pick that writes it again: its kind and its keys, a FreeBSD `at`
/// split into its file and line. `None` for a kind no pick makes.
pub fn pick_of(source: &Value) -> Option<Map<String, Value>> {
    let kind = source["kind"].as_str()?;
    let (_, keys) = SOURCE_KINDS.iter().find(|(k, _)| *k == kind)?;
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind));
    if kind == "freebsd" {
        let at = source["at"].as_str()?;
        out.insert("commit".into(), source["commit"].clone());
        match at
            .rsplit_once(':')
            .and_then(|(f, n)| Some((f, n.parse::<u64>().ok()?)))
        {
            Some((f, n)) => {
                out.insert("file".into(), json!(f));
                out.insert("line".into(), json!(n));
            }
            None => {
                out.insert("file".into(), json!(at));
            }
        }
        return Some(out);
    }
    for key in *keys {
        out.insert((*key).into(), source[*key].clone());
    }
    Some(out)
}
