// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.97: `check` refuses a text that no generated file may publish, with the words and what
//! to write instead. Each kind is planted in each text that is published, beside a near text that
//! passes and a text nothing publishes, which may say it. That the planted texts are published
//! where nothing refuses them is atlas-generate's test (tests/site.rs there), over the
//! generator itself. Every name, address and path here is invented.

mod support;

use atlas_choices::names::{self, Fault};
use atlas_choices::published::{self, NOT_PUBLISHABLE};
use atlas_external::freebsd_doc::Docs;
use serde_json::{json, Map, Value};

const FUNCTION: &str = "sceTinyOpen";

/// A source with a text of its own.
fn string() -> Value {
    json!({"for": ["name"], "kind": "sony-string", "image": "tiny.sprx", "at": "0x10",
           "text": "plain"})
}

/// A names document with a text in every place that publishes one, and in those that do not.
fn document(library: &str) -> Value {
    json!({
        "schema": names::SCHEMA,
        "library": library,
        "functions": [{
            "function": FUNCTION, "returns": "int32_t", "sources": [string()],
            "arity": {"value": 1, "sources": [string()]},
            "doc": "Opens it.", "returns_doc": "Zero.", "note": "Plain.",
            "params": [{"name": "mode", "type": "int32_t", "doc": "The mode.", "note": "Plain.",
                        "sources": [string()]}],
            "errors": [{"code": "0x80B80002", "text": "It is open.", "sources": [string()]}],
        }],
        "structures": [{
            "structure": "TinyThing", "note": "Plain.", "sources": [string()],
            "fields": [{"offset": 0, "name": "first", "type": "int32_t", "note": "Plain.",
                "sources": [string()]}],
        }],
        "constants": [{
            "set": "TinyMode", "kind": "enum", "base": "int32_t", "note": "Plain.",
            "values": [{"value": 1, "name": "TINY_ONE", "note": "Plain.", "sources": [string()]}],
        }],
        "objects": [{"nid": "f7uOxY9mM1U", "name": "tiny_object", "type": "uint64_t",
                     "sources": [string()]}],
    })
}

/// The texts of a manual page's section: where each is in the document, and where a fault says.
const PROSE: &[(&str, &str)] = &[
    ("/functions/0/doc", "functions.sceTinyOpen.doc"),
    (
        "/functions/0/returns_doc",
        "functions.sceTinyOpen.returns_doc",
    ),
    (
        "/functions/0/params/0/doc",
        "functions.sceTinyOpen.params[0].doc",
    ),
    (
        "/functions/0/errors/0/text",
        "functions.sceTinyOpen.errors[0].text",
    ),
];
/// The texts published as evidence, or on a constant's line of the header.
const EVIDENCE: &[(&str, &str)] = &[
    (
        "/functions/0/sources/0/text",
        "functions.sceTinyOpen.sources[0]",
    ),
    (
        "/functions/0/arity/sources/0/text",
        "functions.sceTinyOpen.arity.sources[0]",
    ),
    (
        "/functions/0/params/0/sources/0/text",
        "functions.sceTinyOpen.params[0].sources[0]",
    ),
    (
        "/functions/0/errors/0/sources/0/text",
        "functions.sceTinyOpen.errors[0].sources[0]",
    ),
    (
        "/structures/0/sources/0/text",
        "structures.TinyThing.sources[0]",
    ),
    ("/objects/0/sources/0/text", "objects[0].sources[0]"),
    (
        "/functions/0/params/0/note",
        "functions.sceTinyOpen.params[0].note",
    ),
    (
        "/structures/0/fields/0/note",
        "structures.TinyThing.fields[0].note",
    ),
    (
        "/structures/0/fields/0/sources/0/text",
        "structures.TinyThing.fields[0].sources[0]",
    ),
    (
        "/constants/0/values/0/sources/0/text",
        "constants[0].values[0].sources[0]",
    ),
];
/// The texts nothing publishes.
const PRIVATE: &[&str] = &[
    "/functions/0/note",
    "/structures/0/note",
    "/constants/0/note",
    "/constants/0/values/0/note",
];

/// What is never published in any file: a planted text, the words the refusal quotes, and a near
/// text that passes.
const SHAPES: &[(&str, &str, &str)] = &[
    (
        "It does 149e0 push rbp first.",
        "149e0 push rbp",
        "It does push one of 1490 items first.",
    ),
    (
        "It ends in 149e0 ret there.",
        "149e0 ret there.",
        "It ends in 1490 returns there.",
    ),
    (
        "It begins with \\x7f\\x45\\x4c\\x46.",
        "\\x7f\\x45\\x4c\\x46",
        "It begins with \\x7f\\x45\\x4c.",
    ),
    ("It returns uVar3.", "uVar3", "It returns a variable, var3."),
    (
        "One of 0x39, 0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88.",
        "0x39, 0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87,",
        "One of 0x39, and 0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87.",
    ),
    (
        "It is in /Users/planted/dump/tiny.sprx here.",
        "/Users/planted/dump/tiny.sprx",
        "It is in /system/common/lib/tiny.sprx here.",
    ),
    (
        "It prints 09:41:07.512 <118>tiny begins.",
        "09:41:07.512 <118>tiny begins.",
        "It ends at 09:41:07.512 with done.",
    ),
];

/// What a manual page's section does not say, as [`SHAPES`].
const LEARNED: &[(&str, &str, &str)] = &[
    ("It is open (ABI-43).", "ABI-43", "It is open (the ABI's)."),
    (
        "It is open, decision-24.",
        "decision-24",
        "It is a decision.",
    ),
    (
        "Its method is a guess.",
        "method",
        "The input method starts.",
    ),
    (
        "It reads address 0x98.",
        "address 0x98",
        "It reads offset 0x98.",
    ),
    (
        "The method is a guess.",
        "method",
        "The compression method, sort method, authentication method, or a virtual method.",
    ),
    (
        "It is at 0x98 there.",
        "at 0x98",
        "It is at offset 0x98, 0x28 bytes.",
    ),
    (
        "It is open in run 2026-01-02-tiny-1b.",
        "2026-01-02-tiny-1b",
        "It counts from 2026-01-02 on.",
    ),
    (
        "It is open on firmware 11.00 alone.",
        "firmware 11.00",
        "It is open before SDK 11.00 alone.",
    ),
];

fn planted(at: &str, text: &str) -> Map<String, Value> {
    let mut doc = document("libSceTiny");
    *doc.pointer_mut(at).expect("a text of the document") = json!(text);
    doc.as_object().expect("an object").clone()
}

/// The refusals of `doc` by each door: an edit's (`document_faults`) and check's own report. The
/// two are one list.
fn refused(doc: &Map<String, Value>) -> Vec<Fault> {
    let only = |faults: Vec<Fault>| -> Vec<Fault> {
        faults
            .into_iter()
            .filter(|f| f.code == NOT_PUBLISHABLE)
            .collect()
    };
    let edit = only(names::document_faults(doc, &Value::Null));
    let measured = json!({"library": doc["library"], "functions": {}, "structures": {}});
    let check = only(support::check(doc, &measured));
    assert_eq!(edit, check, "one rule at both doors");
    edit
}

/// `text` planted at `at` is refused once, at `place`, quoting `words` and saying what to write.
fn assert_refused(at: &str, place: &str, text: &str, words: &str) {
    let found = refused(&planted(at, text));
    let [fault] = found.as_slice() else {
        panic!("{at}: {text:?}: {found:?}");
    };
    assert_eq!(fault.at, place, "{text:?}");
    assert!(
        fault.message.contains(&format!("`{words}")),
        "{words:?} is not quoted: {}",
        fault.message
    );
    let instead = ["Leave", "Say", "Write", "Name", "Keep"];
    assert!(
        instead
            .iter()
            .any(|w| fault.message.contains(&format!(". {w} "))),
        "nothing to write instead: {}",
        fault.message
    );
}

#[test]
fn a_text_never_published_is_refused_in_every_text_that_is_and_a_near_text_passes() {
    assert_eq!(refused(&planted("/functions/0/doc", "Opens it.")), []);
    for (text, words, near) in SHAPES {
        for (at, place) in PROSE.iter().chain(EVIDENCE) {
            assert_refused(at, place, text, words);
            assert_eq!(refused(&planted(at, near)), [], "{at}: {near:?}");
        }
        for at in PRIVATE {
            assert_eq!(refused(&planted(at, text)), [], "nothing publishes {at}");
        }
    }
}

/// A manual page's sections say facts; the evidence says how each was learned, on purpose.
#[test]
fn how_a_fact_was_learned_is_refused_in_a_page_s_section_and_not_in_the_evidence() {
    for (text, words, near) in LEARNED {
        for (at, place) in PROSE {
            assert_refused(at, place, text, words);
            assert_eq!(refused(&planted(at, near)), [], "{at}: {near:?}");
        }
        for at in EVIDENCE.iter().map(|(at, _)| at).chain(PRIVATE) {
            assert_eq!(refused(&planted(at, text)), [], "{at}: {text:?}");
        }
    }
    let nid = atlas_shared::nid(FUNCTION);
    assert_refused(PROSE[0].0, PROSE[0].1, &format!("It is {nid}."), &nid);
    let other = atlas_shared::nid("sceTinyClose");
    assert_eq!(
        refused(&planted(PROSE[0].0, &format!("It is {other}."))),
        []
    );
}

/// A rule that depends on where the text stands takes the place into account, as over the page.
#[test]
fn the_place_of_a_text_decides_as_it_does_on_the_page() {
    // ERRORS writes an error as the value returned, whatever word is before it.
    let value = "It is open at 0x80B80002.";
    assert_eq!(refused(&planted("/functions/0/errors/0/text", value)), []);
    assert_refused(PROSE[0].0, PROSE[0].1, value, "at 0x80B80002");
    // SCE's error base is a value in every section, another value after `at` is an address.
    assert_eq!(
        refused(&planted(PROSE[0].0, "It starts at 0x80020000.")),
        []
    );
    assert_refused(
        PROSE[0].0,
        PROSE[0].1,
        "It starts at 0x80020001.",
        "at 0x80020001",
    );
    // DESCRIPTION lists a parameter's text right after the parameter's name.
    let mut doc = planted("/functions/0/params/0/doc", "0x10 or more.");
    assert_eq!(refused(&doc), []);
    doc["functions"][0]["params"][0]["name"] = json!("address");
    assert_eq!(refused(&doc).len(), 1, "address 0x10");
    // In an HTTP library a method is the request's.
    let request = "The method of the request.";
    let mut doc = document("libSceHttp");
    doc["functions"][0]["doc"] = json!(request);
    assert_eq!(refused(doc.as_object().unwrap()), []);
    assert_refused(PROSE[0].0, PROSE[0].1, request, "method");
}

/// Several words of one kind are one refusal that quotes each; two kinds are two.
#[test]
fn one_refusal_names_every_word_of_its_kind() {
    let found = refused(&planted(
        PROSE[0].0,
        "It reads address 0x98, then address 0x4c8, then address 0x98 again, in ABI-43.",
    ));
    let [address, task] = found.as_slice() else {
        panic!("{found:?}");
    };
    assert!(
        address
            .message
            .contains("says `address 0x98`, `address 0x4c8`:"),
        "{}",
        address.message
    );
    assert!(task.message.contains("`ABI-43`"), "{}", task.message);
    // The shapes quote each word too: a text is repaired at once.
    let found = refused(&planted(
        PROSE[0].0,
        "It is uVar1 of param_2 in /Users/a/b and /home/c/d by 149e0 push rbp, 149e4 ret here, \
         \\x01\\x02\\x03\\x04 or \\x05\\x06\\x07\\x08\\x09, 09:41:07.512 <118>a\n09:41:07.513 <118>b",
    ));
    let said: Vec<&str> = found.iter().map(|f| f.message.as_str()).collect();
    for words in [
        "`uVar1`, `param_2`:",
        "`/Users/a/b`, `/home/c/d`",
        "`149e0 push rbp,`, `149e4 ret here,`",
        "`\\x01\\x02\\x03\\x04`, `\\x05\\x06\\x07\\x08\\x09`",
        "`09:41:07.512 <118>a`, `09:41:07.513 <118>b`",
    ] {
        assert!(said.iter().any(|m| m.contains(words)), "{words}: {said:#?}");
    }
    let bytes = said.iter().find(|m| m.contains("x01")).expect("bytes");
    assert!(
        bytes.contains("four or more bytes") && !bytes.contains("eight"),
        "{bytes}"
    );
}

/// A text of a variant for one firmware or one SDK is published with it, and is held alike.
#[test]
fn a_variant_s_text_is_held_too() {
    let mut doc = planted(PROSE[0].0, "It reads address 0x98.");
    doc["functions"][0]["when"] = json!({"firmware": ["1.00"]});
    assert_eq!(refused(&doc).len(), 1);
}

/// A name that the decompiler made up is no name of a declaration, in every place that has one,
/// and no part of a type. The controls: a name near it, and the function's own `note`.
#[test]
fn a_name_the_decompiler_made_up_is_refused_in_every_declaration() {
    let places = [
        (
            "/functions/0/params/0/name",
            "functions.sceTinyOpen.params[0].name",
        ),
        (
            "/structures/0/fields/0/name",
            "structures.TinyThing.fields[0].name",
        ),
        ("/structures/0/structure", "structures[0].structure"),
        ("/constants/0/set", "constants[0].set"),
        ("/constants/0/values/0/name", "constants[0].values[0].name"),
        ("/objects/0/name", "objects[0].name"),
    ];
    for (at, place) in places {
        for name in ["local_18", "param_2", "uVar1", "in_RAX", "fn_149e0"] {
            assert_refused(at, place, name, &format!("{name}`"));
        }
        for near in ["local_size", "param_count", "var1", "in_size", "fn_add"] {
            assert_eq!(refused(&planted(at, near)), [], "{at}: {near}");
        }
    }
    let callback = "void (*)(void *param_2)";
    for (at, place) in [
        (
            "/functions/0/params/0/type",
            "functions.sceTinyOpen.params[0].type",
        ),
        (
            "/structures/0/fields/0/type",
            "structures.TinyThing.fields[0].type",
        ),
        ("/functions/0/returns", "functions.sceTinyOpen.returns"),
    ] {
        assert_refused(at, place, callback, "param_2`");
        assert_eq!(refused(&planted(at, "void (*)(void *argument)")), []);
    }
}

/// The first sentence of a function's doc is the page's one line, which mandoc takes without
/// punctuation at its end. The controls: the full stop, the same mark later in the doc, and a doc
/// of a parameter, which is no such line.
#[test]
fn a_one_line_that_ends_in_a_delimiter_is_refused_with_controls() {
    for end in [",", ":", ";", "?", "!", "…", "?!", "]", "|"] {
        let text = format!("Opens the pad{end}");
        let found = refused(&planted(PROSE[0].0, &text));
        let [fault] = found.as_slice() else {
            panic!("{text}: {found:?}");
        };
        assert_eq!(fault.at, PROSE[0].1);
        let last = format!("`{text}`");
        assert!(fault.message.contains(&last), "{}", fault.message);
        assert_eq!(refused(&planted(PROSE[2].0, &text)), [], "a parameter's");
        let later = format!("Opens the pad. It is open{end}");
        assert_eq!(refused(&planted(PROSE[0].0, &later)), [], "{later}");
    }
    for text in ["Opens it.", "Opens it", "Opens it...", "Opens (it)."] {
        assert_eq!(refused(&planted(PROSE[0].0, text)), [], "{text}");
    }
}

/// An edit is held by the texts of the entries it changes, with the faults check has of them: the
/// text it leaves alone is read in neither document.
#[test]
fn an_edit_reads_the_texts_of_the_entries_it_changed() {
    let mut before = document("libSceTiny");
    let mut other = before["functions"][0].clone();
    other["function"] = json!("sceTinyClose");
    other["doc"] = json!("It reads address 0x4c8.");
    before["functions"].as_array_mut().unwrap().push(other);
    let mut after = before.clone();
    after["functions"][0]["doc"] = json!("It reads address 0x98.");
    let (before, after) = (before.as_object().unwrap(), after.as_object().unwrap());
    let (had, now) = published::faults_changed(before, after);
    assert_eq!(had, []);
    assert_eq!(now.len(), 1, "{now:?}");
    assert!(published::faults(after).contains(&now[0]));
    assert_eq!(published::faults(after).len(), 2, "control: the whole file");
    // The other way round, the edit that repairs it.
    let (had, now) = published::faults_changed(after, before);
    assert_eq!((had.len(), now.len()), (1, 0));
    // Another library reads another way.
    let mut http = before.clone();
    http.insert("library".into(), json!("libSceHttp"));
    assert_eq!(published::faults_changed(before, &http).1.len(), 1);
}

const TREE: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";
const LATER: &str = "decade00decade00decade00decade00decade00";

/// Two trees of one page written for this test, which the function names in its `see_also` or is
/// matched to; the later one says DESCRIPTION in other words, and has a page the first refers to.
fn docs(scratch: &support::Scratch) -> Docs {
    let page = |said: &str| {
        format!(
            ".\\\" Written for this test.
.Dd September 29, 2026
.Dt TINYLINK 2
.Os
.Sh NAME
.Nm tinylink
.Nd take the tiny entry away
.Sh SYNOPSIS
.Ft int
.Fn tinylink \"const char *path\"
.Sh DESCRIPTION
{said}
See
.Xr tinyother 3 .
.Sh ERRORS
The call of this test fails when nothing at all has that name.
"
        )
    };
    let other = ".Dd September 29, 2026
.Dt TINYOTHER 3
.Os
.Sh NAME
.Nm tinyother
.Nd the other tiny page
.Sh DESCRIPTION
Another page of this test says what a third one never would.
";
    let first = "The call of this test takes away the entry that its caller names.";
    let later = "This later call removes whatever entry the path of its caller leads to.";
    let mut docs = Docs::default();
    for (dir, said, commit) in [("first", first, TREE), ("later", later, LATER)] {
        let root = scratch.0.join(dir);
        let dir = root.join("lib/libc/sys");
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(dir.join("tinylink.2"), page(said)).expect("write");
        std::fs::write(dir.join("tinyother.3"), other).expect("write");
        docs = docs
            .with_tree(&root, &format!("test @ {}", &commit[..12]), commit)
            .expect("the tree scans");
    }
    docs.live = true;
    docs
}

const COPY: &str = "Takes away the entry that its caller names, now.";
const COPY_LATER: &str = "Removes whatever entry the path of its caller leads to.";
const COPY_OTHER: &str = "This test says what a third one never would.";

/// The copies `doc` is refused for, its function measured as `record` and `alone` declared from
/// the measurement; `declared` is what the headers declare.
fn copies(doc: &Value, record: Value, known: &str, declared: &str, docs: &Docs) -> Vec<Fault> {
    let nid = atlas_shared::nid(FUNCTION);
    let names = doc.as_object().unwrap();
    let alone = match names["functions"].as_array().unwrap().is_empty() {
        true => vec![(FUNCTION.to_string(), nid.clone())],
        false => Vec::new(),
    };
    let measured = json!({"library": "libSceTiny", "functions": {nid.as_str(): record}});
    published::copied(
        names,
        &published::Beside {
            measured: &measured,
            known: &|n| (n == nid && !known.is_empty()).then(|| known.to_string()),
            alone: &alone,
            declared: &|n| n == declared,
            kernel_errors: true,
            docs,
        },
    )
    .expect("the pages read")
}

/// Eight words in a row of a page the library's functions refer to are FreeBSD's, in any text of a
/// page's and in either tree, whether a person names the page or the measurement matches it. The
/// controls: seven words, a function matched to nothing, and a section carried, which is published
/// under its notice, while the rest of its page still is not.
#[test]
fn a_text_that_copies_a_page_its_library_refers_to_is_refused_with_controls() {
    let scratch = support::Scratch::new("copied");
    let docs = docs(&scratch);
    let found = |doc: &Value| copies(doc, Value::Null, "", "", &docs);
    let mut doc = document("libSceTiny");
    doc["functions"][0]["doc"] = json!(COPY);
    assert_eq!(found(&doc), [], "control: no page is referred to");
    for (key, page) in [
        ("see_also", json!(["tinylink(2)"])),
        ("freebsd_page", json!("tinylink(2)")),
    ] {
        let mut doc = doc.clone();
        doc["functions"][0][key] = page;
        let faults = found(&doc);
        let [fault] = faults.as_slice() else {
            panic!("{key}: {faults:?}");
        };
        assert_eq!(fault.at, "functions.sceTinyOpen.doc");
        assert!(
            fault
                .message
                .contains("`takes away the entry that its caller names`"),
            "{}",
            fault.message
        );
        doc["functions"][0]["doc"] = json!(COPY_LATER);
        assert_eq!(found(&doc).len(), 1, "{key}: the later tree's words");
        doc["functions"][0]["doc"] = json!("Takes away the entry that its caller opened.");
        assert_eq!(found(&doc), [], "control: seven words");
        doc["functions"][0]["doc"] = json!("Opens it.");
        assert_eq!(found(&doc), []);
        doc["functions"][0]["returns_doc"] = json!(COPY);
        assert_eq!(found(&doc).len(), 1);
        doc["functions"][0]["returns_doc"] = json!(format!("{COPY} Never. {COPY_LATER}"));
        let faults = found(&doc);
        assert!(
            faults[0]
                .message
                .contains("caller names`, `removes whatever"),
            "each copy is quoted: {faults:?}"
        );
    }
    let page = docs.trees[0].dir.join("lib/libc/sys/tinylink.2");
    let text = atlas_external::freebsd_carry::of_page(&std::fs::read_to_string(page).unwrap());
    let ids: Vec<&str> = text.sections["DESCRIPTION"]
        .iter()
        .map(|p| p.id.as_str())
        .collect();
    doc["functions"][0]["freebsd_page"] = json!("tinylink(2)");
    doc["functions"][0]["carry"] = json!([{"section": "DESCRIPTION", "paragraphs": ids}]);
    assert_eq!(found(&doc), [], "the section is carried");
    doc["functions"][0]["doc"] = json!("The call of this test fails when nothing at all has it.");
    assert_eq!(found(&doc).len(), 1, "ERRORS is not carried");
    // What the carried section names, the page refers to, unless a header of ours declares it.
    doc["functions"][0]["doc"] = json!(COPY_OTHER);
    assert_eq!(found(&doc).len(), 1, "a page the carried section names");
    assert_eq!(
        copies(&doc, Value::Null, "", "tinyother", &docs),
        [],
        "ours in section 3"
    );
    doc["functions"][0]["carry"] = json!([]);
    assert_eq!(found(&doc), [], "control: nothing names it");
}

/// A function the measurement matches to a page refers to it with no key in names/, whether names/
/// has an entry for it or the header declares it from the measurement alone.
#[test]
fn a_page_the_measurement_matches_is_held_too_with_controls() {
    let scratch = support::Scratch::new("matched");
    let docs = docs(&scratch);
    let mut doc = document("libSceTiny");
    for copy in [COPY, COPY_LATER] {
        doc["functions"][0]["doc"] = json!(copy);
        assert_eq!(copies(&doc, json!({}), "tinylink", "", &docs).len(), 1);
        assert_eq!(copies(&doc, json!({}), "tinyunlink", "", &docs), []);
        let mut none = doc.clone();
        none["functions"][0]["freebsd_page"] = json!("none");
        assert_eq!(copies(&none, json!({}), "tinylink", "", &docs), []);
        // Of a function with no entry, over the text of a structure's field.
        let mut alone = document("libSceTiny");
        alone["functions"] = json!([]);
        alone["structures"][0]["fields"][0]["note"] = json!(copy);
        assert_eq!(copies(&alone, json!({}), "tinylink", "", &docs).len(), 1);
        assert_eq!(copies(&alone, json!({}), "", "", &docs), []);
    }
    // The trees are asked for only where a text is long enough to copy them.
    assert!(published::may_copy(doc.as_object().unwrap()));
    let mut short = Map::new();
    short.insert(
        "functions".into(),
        json!([{"function": FUNCTION, "doc": "Opens it."}]),
    );
    assert!(!published::may_copy(&short));
}
