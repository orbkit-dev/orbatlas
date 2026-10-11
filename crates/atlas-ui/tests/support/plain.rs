//! ATL-55.3: the words a window draws, and the ones the redesign retired (docs/ui/redesign.md
//! section 3, rule 10). What a window draws is every text shape of its last frame; what it shows
//! as material (the C and the listing, a header as generated, a manual page, the site) is the
//! tool's output or the decompiler's, not the UI's words, and is left out: a drawn text found in
//! the recording's material is material.

use std::collections::HashSet;

use egui::epaint::Shape;

/// Every text the last frame drew, one per text shape, as it is laid out.
pub fn drawn<S>(h: &egui_kittest::Harness<'_, S>) -> Vec<String> {
    fn walk(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_string()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in &h.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

/// Whitespace runs as one space, trimmed: the same text whether wrapped, indented or not.
pub fn normal(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The material of a recording: short texts (a token, a line) looked up whole, long ones (a
/// header, a page) searched in.
#[derive(Default)]
pub struct Material {
    whole: HashSet<String>,
    long: Vec<String>,
}

/// The JSON paths whose strings are material, by their ends: a token of the C, a line of the
/// listing, a header's text and its comment block, a manual page, a site's page.
const MATERIAL: &[&str] = &[
    ".tokens[].text",
    ".markdown",
    ".files[].text",
    ".block[]",
    ".declarations[][].Ok.header[]",
    ".declarations[][].Ok.parts[].text",
    ".in_header.c",
    ".in_header.cxx",
    ".lines[].text",
    ".lines[].notes[]",
    ".lines[].bytes",
    ".lines[].instruction",
    ".lines[].operands",
    ".body",
    ".before",
    ".after",
    // A review's change: its header, manual page and C, before and after.
    ".c[].text",
    ".header[].text",
    ".manual[].text",
    // ATL-55.4: a function's result, its header's lines and its manual page, and an edit's after.
    // The page is the rendered one the result shows; its mdoc is not drawn, so it is not material
    // (a comment of the mdoc drawn is the UI's words, and found).
    ".Ok.header[]",
    ".Ok.page[]",
    ".after.header[]",
    ".after.page[]",
];

/// The material that is a rendered page's Markdown, drawn block by block as mandoc lays it out
/// ([`page_words`]): that text is material too.
const MARKDOWN: &[&str] = &[".Ok.page[]", ".after.page[]", ".manual[].text"];

impl Material {
    pub fn of(recordings: &[&str]) -> Material {
        let mut m = Material::default();
        for r in recordings {
            let v: serde_json::Value = serde_json::from_str(r).expect("a recording reads");
            m.walk(&v, "");
        }
        m
    }

    fn walk(&mut self, v: &serde_json::Value, path: &str) {
        match v {
            serde_json::Value::Object(o) => {
                // ATL-55.7: a line of the C is drawn whole, its tokens one text.
                if let Some(tokens) = o.get("tokens").and_then(|t| t.as_array()) {
                    let line: String = tokens.iter().filter_map(|t| t["text"].as_str()).collect();
                    self.whole.insert(normal(&line));
                }
                // ATL-59.16: a listing line's notes, drawn in their column as one text.
                if let Some(notes) = o
                    .get("notes")
                    .filter(|_| o.contains_key("line"))
                    .and_then(|t| t.as_array())
                {
                    let said: Vec<&str> = notes.iter().filter_map(|n| n.as_str()).collect();
                    self.whole.insert(normal(&said.join(" · ")));
                }
                for (k, x) in o {
                    self.walk(x, &format!("{path}.{k}"));
                }
            }
            serde_json::Value::Array(a) => {
                let inner = format!("{path}[]");
                // Lines of material drawn as one text: a structure's block, a comment block.
                if MATERIAL.iter().any(|m| inner.ends_with(m)) {
                    let lines: Vec<&str> = a.iter().filter_map(|x| x.as_str()).collect();
                    if lines.len() > 1 {
                        self.long.push(normal(&lines.join("\n")));
                        if MARKDOWN.iter().any(|m| inner.ends_with(m)) {
                            let owned: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
                            self.long.push(normal(&page_words(&owned)));
                        }
                    }
                }
                for x in a {
                    self.walk(x, &inner);
                }
            }
            serde_json::Value::String(s) if MATERIAL.iter().any(|m| path.ends_with(m)) => {
                let mut texts = vec![normal(s)];
                if MARKDOWN.iter().any(|m| path.ends_with(m)) {
                    texts.push(normal(&page_words(std::slice::from_ref(s))));
                }
                for n in texts {
                    if n.len() > 200 {
                        self.long.push(n);
                    } else {
                        self.whole.insert(n);
                    }
                }
            }
            _ => {}
        }
    }

    /// Whether `text` is material: a text of it whole, or a part of a long one.
    pub fn holds(&self, text: &str) -> bool {
        // A line of a difference is drawn with its sign (ATL-55.4).
        let text = ["+ ", "- "]
            .iter()
            .find_map(|sign| text.strip_prefix(sign))
            .unwrap_or(text);
        let n = normal(text);
        n.is_empty() || self.whole.contains(&n) || self.long.iter().any(|l| l.contains(&n))
    }
}

/// What the redesign took off the surface: decision and task ids, and the internal words of
/// section 3's left column. Each is matched as a word, not inside another.
pub const RETIRED: &[&str] = &[
    "decision-#",
    "ABI-#",
    "ATL-#",
    "exhausted",
    "untouched",
    // ATL-55.13: bytes no field claims are untouched bytes (12.5); a step's preview is what it
    // changes.
    "gap",
    "gaps",
    "after-preview",
    "contradicts",
    "floor",
    "ceiling",
    "arity",
    "arg #",
    "names/",
    "annotations/",
    "this image only",
    "Customize variable",
    "Ghidra's guess",
    "the listing",
    "Name it",
    "linked by libc",
    "carry",
    "Carry",
    "carried",
    "bind",
    "Bind",
    "binds",
    "binding",
    "Unbind",
    "Make a set",
    // The constants' old dialog; a set of functions made from an application keeps its word (section 3).
    "A new set of",
];

/// The retired words `text` holds. `#` in a pattern is a digit; a pattern starting or ending in a
/// letter is a word there.
pub fn retired(text: &str) -> Vec<&'static str> {
    let text = handed_on(text);
    RETIRED
        .iter()
        .copied()
        .filter(|p| matches(&text, p))
        .collect()
}

/// `text` without the boards' own plain use of a retired word (ATL-55.12, board `Main`): an
/// argument that goes to a callee "untouched" says what the code does with it, not the queue's
/// retired group; so do bytes no field claims (ATL-55.13, docs/ui/redesign.md 12.5: "4 untouched
/// bytes at +0x34", "Leave them untouched", "left untouched").
fn handed_on(text: &str) -> String {
    let words: Vec<&str> = text.split(' ').collect();
    let mut out: Vec<&str> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let untouched = w.trim_end_matches(['.', ',', ';']) == "untouched";
        let bytes = words.get(i + 1).is_some_and(|n| n.starts_with("byte"))
            || i.checked_sub(1)
                .and_then(|k| words.get(k))
                .is_some_and(|p| ["them", "left", "are", "is"].contains(p));
        if untouched && (bytes || words[..i].iter().any(|w| *w == "goes" || *w == "hands")) {
            continue;
        }
        out.push(w);
    }
    out.join(" ")
}

fn matches(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    (0..t.len()).any(|i| {
        if i + p.len() > t.len() {
            return false;
        }
        let here = p.iter().enumerate().all(|(j, pc)| match pc {
            '#' => t[i + j].is_ascii_digit(),
            c => t[i + j] == *c,
        });
        let before = !(p[0].is_alphanumeric() && word(i.checked_sub(1).and_then(|k| t.get(k))));
        let last = p[p.len() - 1];
        let after = !(last.is_alphanumeric() && last != '#' && word(t.get(i + p.len())));
        // A directory is retired as a word (`from names/`), not as the start of a file's path
        // (`names/libSceTiny.yaml`, which the boards show).
        let path = last == '/'
            && t.get(i + p.len())
                .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.');
        here && before && after && !path
    })
}

/// Every drawn text of `h` that is not material and holds a retired word, with the words.
pub fn offenders<S>(h: &egui_kittest::Harness<'_, S>, material: &Material) -> Vec<String> {
    drawn(h)
        .into_iter()
        .filter(|t| !material.holds(t))
        .filter_map(|t| {
            let r = retired(&t);
            (!r.is_empty()).then(|| format!("{r:?} in {t:?}"))
        })
        .collect()
}

/// The pinned lists of names whose own name reads like a key, which the card says as it is.
pub const LIST_NAMES: &[&str] = &["sce_symbols"];

/// ATL-55.12: what the step card and the evidence never say, as they say what the backend
/// measured: a field of measured/ or a key of names/ by its name (`float_ceiling`, `see_also`),
/// an argument counted from 0 the backend's way (`#0`), a firmware's tag inside a sentence
/// (`[ps4 11.00]`). A C type (`size_t`), a function's label (`fn_6e0`)
/// and a pinned list's name (`sce_symbols`) are no such key.
pub fn raw(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    // `#` and a digit.
    if chars
        .windows(2)
        .any(|w| w[0] == '#' && w[1].is_ascii_digit())
    {
        out.push("#N".to_string());
    }
    for tag in ["[ps4 ", "[ps5 "] {
        if text.contains(tag) {
            out.push(tag.trim().to_string() + "…]");
        }
    }
    // ATL-55.10: a key of a names entry's part, as a review's field is (`params.0`).
    for key in ["params.", "fields."] {
        if text
            .match_indices(key)
            .any(|(i, _)| text[i + key.len()..].starts_with(|c: char| c.is_ascii_digit()))
        {
            out.push(format!("{key}N"));
        }
    }
    for word in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        let parts: Vec<&str> = word.split('_').collect();
        let key = parts.len() >= 2
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase()))
            && parts.last() != Some(&"t")
            // ATL-65: a pinned list's own name (decision-20) is a name, not a key.
            && !LIST_NAMES.contains(&word);
        if key {
            out.push(word.to_string());
        }
    }
    out
}

/// Every drawn text of `h` that is not material and says what [`raw`] finds, with what.
pub fn raw_offenders<S>(h: &egui_kittest::Harness<'_, S>, material: &Material) -> Vec<String> {
    drawn(h)
        .into_iter()
        .filter(|t| !material.holds(t))
        .filter_map(|t| {
            // A name the C says (`clock_gettime`) is the code's, not a key.
            let r: Vec<String> = raw(&t)
                .into_iter()
                .filter(|w| !material.whole.contains(w))
                .collect();
            (!r.is_empty()).then(|| format!("{r:?} in {t:?}"))
        })
        .collect()
}

/// A page's Markdown as the result and the after-preview draw it, block by block
/// (`prose::page_blocks`): each block's words, one block a line.
pub fn page_words(page: &[String]) -> String {
    atlas_ui::blocks::prose::page_blocks(page)
        .iter()
        .map(|b| b.prose.words())
        .collect::<Vec<_>>()
        .join("\n")
}
