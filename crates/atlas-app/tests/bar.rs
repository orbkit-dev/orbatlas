// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The declaration (ps4-abi doc-5 §3.2, ABI-63): what the generator would write now, each part marked by its
//! status. ⚠ `arg0` exists only where it is shown, never in a file.

mod support;

use std::path::PathBuf;

use atlas_app::{NamesPath, Part, Session, Sourced};
use serde_json::json;

mod bounds;

/// The synthetic names document with sceImeOpen's one parameter typed and left unnamed, over the
/// libSceIme measured for the tests (support::ime, decision-22), in a scratch directory.
struct Tree(PathBuf);

impl Tree {
    fn new(name: &str) -> Tree {
        let dir =
            std::env::temp_dir().join(format!("ps4-abi-session-bar-{name}-{}", std::process::id()));
        for sub in ["names", "measured"] {
            std::fs::create_dir_all(dir.join(sub)).expect("mkdir");
        }
        let names = std::fs::read_to_string(atlas_testkit::synthetic("libSceIme.names.yaml"))
            .expect("the synthetic names document");
        let named = r#"{"name": "param", "type": "const SceImeParam *", "unsure": true, "sources": [{"for": ["name", "type"],"#;
        assert!(names.contains(named), "sceImeOpen's parameter");
        let unnamed = names.replacen(
            named,
            r#"{"type": "void *", "sources": [{"for": ["type"],"#,
            1,
        );
        std::fs::write(dir.join("names/libSceIme.yaml"), unnamed).expect("write");
        support::ime::write_measured(&dir.join("measured/ps4/libSceIme"));
        // Bounds a test writes, so sceImeOpen's list is exact: the declaration then shows it (ps4-abi ABI-97).
        bounds::plant_exact(&dir.join("measured/ps4/libSceIme"), bounds::IME_FIXED);
        Tree(dir)
    }

    fn session(&self) -> Session {
        let path = NamesPath::new(self.0.join("names/libSceIme.yaml")).expect("a names path");
        Session::open(path, &self.0.join("measured/ps4/libSceIme"))
            .expect("opens")
            .with_tools(support::tools().clone())
    }

    fn header(&self) -> String {
        let files = atlas_generate::generate::generate(
            &self.0.join("names"),
            &self.0.join("measured/ps4"),
            &["libSceIme".to_string()],
            support::tools().headers(),
        )
        .expect("generates");
        files["libSceIme.h"].clone()
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The declaration of `nid` as shown, each part after its status's mark.
fn declared(session: &Session, nid: &str) -> String {
    session
        .declaration(nid)
        .map(|d| d.marked())
        .unwrap_or_else(|why| format!("○ {why}"))
}

/// Every `argN` standing as a word of its own. A measured key's `…:arg0` is the measurement's name
/// for an argument, not a parameter's, so a `:` before it does not count.
fn placeholders(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    for i in 0..chars.len() {
        let before = i.checked_sub(1).map(|j| chars[j]);
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == ':';
        if chars[i..].starts_with(&['a', 'r', 'g'])
            && chars.get(i + 3).is_some_and(char::is_ascii_digit)
            && !before.is_some_and(word)
        {
            let digits: String = chars[i + 3..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            out.push(format!("arg{digits}"));
        }
    }
    out
}

/// sceImeOpen's one parameter is unnamed: the declaration shows it as `arg0`, marked unknown, and neither
/// the saved names file nor the header generated from it carries an `argN`. The control: the same
/// scan finds `arg0` in the declaration shown, so it would find one written anywhere.
#[test]
fn arg0_is_shown_and_never_written() {
    let tree = Tree::new("arg0");
    let mut session = tree.session();
    let shown = declared(&session, &atlas_shared::nid("sceImeOpen"));
    assert!(
        shown.contains("●int32_t ◐sceImeOpen(●void *○arg0);"),
        "{shown}"
    );
    // Nothing but the one parameter's.
    let drawn = placeholders(&shown);
    assert!(
        !drawn.is_empty() && drawn.iter().all(|p| p == "arg0"),
        "{drawn:?}"
    );
    session.save().expect("saves");
    let written = std::fs::read_to_string(tree.0.join("names/libSceIme.yaml")).expect("saved");
    assert!(placeholders(&written).is_empty(), "{written}");
    let header = tree.header();
    assert!(header.contains("int32_t sceImeOpen(void *);"));
    assert!(placeholders(&header).is_empty());
}

/// The declaration follows an edit: a sourced name replaces `arg0` in it and in the header alike, and
/// the same name with its source taken away is drawn as unsourced.
#[test]
fn the_declaration_follows_the_names_entry() {
    let tree = Tree::new("edit");
    let mut session = tree.session();
    let nid = atlas_shared::nid("sceImeOpen");
    session
        .set_param(&nid, 0, Part::Name, "param")
        .expect("named");
    let shown = declared(&session, &nid);
    assert!(shown.contains("◐sceImeOpen(●void *✗param);"), "{shown}");
    session
        .set_source(
            &nid,
            Sourced::Param(0),
            json!({"for": ["name"], "kind": "reading", "image": "libSceIme.sprx", "at": "0x1000"}),
        )
        .expect("sourced");
    let shown = declared(&session, &nid);
    assert!(shown.contains("◐sceImeOpen(●void *●param);"), "{shown}");
    assert!(placeholders(&shown).is_empty(), "{shown}");
    session.save().expect("saves");
    assert!(tree.header().contains("int32_t sceImeOpen(void *param);"));
}

/// ps4-abi ABI-97, option D: over the measurement without planted bounds sceImeOpen's `(void *)`
/// rests on a floor alone, so
/// the declaration shows what the header declares, `sceImeOpen()`, the findings say it is pending and what
/// it waits for, and the file still saves. The control is [`arg0_is_shown_and_never_written`],
/// over planted bounds.
#[test]
fn a_pending_entry_is_shown_unspecified_and_says_what_it_waits_for() {
    let tree = Tree::new("pending");
    support::ime::write_measured(&tree.0.join("measured/ps4/libSceIme"));
    let mut session = tree.session();
    let nid = atlas_shared::nid("sceImeOpen");
    let shown = declared(&session, &nid);
    assert!(shown.contains("●int32_t ◐sceImeOpen(○);"), "{shown}");
    let findings = session.function_findings(&nid);
    let pending = findings
        .iter()
        .find(|(k, _)| *k == "pending")
        .expect("a pending finding");
    assert!(
        pending.1.starts_with(
            "waiting for exact arity: no integer ceiling; no float ceiling; no stack ceiling"
        ),
        "{pending:?}"
    );
    session.save().expect("a pending list saves");
    assert!(tree.header().contains("int32_t sceImeOpen();"));
}
