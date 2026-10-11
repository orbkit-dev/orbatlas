// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! names/ across versions as the generator declares them (ps4-abi ABI-117, decision-29 §2, §3): the `when`
//! variant covering the declared version is the one declared, over a synthetic second firmware
//! (tiny.c built twice, -DTINY_VERSIONS) and the synthetic SDK gates of ps4-abi ABI-112; and a header
//! is unchanged beside a second root that agrees with it (libSceIme's measurement written for the
//! tests, tests/ime). The checker's side of the same file is
//! atlas-choices' (tests/scopes.rs).
//!
//! The two measurements are atlas-choices' recorded ones (its tests/recorded/tiny-9.00.json and
//! tiny-11.00.json: ps4-abi's ingest at digest 559afa7d over atlas-testkit's tiny.c), read from
//! there rather than copied. Every refusal is paired with the accepted entry that differs from it
//! in the one thing it tests.

mod ime;
mod kernel;
mod support;

use std::path::Path;

use serde_json::Value;
use support::Scratch;

const LIBRARY: &str = "libSceTiny";
const GROWS: &str = "sceTinyGrows";
const GATE: &str = "sceTinySdkGate";

/// The older build (sceTinyGrows: 3 arguments, no sceTinyAddedLater) as 9.00, and the newer (4, and
/// the extra export) as 11.00.
fn docs() -> &'static (Value, Value) {
    static DOCS: std::sync::OnceLock<(Value, Value)> = std::sync::OnceLock::new();
    DOCS.get_or_init(|| {
        let read = |text: &str| serde_json::from_str(text).expect("recorded JSON");
        (
            read(include_str!(
                "../../atlas-choices/tests/recorded/tiny-9.00.json"
            )),
            read(include_str!(
                "../../atlas-choices/tests/recorded/tiny-11.00.json"
            )),
        )
    })
}

/// A function entry of `params` parameters (integers, then pointers from the third, as sceTinyGrows
/// and sceTinySdkGate use them), under `when` if given, in the file's own line format.
fn entry(name: &str, params: Option<usize>, when: Option<&str>) -> String {
    let mut text = format!("- function: \"{name}\"\n");
    if let Some(w) = when {
        text.push_str(&format!("  when: {w}\n"));
    }
    text.push_str("  returns: \"int32_t\"\n");
    if let Some(n) = params.filter(|n| *n > 0) {
        text.push_str("  params:\n");
        for i in 0..n {
            let ty = if (name == GATE && i == 1) || (name != GATE && i >= 2) {
                "int32_t *"
            } else {
                "int32_t"
            };
            text.push_str(&format!(
                "  - {{\"type\": \"{ty}\", \"sources\": [{{\"for\": [\"type\"], \"kind\": \
                 \"measurement\", \"fact\": \"widths[{i}]\"}}]}}\n"
            ));
        }
    }
    text.push_str(
        "  sources:\n  - {\"for\": [\"returns\"], \"kind\": \"measurement\", \"fact\": \"returns: \
         a 32-bit write to eax\"}\n",
    );
    text
}

/// A header's comments with their wrapping undone, as a reader reads a sentence the generator broke.
fn unwrapped(h: &str) -> String {
    let lines: Vec<&str> = h.lines().map(|l| l.trim_start_matches(" * ")).collect();
    lines.join(" ")
}

/// The header of libSceTiny generated from `names` over the two roots, as `ps4-abi generate` does.
fn header(names: &str, with_older: bool) -> Result<String, String> {
    let (older, newer) = docs();
    let s = Scratch::new("generate");
    std::fs::create_dir_all(s.join("names")).expect("mkdir");
    std::fs::write(s.join(&format!("names/{LIBRARY}.yaml")), names).expect("write");
    std::fs::create_dir_all(s.join("measured/firmware/9.00")).expect("mkdir");
    std::fs::write(
        s.join(&format!("measured/{LIBRARY}.json")),
        newer.to_string(),
    )
    .expect("write");
    if with_older {
        std::fs::write(
            s.join(&format!("measured/firmware/9.00/{LIBRARY}.json")),
            older.to_string(),
        )
        .expect("write");
    } else {
        std::fs::remove_dir_all(s.join("measured/firmware")).expect("rm");
    }
    let roots = atlas_generate::roots::of_platform(
        &s.join("measured"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("roots");
    let h = atlas_generate::generate::generate_roots(
        &s.join("names"),
        &roots,
        None,
        None,
        support::pinned().headers(),
        &[LIBRARY.into()],
    )
    .map(|files| files[&format!("{LIBRARY}.h")].clone())
    .map_err(|e| e.0)?;
    Ok(format!("{h}{}", evidence(&s.join("names"), &roots)))
}

/// Every declaration's evidence over `roots` (ATL-34: what the header's comments carried), as the
/// header resolves the names: after the header, which no longer carries it.
fn evidence(names: &Path, roots: &[atlas_generate::roots::Root]) -> String {
    let m = atlas_generate::generate::measured_roots(roots, None, &[LIBRARY.into()])
        .expect("measured")
        .remove(0);
    let n = atlas_generate::generate::named(names, LIBRARY, &m.measured, &m.older, None)
        .expect("named");
    let mut out = String::from("\n/* the evidence */\n");
    for e in n
        .names_doc
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let nid = atlas_shared::nid(e["function"].as_str().unwrap_or(""));
        if let Ok(p) = atlas_generate::generate::function_provenance_of(
            &m.measured,
            &n.names_doc,
            &nid,
            &n.known,
            "names",
            "measured",
        ) {
            out.push_str(&atlas_generate::ascii::plain(&p.comment().join("\n")));
            out.push('\n');
        }
    }
    out
}

fn text(entries: &[String]) -> String {
    format!(
        "schema: \"ps4-abi-names/1\"\nlibrary: \"{LIBRARY}\"\n\nfunctions:\n{}",
        entries.concat()
    )
}

#[test]
fn the_generator_declares_the_variant_covering_the_declared_version() {
    // Over the SDK: the variant from 0x05000000 covers the declared arm, the unscoped entry the rest.
    let gated = text(&[
        entry(GATE, None, None),
        entry(
            GATE,
            Some(2),
            Some(r#"{"sdk": {"from": "0x05000000", "below": null}}"#),
        ),
    ]);
    let h = header(&gated, true).expect("generates");
    assert!(
        unwrapped(&h).contains(&format!("proposes {GATE}(int32_t, int32_t *)")),
        "{h}"
    );
    // Over the firmware: the variant for 11.00 is declared, the unscoped entry is 9.00's.
    let fw = text(&[
        entry(GROWS, Some(3), None),
        entry(GROWS, Some(4), Some(r#"{"firmware": ["11.00"]}"#)),
    ]);
    let h = header(&fw, true).expect("generates");
    assert!(h.contains(" * param 3 (unnamed)"), "{h}");
    // Its control: the variant for 9.00 instead, so the unscoped entry's three are declared at
    // 11.00, and refused there.
    let e = header(
        &text(&[
            entry(GROWS, Some(3), None),
            entry(GROWS, Some(4), Some(r#"{"firmware": ["9.00"]}"#)),
        ]),
        true,
    )
    .expect_err("three under a floor of 4");
    assert!(e.contains("3 integer argument(s) declared"), "{e}");

    // The control: no variant covers the declared version, and the unscoped entry is declared.
    let not_covering = text(&[
        entry(GATE, Some(2), None),
        entry(GATE, None, Some(r#"{"sdk": {"below": "0x05000000"}}"#)),
    ]);
    let h = header(&not_covering, true).expect("generates");
    assert!(
        unwrapped(&h).contains(&format!("proposes {GATE}(int32_t, int32_t *)")),
        "{h}"
    );
    let unscoped_only = text(&[entry(GATE, None, None)]);
    let h = header(&unscoped_only, true).expect("generates");
    assert!(!unwrapped(&h).contains(&format!("proposes {GATE}(")), "{h}");
    // And a variant that does not fit the roots is refused by the generator as by check.
    let e = header(&fw, false).expect_err("9.00 is not measured without its root");
    assert!(e.contains("when-over-agreeing-facts"), "{e}");
}

/// `doc` as a second, synthetic root at 9.00: the newer root's facts, its image said to be 9.00.
fn as_older(doc: &Value) -> Value {
    let mut d = doc.clone();
    d["image"]["firmware"] = Value::from("9.00");
    d
}

/// libSceIme's header from the test names document over its measurement written for the tests
/// (tests/ime) at 11.00 and, if given, `older` at 9.00, and what an older root shows otherwise of
/// sceImeOpen (the evidence's, ATL-34).
fn ime_generated(older: Option<&Value>) -> (String, Vec<String>) {
    let s = Scratch::new("ime");
    std::fs::create_dir_all(s.join("measured")).expect("mkdir");
    std::fs::create_dir_all(s.join("names")).expect("mkdir");
    std::fs::copy(
        atlas_testkit::synthetic("libSceIme.names.yaml"),
        s.join("names/libSceIme.yaml"),
    )
    .expect("copy");
    std::fs::write(
        s.join("measured/libSceIme.json"),
        ime::measured().to_string(),
    )
    .expect("write");
    if let Some(older) = older {
        std::fs::create_dir_all(s.join("measured/firmware/9.00")).expect("mkdir");
        std::fs::write(
            s.join("measured/firmware/9.00/libSceIme.json"),
            older.to_string(),
        )
        .expect("write");
    }
    let roots = atlas_generate::roots::of_platform(
        &s.join("measured"),
        atlas_format::conventions::REFERENCE,
    )
    .expect("roots");
    assert_eq!(1 + usize::from(older.is_some()), roots.len());
    let files = atlas_generate::generate::generate_roots(
        &s.join("names"),
        &roots,
        None,
        Some(kernel::pinned_docs()),
        support::pinned().headers(),
        &["libSceIme".into()],
    )
    .expect("generates");
    let m = atlas_generate::generate::measured_roots(&roots, None, &["libSceIme".into()])
        .expect("measured")
        .remove(0);
    let versions = atlas_generate::roots::version_lines(
        &m.measured["functions"][&atlas_shared::nid("sceImeOpen")],
    );
    (files["libSceIme.h"].clone(), versions)
}

/// Today's header, over the newest root and a second root that measures exactly what it does, is
/// the header of the newest root alone (over libSceIme's measurement written for the tests,
/// decision-22). The control: the same second root with one fact changed shows it.
#[test]
fn todays_header_is_unchanged_with_a_second_agreeing_root() {
    let measured = ime::measured();
    let (alone, _) = ime_generated(None);
    let (header, versions) = ime_generated(Some(&as_older(&measured)));
    assert_eq!(alone, header);
    assert!(
        !versions.iter().any(|l| l.contains("differs")),
        "{versions:?}"
    );
    // The control: 9.00 measured sceImeOpen's floor one lower.
    let mut differs = as_older(&measured);
    let nid = atlas_shared::nid("sceImeOpen");
    let floor = differs["functions"][&nid]["arity"]["floor"]["value"]
        .as_u64()
        .expect("sceImeOpen has a floor");
    differs["functions"][&nid]["arity"]["floor"]["value"] = Value::from(floor - 1);
    let (header, versions) = ime_generated(Some(&differs));
    assert_eq!(alone, header, "the header carries no version's facts");
    assert!(
        versions
            .iter()
            .any(|l| l.contains("differs in firmware 9.00")),
        "{versions:?}"
    );
}
