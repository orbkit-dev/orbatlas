// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-72: what the working tree's saved files change, told per platform and per library (what
//! was named, retyped, made ready, taken across, annotated), and the commit messages made of it:
//! one for every file, a short first line and a paragraph per library, and one per library. The
//! words are the data's, as the owner's commits of orbdata begin (`data: …`); no line of any tool
//! is added to them.

use std::collections::BTreeMap;

use atlas_api::{ChangeState, ChangedFile, CommitPart, Mine, MineLibrary, ReviewChange};
use atlas_format::conventions::DEFAULT_PLATFORM;

/// How long a commit message's first line may be.
pub(crate) const SUBJECT: usize = 72;
/// How long a line of its body may be.
const WIDTH: usize = 72;

/// The platform and the library a file of the data is of; none for what is of no one library
/// (sets/, external/, orbatlas.toml, measured/'s README).
pub(crate) fn of_file(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.split('/').collect();
    let stem = |f: &str, ext: &str| f.strip_suffix(ext).map(str::to_string);
    match parts.as_slice() {
        ["names", f] => Some((DEFAULT_PLATFORM.to_string(), stem(f, ".yaml")?)),
        ["names", p, f] => Some((p.to_string(), stem(f, ".yaml")?)),
        ["annotations", p, _, f] => Some((p.to_string(), stem(f, ".yaml")?)),
        ["annotations", p, _, lib, _] => Some((p.to_string(), lib.to_string())),
        ["measured", ..] => {
            let rel = path.strip_prefix("measured/")?;
            // An image's kernel record (ATL-88 stage 2) is of no library, nor a platform's
            // identity classes (decision-31).
            if atlas_format::image_kernel::is_image_path(rel)
                || atlas_format::identity::is_classes_path(rel)
            {
                return None;
            }
            atlas_format::layout::library_of(rel)
        }
        _ => None,
    }
}

/// A platform as the data's words say it: `PS4`.
pub(crate) fn platform_words(p: &str) -> String {
    p.to_uppercase()
}

/// What a library is called in a message: `PS4 libkernel`; `other files` for the rest.
fn of_words(l: &MineLibrary) -> String {
    match &l.platform {
        Some(p) => format!("{} {}", platform_words(p), l.library),
        None => "other files".into(),
    }
}

/// The name of a change's entry, without its scope (`sceX (from ps4)` is `sceX`).
fn entry(c: &ReviewChange) -> String {
    c.subject
        .split(" (")
        .next()
        .unwrap_or(&c.subject)
        .to_string()
}

fn put(list: &mut Vec<String>, name: String) {
    if !list.contains(&name) {
        list.push(name);
    }
}

/// One change told into its library's tally.
fn tally(l: &mut MineLibrary, c: &ReviewChange) {
    let name = entry(c);
    if c.file.starts_with("annotations/") {
        put(&mut l.annotated, name);
        return;
    }
    let field = |f: &atlas_api::FieldChange, test: &dyn Fn(&str) -> bool| test(&f.field);
    let is_name = |k: &str| k == "name" || k.ends_with(".name");
    let is_type = |k: &str| k == "returns" || k == "type" || k.ends_with(".type");
    let mut told = false;
    let taken = c
        .fields
        .iter()
        .any(|f| f.field == "from" && f.before.is_none() && f.after.is_some());
    if taken {
        put(&mut l.taken, name.clone());
        told = true;
    }
    if c.state == ChangeState::Added && !taken {
        put(&mut l.named, name.clone());
        told = true;
    }
    if c.state == ChangeState::Changed {
        if c.fields
            .iter()
            .any(|f| field(f, &is_name) && f.after.is_some() && f.before != f.after)
        {
            put(&mut l.named, name.clone());
            told = true;
        }
        if c.fields
            .iter()
            .any(|f| field(f, &is_type) && f.before.is_some() && f.after.is_some())
        {
            put(&mut l.retyped, name.clone());
            told = true;
        }
    }
    let ready = c.fields.iter().any(|f| {
        f.field == "ready"
            && f.after.as_deref() == Some("true")
            && f.before.as_deref() != Some("true")
    });
    if ready {
        put(&mut l.ready, name.clone());
        told = true;
    }
    if !told {
        let said = match c.state {
            ChangeState::Removed => format!("{name} (removed)"),
            _ => name,
        };
        put(&mut l.other, said);
    }
}

/// What `changes` and `files` change, per platform (PS4 first) and library, what is of no one
/// library last.
pub(crate) fn libraries(changes: &[ReviewChange], files: &[ChangedFile]) -> Vec<MineLibrary> {
    let mut by: BTreeMap<(u8, String, String), MineLibrary> = BTreeMap::new();
    let key = |of: Option<(String, String)>| match of {
        Some((p, l)) => (u8::from(p != DEFAULT_PLATFORM), p, l),
        None => (2, String::new(), String::new()),
    };
    let fresh = |of: &Option<(String, String)>| MineLibrary {
        platform: of.as_ref().map(|(p, _)| p.clone()),
        library: of.as_ref().map(|(_, l)| l.clone()).unwrap_or_default(),
        ..MineLibrary::default()
    };
    for f in files {
        let of = of_file(&f.path);
        let l = by.entry(key(of.clone())).or_insert_with(|| fresh(&of));
        l.files.push(f.path.clone());
    }
    for c in changes {
        let of = of_file(&c.file);
        let l = by.entry(key(of.clone())).or_insert_with(|| fresh(&of));
        if of.is_none() {
            // A set of functions, or another file of no one library.
            let said = match c.kind {
                atlas_api::ChangeKind::Set => format!("the set {}", c.subject),
                _ => c.subject.clone(),
            };
            put(&mut l.other, said);
            continue;
        }
        if c.kind == atlas_api::ChangeKind::File {
            // A file added or removed is in its files and names no entry; its own keys changed
            // are a change of the file.
            if c.state == ChangeState::Changed {
                let keys: Vec<&str> = c.fields.iter().map(|f| f.field.as_str()).collect();
                put(&mut l.other, format!("{} ({})", c.subject, keys.join(", ")));
            }
            continue;
        }
        tally(l, c);
    }
    by.into_values().collect()
}

/// `n what`, or nothing for none.
fn counted(n: usize, what: &str) -> Option<String> {
    (n > 0).then(|| format!("{n} {what}"))
}

/// A library's counts in a line: `10 named, 2 retyped, 1 made ready`; its measured/ files where
/// nothing else is changed.
fn counts(l: &MineLibrary) -> Vec<String> {
    let mut out: Vec<String> = [
        counted(l.named.len(), "named"),
        counted(l.retyped.len(), "retyped"),
        counted(l.ready.len(), "made ready"),
        counted(l.taken.len(), "taken across"),
        counted(l.annotated.len(), "annotated"),
        counted(l.other.len(), "changed otherwise"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let measured = l
        .files
        .iter()
        .filter(|f| f.starts_with("measured/"))
        .count();
    if measured > 0 {
        out.push(format!("measured/ ({measured} file(s))"));
    }
    if out.is_empty() {
        out.push(format!("{} file(s)", l.files.len()));
    }
    out
}

/// `head: a, b, c` as lines no longer than [`WIDTH`], each after the first indented.
fn wrapped(head: &str, names: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = format!("  {head}:");
    for (i, n) in names.iter().enumerate() {
        let word = if i + 1 < names.len() {
            format!("{n},")
        } else {
            n.clone()
        };
        if line.len() + 1 + word.len() > WIDTH && line.trim_end().ends_with(',') {
            lines.push(line);
            line = format!("    {word}");
        } else {
            line.push(' ');
            line.push_str(&word);
        }
    }
    lines.push(line);
    lines
}

/// A library's paragraph: what it is and its counts, then each list of names.
fn paragraph(l: &MineLibrary) -> Vec<String> {
    let mut out = vec![format!("{}: {}", of_words(l), counts(l).join(", "))];
    for (head, names) in [
        ("named", &l.named),
        ("retyped", &l.retyped),
        ("made ready", &l.ready),
        ("taken across", &l.taken),
        ("annotated", &l.annotated),
        ("changed otherwise", &l.other),
    ] {
        if !names.is_empty() {
            out.extend(wrapped(head, names));
        }
    }
    if l.platform.is_none() {
        out.extend(wrapped("files", &l.files));
    }
    out
}

/// `prefix` and as many of `items` as fit in [`SUBJECT`] characters, the first always.
fn subject(prefix: &str, items: &[String]) -> String {
    let mut line = prefix.to_string();
    for (i, item) in items.iter().enumerate() {
        let sep = if i == 0 { "" } else { ", " };
        if i > 0 && line.chars().count() + sep.len() + item.chars().count() > SUBJECT {
            break;
        }
        line.push_str(sep);
        line.push_str(item);
    }
    line
}

/// The first line of one commit of everything: what it is of, and its counts summed.
fn whole_subject(libraries: &[MineLibrary]) -> String {
    let named: Vec<&MineLibrary> = libraries.iter().filter(|l| l.platform.is_some()).collect();
    let sum = MineLibrary {
        named: named.iter().flat_map(|l| l.named.clone()).collect(),
        retyped: named.iter().flat_map(|l| l.retyped.clone()).collect(),
        ready: named.iter().flat_map(|l| l.ready.clone()).collect(),
        taken: named.iter().flat_map(|l| l.taken.clone()).collect(),
        annotated: named.iter().flat_map(|l| l.annotated.clone()).collect(),
        other: named.iter().flat_map(|l| l.other.clone()).collect(),
        files: named.iter().flat_map(|l| l.files.clone()).collect(),
        ..MineLibrary::default()
    };
    let mut names: Vec<&str> = Vec::new();
    for l in &named {
        if !names.contains(&l.library.as_str()) {
            names.push(&l.library);
        }
    }
    let mut platforms: Vec<String> = Vec::new();
    for l in &named {
        let p = platform_words(l.platform.as_deref().unwrap_or(DEFAULT_PLATFORM));
        if !platforms.contains(&p) {
            platforms.push(p);
        }
    }
    let what = match (names.as_slice(), platforms.as_slice()) {
        ([], _) => return "data: other files".into(),
        ([one], [p]) if p == "PS4" => (*one).to_string(),
        ([one], [p]) => format!("{one} on {p}"),
        ([one], ps) => format!("{one} on {}", ps.join(" and ")),
        (many, _) => {
            let listed = many.join(", ");
            if listed.len() <= 32 {
                listed
            } else {
                format!("{} libraries", many.len())
            }
        }
    };
    subject(&format!("data: {what}: "), &counts(&sum))
}

/// The messages of the working tree's review: one commit of every file, and one per library.
pub(crate) fn mine(changes: &[ReviewChange], files: &[ChangedFile]) -> Mine {
    let libraries = libraries(changes, files);
    let mut body = vec![whole_subject(&libraries), String::new()];
    for (i, l) in libraries.iter().enumerate() {
        if i > 0 {
            body.push(String::new());
        }
        body.extend(paragraph(l));
    }
    let message = format!("{}\n", body.join("\n"));
    let parts = libraries
        .iter()
        .map(|l| {
            let mut lines = vec![subject(&format!("data: {}: ", of_words(l)), &counts(l))];
            let para = paragraph(l);
            if para.len() > 1 {
                lines.push(String::new());
                lines.extend(para.into_iter().skip(1));
            }
            CommitPart {
                of: of_words(l),
                files: l.files.clone(),
                message: format!("{}\n", lines.join("\n")),
            }
        })
        .collect();
    Mine {
        libraries,
        message,
        parts,
        ..Mine::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{ChangeKind, FieldChange};

    fn change(
        file: &str,
        subject: &str,
        state: ChangeState,
        fields: &[(&str, Option<&str>, Option<&str>)],
    ) -> ReviewChange {
        ReviewChange {
            id: 0,
            library: String::new(),
            file: file.into(),
            kind: ChangeKind::Function,
            subject: subject.into(),
            state,
            function: None,
            owner: None,
            fields: fields
                .iter()
                .map(|(f, b, a)| FieldChange {
                    field: (*f).into(),
                    before: b.map(str::to_string),
                    after: a.map(str::to_string),
                })
                .collect(),
            choices: Vec::new(),
            sources: Vec::new(),
        }
    }

    fn file(path: &str) -> ChangedFile {
        ChangedFile {
            status: "M".into(),
            path: path.into(),
        }
    }

    #[test]
    fn a_file_is_of_its_platform_and_library_or_of_none() {
        let of = |p: &str| of_file(p).map(|(a, b)| format!("{a} {b}"));
        assert_eq!(of("names/libX.yaml").as_deref(), Some("ps4 libX"));
        assert_eq!(of("names/ps5/libX.yaml").as_deref(), Some("ps5 libX"));
        assert_eq!(
            of("annotations/ps5/7.00/libX.yaml").as_deref(),
            Some("ps5 libX")
        );
        assert_eq!(
            of("measured/ps5/libX/core.json").as_deref(),
            Some("ps5 libX")
        );
        assert_eq!(
            of("measured/ps4/callers/cusa-1/libX/values.json").as_deref(),
            Some("ps4 libX")
        );
        assert_eq!(
            of("measured/ps4/firmware/9.00/hardware/libX.json").as_deref(),
            Some("ps4 libX")
        );
        // Control: what is of no one library.
        assert_eq!(of("sets/tiny.list"), None);
        assert_eq!(of("orbatlas.toml"), None);
        assert_eq!(of("measured/README.md"), None);
    }

    #[test]
    fn each_change_is_told_by_what_it_does_per_platform_and_library() {
        use ChangeState::*;
        let changes = vec![
            change(
                "names/libX.yaml",
                "sceA",
                Added,
                &[("returns", None, Some("int"))],
            ),
            change(
                "names/libX.yaml",
                "sceB",
                Changed,
                &[
                    ("params.0.type", Some("int"), Some("char *")),
                    ("ready", None, Some("true")),
                ],
            ),
            change(
                "names/ps5/libX.yaml",
                "sceC (from ps4)",
                Added,
                &[("from", None, Some("ps4"))],
            ),
            change("annotations/ps4/11.00/libX.yaml", "g_x", Added, &[]),
            change(
                "names/libX.yaml",
                "sceD",
                Changed,
                &[("note", Some("a"), Some("b"))],
            ),
        ];
        let files = [
            file("names/libX.yaml"),
            file("names/ps5/libX.yaml"),
            file("annotations/ps4/11.00/libX.yaml"),
            file("sets/s.list"),
        ];
        let l = libraries(&changes, &files);
        assert_eq!(l.len(), 3, "{l:?}");
        let ps4 = &l[0];
        assert_eq!(ps4.platform.as_deref(), Some("ps4"));
        assert_eq!(ps4.named, vec!["sceA"]);
        assert_eq!(ps4.retyped, vec!["sceB"]);
        assert_eq!(ps4.ready, vec!["sceB"]);
        assert_eq!(ps4.annotated, vec!["g_x"]);
        assert_eq!(ps4.other, vec!["sceD"]);
        let ps5 = &l[1];
        assert_eq!(ps5.platform.as_deref(), Some("ps5"));
        assert_eq!(ps5.taken, vec!["sceC"]);
        // Control: an entry taken across is not counted as named.
        assert!(ps5.named.is_empty());
        assert_eq!(l[2].platform, None);
        assert_eq!(l[2].files, vec!["sets/s.list"]);
    }

    /// A new file names nothing of itself: only what it holds is told. The control: its own key
    /// changed is told as a change of the file.
    #[test]
    fn a_file_added_is_no_entry_named_and_its_own_key_changed_is_said_of_it() {
        let mut new = change(
            "names/libY.yaml",
            "names/libY.yaml",
            ChangeState::Added,
            &[
                ("library", None, Some("libY")),
                ("schema", None, Some("n/1")),
            ],
        );
        new.kind = ChangeKind::File;
        let held = change("names/libY.yaml", "sceY", ChangeState::Added, &[]);
        let l = libraries(&[new.clone(), held], &[file("names/libY.yaml")]);
        assert_eq!(l[0].named, vec!["sceY"]);
        assert!(l[0].other.is_empty(), "{:?}", l[0].other);
        let mut changed = new;
        changed.state = ChangeState::Changed;
        changed.fields.truncate(1);
        let l = libraries(&[changed], &[file("names/libY.yaml")]);
        assert_eq!(l[0].other, vec!["names/libY.yaml (library)"]);
        assert!(l[0].named.is_empty());
    }

    #[test]
    fn the_message_has_a_short_first_line_and_a_paragraph_per_library() {
        let many: Vec<ReviewChange> = (0..40)
            .map(|i| {
                change(
                    &format!("names/libSceSomethingLong{}.yaml", i % 4),
                    &format!("sceSomethingRatherLongName{i}"),
                    ChangeState::Added,
                    &[],
                )
            })
            .collect();
        let files: Vec<ChangedFile> = (0..4)
            .map(|i| file(&format!("names/libSceSomethingLong{i}.yaml")))
            .collect();
        let m = mine(&many, &files);
        let first = m.message.lines().next().unwrap_or_default();
        assert!(first.chars().count() <= SUBJECT, "{first}");
        assert!(first.starts_with("data: 4 libraries: 40 named"), "{first}");
        assert_eq!(m.message.lines().nth(1), Some(""), "{}", m.message);
        assert!(
            m.message.lines().all(|l| l.chars().count() <= WIDTH),
            "{}",
            m.message
        );
        for i in 0..4 {
            assert!(
                m.message
                    .contains(&format!("PS4 libSceSomethingLong{i}: 10 named")),
                "{}",
                m.message
            );
        }
        assert_eq!(m.parts.len(), 4);
        assert!(m.parts[0]
            .message
            .starts_with("data: PS4 libSceSomethingLong0: 10 named\n\n"));
        // No trailer of any tool is in it.
        for text in std::iter::once(&m.message).chain(m.parts.iter().map(|p| &p.message)) {
            assert!(!text.to_lowercase().contains("co-authored-by"), "{text}");
            assert!(!text.contains("Claude"), "{text}");
        }
        // Control: one library alone is named in the first line.
        let one = mine(&many[..1], &files[..1]);
        assert!(
            one.message
                .starts_with("data: libSceSomethingLong0: 1 named\n"),
            "{}",
            one.message
        );
    }
}
