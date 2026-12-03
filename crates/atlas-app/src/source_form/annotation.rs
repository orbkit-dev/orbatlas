// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A line of annotations/ (ps4-abi ABI-136.24, decision-38).

use super::*;

/// What of annotations/ a source is asked for: the part check holds it by (`name` or `type`), the
/// word its `for` writes (`name`, `type`, `structure`), what the form's title calls it, and the
/// address a reading of it cites first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnnotationPart {
    pub part: &'static str,
    pub for_word: &'static str,
    pub title: String,
    pub at: Option<u64>,
}

impl Session {
    /// The form asking the source of a line of annotations/ (ps4-abi ABI-136.24): the same [`Form`] a
    /// function's part is asked in, its kinds the ones the part accepts, each level from what the
    /// session knows — the image shown with the line's address first, the pinned trees and their
    /// pages as the selected export's are, the callers serve lists, the console runs, the strings the
    /// image references — and its reuse chips every source already on the image's annotations file
    /// that the part accepts. `nid` is the export shown, where one is.
    pub fn annotation_source_form(
        &self,
        what: &AnnotationPart,
        nid: Option<&str>,
        callers: Result<Vec<SiteOffer>, String>,
    ) -> Form {
        let part = what.part;
        let kinds = KINDS
            .iter()
            .filter(|(k, _, _)| accepts(part, k))
            .map(|(kind, label, says)| KindForm {
                kind: kind.to_string(),
                label: label.to_string(),
                says: says.to_string(),
                level: match *kind {
                    "freebsd" => self.freebsd_level(nid.unwrap_or(""), part, None),
                    "reading" => self.annotation_reading_level(what.at),
                    "model-reading" => Level::of("model", Vec::new()).none(
                        "A model records its source with its choice; reuse one already given.",
                    ),
                    "call-site" => callers_level(&callers),
                    "console-run" => match nid {
                        Some(n) if !self.runs_calling(n).is_empty() => self.runs_level(n),
                        _ => self.all_runs_level(),
                    },
                    "sony-string" => match nid {
                        Some(n) => self.strings_level(n, n),
                        None => Level::of("string", Vec::new())
                            .none("an unexported function: the hints read the strings of exports"),
                    },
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
            what: None,
            title: what.title.clone(),
            text: None,
            reuse: self.annotation_reuse(part),
            kinds,
            backs: Vec::new(),
        }
    }

    /// The image shown, the line's address offered; the address typed, or the cursor's.
    pub(crate) fn annotation_reading_level(&self, at: Option<u64>) -> Level {
        let Ok(m) = self.shown_measured() else {
            return Level::of("image", Vec::new()).none("no image is shown");
        };
        let image = m["image"]["name"].as_str().unwrap_or("").to_string();
        if image.is_empty() {
            return Level::of("image", Vec::new()).none("the image shown has no name");
        }
        let mut set = map(json!({ "image": image }));
        if let Some(a) = at {
            set.insert("at".into(), json!(format!("{a:#x}")));
        }
        let firmware = m["image"]["firmware"].as_str().unwrap_or("");
        Level::of(
            "image",
            vec![Choice {
                label: format!("{image} · {firmware} (the image these names are for)"),
                detail: at.map(|a| format!("{a:#x}, where this line is read")),
                set,
                next: Some(Level::of("address", Vec::new()).typed("at", "address", true)),
            }],
        )
    }

    /// Every source on the image's annotations file that `part` accepts, each once, with what it
    /// backs there.
    pub(crate) fn annotation_reuse(&self, part: &str) -> Vec<Reuse> {
        let Some(file) = self.shown_file() else {
            return Vec::new();
        };
        let trees = self.freebsd_trees();
        let mut holders: Vec<(String, &Value)> = Vec::new();
        for section in ["functions", "locals", "globals", "structures"] {
            for e in file
                .doc
                .get(section)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let name = e["name"]
                    .as_str()
                    .or_else(|| e["structure"].as_str())
                    .unwrap_or("an entry")
                    .to_string();
                holders.push((name.clone(), e));
                for f in e["fields"].as_array().into_iter().flatten() {
                    holders.push((format!("{name}.{}", f["name"].as_str().unwrap_or("?")), f));
                }
            }
        }
        let mut out: Vec<Reuse> = Vec::new();
        for (backs, holder) in holders {
            for s in holder["sources"].as_array().into_iter().flatten() {
                let kind = s["kind"].as_str().unwrap_or("");
                if !accepts(part, kind) {
                    continue;
                }
                let Some(set) = pick_of(s) else { continue };
                match out.iter_mut().find(|r| r.set == set) {
                    Some(r) => {
                        if !r.backs.contains(&backs) {
                            r.backs.push(backs.clone())
                        }
                    }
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

/// A source as annotations/' own edits read it ([`names::parse_source`]): its kind, then each of
/// its keys in the kind's order. What a pick of the form becomes before it is written, so that one
/// path writes it; no person types it.
pub fn source_text(source: &Value) -> String {
    let kind = source["kind"].as_str().unwrap_or("");
    let keys = SOURCE_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(&[][..], |(_, keys)| *keys);
    std::iter::once(kind.to_string())
        .chain(
            keys.iter()
                .map(|k| source[*k].as_str().unwrap_or("").to_string()),
        )
        .collect::<Vec<_>>()
        .join(" ")
}
