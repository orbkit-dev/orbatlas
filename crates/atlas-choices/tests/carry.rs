// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ps4-abi decision-40, ABI-158: the sections of the FreeBSD page matched to a function that a names file
//! carries, held to the pinned trees and to the measurement. The page is one this test writes (its
//! notice and its prose are ours, not FreeBSD's), in a tree of its own, so its answer is known by
//! construction; the function is libkernel's sceKernelUnlink as a measurement written for the test has
//! it, an errno-wrapper whose template matches it to unlink(2). Each check beside the control that
//! shows it failing. What a manual page renders of a carry is atlas-generate's.

use std::collections::BTreeMap;

mod support;

use atlas_choices::carry;
use atlas_external::freebsd_carry;
use atlas_external::freebsd_doc::Docs;
use serde_json::{json, Map, Value};

use support::Scratch;

/// The notice the test's page carries: its own words, in the shape of a BSD notice.
const NOTICE: &str = ".\\\" Copyright (c) 2026 the ps4-abi test of decision-40.
.\\\" Written for this test: redistribute it as the BSD licence lets you.
.\\\"";

/// The page this test writes for unlink, shaped as FreeBSD 11's: a notice, a SYNOPSIS FreeBSD's
/// prototype agrees with, a DESCRIPTION of two paragraphs (unlink's, naming `path`; unlinkat's,
/// naming `fd`), and ERRORS of two paragraphs, each with its list (unlink's; unlinkat's, naming
/// `fd`, a `.Pp` inside its list that splits nothing).
fn page() -> String {
    format!(
        "{NOTICE}
.Dd September 29, 2026
.Dt UNLINK 2
.Os
.Sh NAME
.Nm unlink ,
.Nm unlinkat
.Nd remove the test's entry
.Sh SYNOPSIS
.Ft int
.Fn unlink \"const char *path\"
.Ft int
.Fn unlinkat \"int fd\" \"const char *path\"
.Sh DESCRIPTION
The
.Fn unlink
call of this test takes away the entry at
.Fa path .
.Pp
The
.Fn unlinkat
call takes it away relative to
.Fa fd .
.Sh RETURN VALUES
.Rv -std unlink
.Sh ERRORS
The
.Fn unlink
call fails if:
.Bl -tag -width Er
.It Bq Er ENOENT
Nothing is at
.Fa path .
.Pp
Not even a link.
.El
.Pp
The
.Fn unlinkat
call fails too if:
.Bl -tag -width Er
.It Bq Er EBADF
.Fa fd
is no descriptor.
.El
.Sh SEE ALSO
.Xr rmdir 2
"
    )
}

/// A page with no SYNOPSIS for its name, which only a person can match: its one line comes from
/// the transposition of the pages persons matched (ps4-abi decision-40's amendment).
const INTRO: &str = ".\\\" Written for this test.
.Dd September 29, 2026
.Dt INTRO 2
.Os
.Sh NAME
.Nm intro
.Nd introduction to the test's calls
.Sh DESCRIPTION
The calls of this test.
";

const COMMIT: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

/// A tree holding `text` as `lib/libc/sys/unlink.2`, and the docs over it alone.
fn tree(scratch: &Scratch, text: &str) -> Docs {
    let dir = scratch.0.join("lib/libc/sys");
    std::fs::create_dir_all(&dir).expect("mkdir");
    std::fs::write(dir.join("unlink.2"), text).expect("write");
    std::fs::write(dir.join("intro.2"), INTRO).expect("write");
    Docs::default()
        .with_tree(&scratch.0, "test @ c0ffee00c0ff", COMMIT)
        .expect("the tree scans")
}

/// libkernel's measurement of sceKernelUnlink, written for these tests (decision-22: no file of the
/// reference data is read here): an errno-wrapper (ps4-abi ABI-43) whose callee is the export
/// ps4libdoc would name unlink, and those names, by NID.
struct Inputs {
    measured: Value,
    known: BTreeMap<String, String>,
}

fn inputs() -> &'static Inputs {
    static INPUTS: std::sync::OnceLock<Inputs> = std::sync::OnceLock::new();
    INPUTS.get_or_init(|| {
        let callee = atlas_shared::nid("unlink");
        let errno = atlas_shared::nid("__error");
        let measured = json!({"functions": {nid(): {
            "nid": nid(), "library": "libkernel", "address": "0x2000",
            "arity": {"floor": {"value": 1, "source": "the callee itself at 0x2000",
                                "assumes": "one path", "method": "sigprobe run of the callee",
                                "task": "ABI-1"}},
            "errno_wrapper": {"callee": "0x2100", "callee_nid": callee, "errno_function": "0x2200",
                              "errno_function_nid": errno, "error": "0x80020000 | errno",
                              "success": "the callee's result", "method": "written for the test",
                              "assumes": "nothing: written for the test", "task": "ABI-43"},
        }}});
        let known = BTreeMap::from([
            (callee, "unlink".to_string()),
            (errno, "__error".to_string()),
            (nid(), "sceKernelUnlink".to_string()),
        ]);
        Inputs { measured, known }
    })
}

/// A names document with sceKernelUnlink's entry as `extra` adds to it.
fn names(extra: Value) -> Map<String, Value> {
    let mut entry = json!({
        "function": "sceKernelUnlink",
        "returns": "int",
        "params": [{"name": "path", "type": "char *", "sources": [
            {"for": ["name", "type"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"}
        ]}],
        "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"}],
    });
    for (k, v) in extra.as_object().expect("an object") {
        entry[k] = v.clone();
    }
    let mut doc = Map::new();
    doc.insert("schema".into(), json!(atlas_choices::names::SCHEMA));
    doc.insert("library".into(), json!("libkernel"));
    doc.insert("functions".into(), json!([entry]));
    doc.insert("structures".into(), json!([]));
    doc
}

fn nid() -> String {
    atlas_shared::nid("sceKernelUnlink")
}

fn faults(names_doc: &Map<String, Value>, measured: &Value, docs: &Docs) -> Vec<(String, String)> {
    let i = inputs();
    carry::faults(names_doc, measured, &|n| i.known.get(n).cloned(), docs)
        .into_iter()
        .map(|f| (f.at, f.code.to_string()))
        .collect()
}

/// The ids of `section`'s paragraphs of `text`, in order.
fn ids(text: &str, section: &str) -> Vec<String> {
    freebsd_carry::of_page(text).sections[section]
        .iter()
        .map(|p| p.id.clone())
        .collect()
}

/// `carry` for the paragraphs at `at` of each section of `text`.
fn carry_of(text: &str, at: &[(&str, &[usize])]) -> Value {
    Value::Array(
        at.iter()
            .map(|(s, idx)| {
                let all = ids(text, s);
                json!({"section": s, "paragraphs": idx.iter().map(|i| all[*i].clone()).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

/// A person's match overrides the measurement's, and says so; `none` removes it, and then nothing can
/// be carried. The control is the automatic match itself, above.
#[test]
fn a_persons_match_overrides_the_measurement_and_none_removes_it() {
    let scratch = Scratch::new("person");
    let docs = tree(&scratch, &page());
    let i = inputs();
    let known = |n: &str| i.known.get(n).cloned();
    let record = i.measured["functions"].get(nid());
    let by_person = names(json!({"freebsd_page": "intro(2)"}));
    let m = freebsd_carry::matched(&docs, &nid(), record, by_person["functions"].get(0), &known)
        .expect("intro(2)");
    assert_eq!(
        ("intro", "2", "lib/libc/sys/intro.2", true),
        (
            m.name.as_str(),
            m.section.as_str(),
            m.page.as_str(),
            m.by_person
        )
    );
    assert!(
        m.origin("LICENCE", 1)
            .contains("matched to the function by a person"),
        "{}",
        m.origin("LICENCE", 1)
    );
    let none = names(json!({"freebsd_page": "none"}));
    assert_eq!(
        None,
        freebsd_carry::matched(&docs, &nid(), record, none["functions"].get(0), &known)
    );
}

// --- what check refuses --------------------------------------------------------------------------

/// Each refusal with its own code, beside the entry that differs only in what it refuses.
#[test]
fn check_refuses_each_contradiction_with_its_code() {
    let scratch = Scratch::new("check");
    let mut docs = tree(&scratch, &page());
    docs.live = true;
    let measured = inputs().measured.clone();
    let text = page();
    let at = |code: &str, found: &[(String, String)]| {
        found
            .iter()
            .find(|(_, c)| c == code)
            .map(|(a, _)| a.clone())
    };

    let f = faults(
        &names(json!({"freebsd_page": "nosuch(2)"})),
        &measured,
        &docs,
    );
    assert_eq!(
        Some("functions.sceKernelUnlink.freebsd_page".to_string()),
        at("freebsd-page-not-pinned", &f)
    );
    let f = faults(
        &names(json!({"freebsd_page": "unlink(2)"})),
        &measured,
        &docs,
    );
    assert_eq!(None, at("freebsd-page-not-pinned", &f), "control: {f:?}");

    let errors0 = carry_of(&text, &[("ERRORS", &[0])]);
    let f = faults(
        &names(json!({"freebsd_page": "none", "carry": errors0})),
        &measured,
        &docs,
    );
    assert_eq!(
        Some("functions.sceKernelUnlink.carry".to_string()),
        at("carry-unmatched", &f)
    );
    let f = faults(&names(json!({"carry": errors0})), &measured, &docs);
    assert!(f.is_empty(), "control, matched by measurement: {f:?}");

    // RETURN VALUES under SCE's errno conversion, which sceKernelUnlink's measurement shows.
    let rv = carry_of(&text, &[("RETURN VALUES", &[0])]);
    let f = faults(&names(json!({"carry": rv})), &measured, &docs);
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-errno-return-values", &f)
    );
    let mut converting_nothing = measured.clone();
    if let Some(r) = converting_nothing["functions"][nid()].as_object_mut() {
        r.remove("errno_conversion");
        r.remove("forwarder");
        r.remove("errno_wrapper");
    }
    let f = faults(
        &names(json!({"freebsd_page": "unlink(2)", "carry": rv})),
        &converting_nothing,
        &docs,
    );
    assert_eq!(None, at("carry-errno-return-values", &f), "control: {f:?}");

    // A chosen paragraph naming a parameter the entry lacks: unlinkat's, naming `fd`.
    let both = carry_of(&text, &[("ERRORS", &[0, 1])]);
    let f = faults(&names(json!({"carry": both})), &measured, &docs);
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-unknown-parameter", &f)
    );
    let f = faults(&names(json!({"carry": errors0})), &measured, &docs);
    assert_eq!(None, at("carry-unknown-parameter", &f), "control: {f:?}");

    // A paragraph the page no longer has.
    let gone = json!([{"section": "ERRORS", "paragraphs": ["deadbeef"]}]);
    let f = faults(&names(json!({"carry": gone})), &measured, &docs);
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-paragraph-gone", &f)
    );
    assert_eq!(
        None,
        at(
            "carry-paragraph-gone",
            &faults(&names(json!({"carry": errors0})), &measured, &docs)
        )
    );
}

/// The shapes the file alone decides: `freebsd_page` is `name(section)` or `none`, with a source a
/// doc may cite; `carry` a list of `{section, paragraphs}`, each section once, each paragraph an id
/// once. Each against its control.
#[test]
fn the_file_alone_holds_the_shapes() {
    let measured = inputs().measured.clone();
    let codes = |extra: Value| -> Vec<(String, String)> {
        atlas_choices::names::document_faults(&names(extra), &measured)
            .into_iter()
            .map(|f| (f.at, f.code.to_string()))
            .collect()
    };
    let source = json!([{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                        {"for": ["freebsd_page"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "lib/libc/sys/unlink.2"}]);
    assert!(codes(json!({"freebsd_page": "unlink(2)", "sources": source})).is_empty());
    assert!(codes(json!({"freebsd_page": "none", "sources": source})).is_empty());
    let has = |found: Vec<(String, String)>, code: &str| found.iter().any(|(_, c)| c == code);
    assert!(has(
        codes(json!({"freebsd_page": "unlink", "sources": source})),
        "bad-freebsd-page"
    ));
    assert!(has(
        codes(json!({"freebsd_page": "unlink(2)"})),
        "missing-source"
    ));
    let measurement = json!([{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                             {"for": ["freebsd_page"], "kind": "measurement", "fact": "x"}]);
    assert!(has(
        codes(json!({"freebsd_page": "unlink(2)", "sources": measurement})),
        "bad-source"
    ));

    let good = json!([{"section": "DESCRIPTION", "paragraphs": ["0123abcd"]},
                      {"section": "ERRORS", "paragraphs": ["0123abcd", "89ef4567"]}]);
    assert!(codes(json!({"carry": good})).is_empty());
    for bad in [
        json!([]),
        json!(["DESCRIPTION"]),
        json!([{"section": "HISTORY", "paragraphs": ["0123abcd"]}]),
        json!([{"section": "ERRORS", "paragraphs": []}]),
        json!([{"section": "ERRORS", "paragraphs": ["0123ABCD"]}]),
        json!([{"section": "ERRORS", "paragraphs": ["0123abcd", "0123abcd"]}]),
        json!([{"section": "ERRORS", "paragraphs": ["0123abcd"]}, {"section": "ERRORS", "paragraphs": ["89ef4567"]}]),
        json!([{"section": "ERRORS", "paragraphs": ["0123abcd"], "text": "x"}]),
    ] {
        let found = codes(json!({"carry": bad}));
        assert!(!found.is_empty(), "{bad}");
    }
}

/// A names file with a carry is written as it is read back.
#[test]
fn a_carry_is_written_as_it_is_read() {
    let doc = names(
        json!({"freebsd_page": "unlink(2)", "carry": carry_of(&page(), &[("DESCRIPTION", &[0]), ("ERRORS", &[0, 1])])}),
    );
    let text = atlas_choices::names::write(&doc, "");
    assert!(
        text.contains("  carry:\n  - {\"section\": \"DESCRIPTION\", \"paragraphs\": [\""),
        "{text}"
    );
    assert_eq!(doc, atlas_choices::names::read(&text).expect("read back"));
}

// --- the owner's example, on the pinned tree -------------------------------------------------------

/// ps4-abi decision-40's amendment, on FreeBSD 11's unlink(2) as pinned: sceKernelUnlink carries
/// DESCRIPTION's first paragraph and the first list of ERRORS, the paragraphs chosen by default; the
/// check accepts them (how the page renders is atlas-generate's). The control: unlinkat's paragraph of ERRORS, chosen too, is refused naming `fd`.
#[test]
fn sce_kernel_unlink_carries_the_pinned_unlink_2s_first_paragraphs() {
    let trees = atlas_testkit::pins::trees::<atlas_external::Tree>();
    let descriptions = atlas_external::freebsd_doc::pinned_descriptions(&trees).expect("described");
    let mut docs = Docs::of(
        &trees,
        &descriptions,
        std::path::Path::new("the pinned trees"),
    )
    .expect("the pinned trees");
    docs.live = true;
    let i = inputs();
    let known = |n: &str| i.known.get(n).cloned();
    let record = i.measured["functions"].get(nid());
    let plain = names(json!({}));
    let m = freebsd_carry::matched(&docs, &nid(), record, plain["functions"].get(0), &known)
        .expect("unlink(2), by measurement");
    assert_eq!("lib/libc/sys/unlink.2", m.page);
    let pinned = docs.page_text(&m).expect("the pinned page");
    let entry = &plain["functions"][0];
    let text = freebsd_carry::of_page(&pinned);
    let d = freebsd_carry::default_paragraphs(entry, &text.sections["DESCRIPTION"]);
    let e = freebsd_carry::default_paragraphs(entry, &text.sections["ERRORS"]);
    assert_eq!(vec![text.sections["DESCRIPTION"][0].id.clone()], d);
    assert_eq!(vec![text.sections["ERRORS"][0].id.clone()], e);
    // The ids docs/names-schema.md's example shows.
    assert_eq!(
        (vec!["eec4537d".to_string()], vec!["2d0101b6".to_string()]),
        (d.clone(), e.clone())
    );

    let doc =
        names(json!({"carry": carry_of(&pinned, &[("DESCRIPTION", &[0]), ("ERRORS", &[0])])}));
    let measured = i.measured.clone();
    assert_eq!(
        Vec::<(String, String)>::new(),
        faults(&doc, &measured, &docs)
    );
    let refused = faults(
        &names(json!({"carry": carry_of(&pinned, &[("ERRORS", &[0, 1])])})),
        &measured,
        &docs,
    );
    assert_eq!(
        vec![(
            "functions.sceKernelUnlink.carry[0]".to_string(),
            "carry-unknown-parameter".to_string()
        )],
        refused,
        "control"
    );
}

/// orbatlas decision-17: an errno-wrapper's ERRORS carried entry by entry. Its entries are held to
/// the page (one it does not list is refused, as one naming a parameter the entry lacks) and each
/// error to the pinned errno.h; an entry by entry carry on a function the measurement shows no
/// errno-wrapper is refused, and so is an error of the wrapper's own list errno.h does not define.
/// Each beside its control.
#[test]
fn an_errno_wrappers_errors_are_held_to_the_page_and_to_errno_h() {
    let scratch = Scratch::new("kernel");
    let docs = Docs {
        live: true,
        ..tree(&scratch, &page())
    };
    let measured = inputs().measured.clone();
    let at = |code: &str, f: &[(String, String)]| {
        f.iter().find(|(_, c)| c == code).map(|(a, _)| a.clone())
    };
    let entries = |keys: &[&str]| json!([{"section": "ERRORS", "errors": keys}]);
    let f = faults(
        &names(json!({"carry": entries(&["ENOENT"])})),
        &measured,
        &docs,
    );
    assert!(f.is_empty(), "{f:?}");
    let f = faults(
        &names(json!({"carry": entries(&["EINVAL"])})),
        &measured,
        &docs,
    );
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-error-gone", &f)
    );
    let f = faults(
        &names(json!({"carry": entries(&["EBADF"])})),
        &measured,
        &docs,
    );
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-unknown-parameter", &f),
        "unlinkat's names fd: {f:?}"
    );

    // The names check: errno.h, and the measurement.
    let check = |doc: &Map<String, Value>, m: &Value| -> Vec<(String, String)> {
        support::check(doc, m)
            .into_iter()
            .map(|f| (f.at, f.code.to_string()))
            .collect()
    };
    let ours = names(json!({"carry": entries(&["ENOENT"]),
        "errors": [{"code": "EBOGUS", "text": "Not one of FreeBSD's."}],
        "sources": [{"for": ["returns"], "kind": "freebsd", "commit": "5ed7eb0d97ba", "at": "sys/kern/syscalls.master:78"},
                    {"for": ["errors"], "kind": "reading", "image": "libkernel.sprx", "at": "0x10"}]}));
    let f = check(&ours, &measured);
    assert_eq!(
        Some("functions.sceKernelUnlink.errors[0]".to_string()),
        at("unknown-errno", &f),
        "{f:?}"
    );
    assert_eq!(None, at("carry-errors-not-errno-wrapper", &f), "{f:?}");
    for code in ["EINVAL", "0x80020016"] {
        let mut good = ours.clone();
        good["functions"][0]["errors"][0]["code"] = json!(code);
        let f = check(&good, &measured);
        assert_eq!(None, at("unknown-errno", &f), "control, {code}: {f:?}");
    }
    let mut bogus_key = ours.clone();
    bogus_key["functions"][0]["errors"][0]["code"] = json!("EINVAL");
    bogus_key["functions"][0]["carry"] = entries(&["EBOGUS"]);
    let f = check(&bogus_key, &measured);
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("unknown-errno", &f),
        "{f:?}"
    );
    let mut no_wrapper = measured.clone();
    no_wrapper["functions"][nid()]
        .as_object_mut()
        .expect("a record")
        .remove("errno_wrapper");
    let f = check(&ours, &no_wrapper);
    assert_eq!(
        Some("functions.sceKernelUnlink.carry[0]".to_string()),
        at("carry-errors-not-errno-wrapper", &f),
        "{f:?}"
    );
    // Control: not a wrapper, its own list is not held to errno.h (decision-17 is the wrapper's).
    assert_eq!(None, at("unknown-errno", &f), "{f:?}");
    // The shape: a key that is no error, and errors on a section other than ERRORS.
    let shape = |c: Value| -> Vec<String> {
        let doc = names(json!({ "carry": c }));
        check(&doc, &measured)
            .into_iter()
            .filter(|(_, c)| c == "bad-carry")
            .map(|(a, _)| a)
            .collect()
    };
    assert_eq!(
        1,
        shape(json!([{"section": "ERRORS", "errors": ["einval"]}])).len()
    );
    assert_eq!(
        1,
        shape(json!([{"section": "DESCRIPTION", "errors": ["EINVAL"]}])).len()
    );
    assert!(shape(entries(&["ENOENT", "EFAULT#2"])).is_empty());
}
