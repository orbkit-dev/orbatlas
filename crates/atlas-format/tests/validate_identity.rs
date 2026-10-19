// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The identity records (decision-31, layout (e); ATL-100.3, ATL-100.5): a valid image record, a
//! valid class record and a valid set of a platform's files, and each rule broken one way at a
//! time, refused with its code: an image's, a class file's, and the files held to one another.
//! The valid records are the control of every refusal. Every NID, name, address and digest is
//! invented.

use atlas_format::validate::{check_classes, check_identity, check_identity_files, Fault};
use identity_record::{classes, classes_doc, files, valid};
use serde_json::{json, Value};

mod identity_record;

/// The record is refused for `code` at a path holding `at`.
#[track_caller]
fn refused(doc: &Value, code: &str, at: &str) {
    let faults = check_identity(doc);
    assert!(
        faults.iter().any(|f| f.code == code && f.at.contains(at)),
        "expected {code} at {at}, got {faults:#?}"
    );
}

fn broken(edit: impl FnOnce(&mut Value)) -> Value {
    let mut doc = valid();
    edit(&mut doc);
    doc
}

/// libSceOther's record, edited, as `refused` holds it.
fn other_broken(edit: impl FnOnce(&mut Value)) -> Value {
    let mut doc = identity_record::other();
    edit(&mut doc);
    doc
}

/// The function of libSceOther's record below identical.
fn below(doc: &mut Value) -> &mut Value {
    &mut doc["functions"][0]
}

#[test]
fn a_valid_record_has_no_fault() {
    for r in [valid(), identity_record::other(), identity_record::third()] {
        assert_eq!(check_identity(&r), Vec::<Fault>::new(), "{}", r["image"]);
    }
    // An image with nothing listed is valid.
    let empty = broken(|d| {
        d["functions"] = json!([]);
        d["counts"]["listed"] = json!(0);
    });
    assert_eq!(check_identity(&empty), Vec::<Fault>::new());
}

#[test]
fn an_unknown_key_is_refused() {
    refused(
        &broken(|d| d["extra"] = json!(1)),
        "unknown-key",
        "identity.extra",
    );
    refused(
        &broken(|d| d["functions"][0]["name"] = json!("x")),
        "unknown-key",
        "functions[0].name",
    );
    // The old shape's list of the same functions is no key of layout (e).
    refused(
        &broken(|d| d["functions"][0]["same"] = json!([])),
        "unknown-key",
        "functions[0].same",
    );
    refused(
        &broken(|d| d["counts"]["shape"] = json!(1)),
        "unknown-key",
        "counts.shape",
    );
    refused(
        &broken(|d| d["counts"]["short_by_length"]["2-3"] = json!(0)),
        "unknown-key",
        "short_by_length.2-3",
    );
}

#[test]
fn a_record_without_its_method_is_refused() {
    refused(
        &broken(|d| {
            d.as_object_mut().unwrap().remove("method");
        }),
        "missing-method",
        "identity.method",
    );
    refused(
        &broken(|d| {
            d.as_object_mut().unwrap().remove("assumes");
        }),
        "missing-assumes",
        "identity.assumes",
    );
}

/// No body's digest reaches the record (decision-31 Q1). The control: the image's sha256, the one
/// value of 64 hex digits the record holds, passes (the valid record).
#[test]
fn a_fingerprint_is_refused() {
    let shape = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
    refused(
        &broken(|d| d["functions"][0]["shape"] = json!(shape)),
        "fingerprint",
        "functions[0].shape",
    );
    refused(
        &broken(|d| d["task"] = json!(shape)),
        "fingerprint",
        "identity.task",
    );
    // A sha256 of another shape is its own fault, not a fingerprint.
    refused(
        &broken(|d| d["sha256"] = json!("0123")),
        "bad-format",
        "identity.sha256",
    );
}

#[test]
fn lists_out_of_order_are_refused() {
    refused(
        &broken(|d| d["functions"][1]["start"] = json!("0x6150")),
        "bad-order",
        "functions[1]",
    );
    refused(
        &broken(|d| d["functions"][3]["exported"] = json!(["GGGGGGGGGGG", "DDDDDDDDDDD"])),
        "bad-order",
        "functions[3].exported",
    );
    let differs = other_broken(|d| {
        below(d)["differs"].as_array_mut().unwrap().swap(0, 1);
    });
    let faults = check_identity(&differs);
    assert!(
        faults
            .iter()
            .any(|f| f.code == "bad-order" && f.at.contains("functions[0].differs[1]")),
        "{faults:#?}"
    );
}

#[test]
fn an_extent_that_ends_before_it_starts_is_refused() {
    refused(
        &broken(|d| d["functions"][2]["end"] = json!("0x13c70")),
        "bad-value",
        "functions[2].end",
    );
    refused(
        &broken(|d| d["functions"][2]["start"] = json!("0X13C70")),
        "bad-format",
        "functions[2].start",
    );
}

/// A function under the floor is counted, never in a class. The control: a function of exactly
/// the floor, 16 bytes and 4 instructions, is in one.
#[test]
fn a_class_under_the_floor_is_refused() {
    refused(
        &broken(|d| d["functions"][1]["end"] = json!("0x636f")),
        "below-floor",
        "functions[1]",
    );
    refused(
        &broken(|d| d["functions"][1]["instructions"] = json!(3)),
        "below-floor",
        "functions[1]",
    );
    let at_floor = broken(|d| {
        d["functions"][1]["end"] = json!("0x6370");
        d["functions"][1]["instructions"] = json!(4);
    });
    assert_eq!(check_identity(&at_floor), Vec::<Fault>::new());
    // A jump-only function is listed whatever its length.
    assert!(check_identity(&valid()).is_empty());
}

#[test]
fn a_function_with_nothing_to_say_is_refused() {
    refused(
        &broken(|d| {
            d["functions"][2]
                .as_object_mut()
                .unwrap()
                .remove("jump_only");
        }),
        "bad-value",
        "functions[2]",
    );
    refused(
        &broken(|d| {
            d["functions"][1].as_object_mut().unwrap().remove("class");
        }),
        "bad-value",
        "functions[1]",
    );
}

/// A jump goes to code. The control: to a function, an export and an import (the valid record has
/// two; an export here).
#[test]
fn a_jump_to_data_is_refused() {
    refused(
        &broken(|d| d["functions"][2]["jump_only"] = json!({"data": "0x9000"})),
        "bad-value",
        "functions[2].jump_only",
    );
    refused(
        &broken(|d| d["functions"][2]["jump_only"] = json!({"string": "0x9000"})),
        "bad-value",
        "functions[2].jump_only",
    );
    let to_export = broken(|d| {
        d["functions"][2]["jump_only"] =
            json!({"export": {"nids": ["HHHHHHHHHHH"], "address": "0x31b40"}});
    });
    assert_eq!(check_identity(&to_export), Vec::<Fault>::new());
}

#[test]
fn a_target_of_another_shape_is_refused() {
    refused(
        &broken(|d| d["functions"][2]["jump_only"] = json!({"function": "0x1", "data": "0x2"})),
        "bad-type",
        "functions[2].jump_only",
    );
    refused(
        &broken(|d| d["functions"][2]["jump_only"] = json!({"global": "0x1"})),
        "unknown-key",
        "jump_only.global",
    );
    refused(
        &broken(|d| d["functions"][2]["jump_only"] = json!({"function": 4096})),
        "bad-type",
        "jump_only.function",
    );
    refused(
        &broken(|d| {
            d["functions"][2]["jump_only"] = json!({"export": {"nids": [], "address": "0x1"}});
        }),
        "empty-array",
        "jump_only.export.nids",
    );
    refused(
        &broken(|d| d["functions"][3]["jump_only"]["import"]["slot"] = json!("0x10")),
        "unknown-key",
        "import.slot",
    );
}

/// A level is written below identical only, with what keeps the function there, and only for a
/// function of a class; at same-references no import or export differs, at same-instructions one
/// does. The controls: the valid records' levels, and an export of other NIDs at
/// same-instructions.
#[test]
fn a_level_and_its_differences_that_disagree_are_refused() {
    let r = |doc: &Value, code: &str, at: &str| {
        let faults = check_identity(doc);
        assert!(
            faults.iter().any(|f| f.code == code && f.at.contains(at)),
            "expected {code} at {at}, got {faults:#?}"
        );
    };
    r(
        &other_broken(|d| below(d)["level"] = json!("similar")),
        "bad-value",
        "functions[0].level",
    );
    // Identical is never written: it is what no level says.
    r(
        &other_broken(|d| below(d)["level"] = json!("identical")),
        "bad-value",
        "functions[0].level",
    );
    // A level outside a class.
    r(
        &broken(|d| d["functions"][2]["level"] = json!("same-references")),
        "unknown-key",
        "functions[2].level",
    );
    // Below identical, what keeps it there is listed.
    r(
        &other_broken(|d| {
            below(d).as_object_mut().unwrap().remove("differs");
        }),
        "missing-key",
        "functions[0].differs",
    );
    r(
        &other_broken(|d| below(d)["differs"] = json!([])),
        "empty-array",
        "functions[0].differs",
    );
    // Differences without a level.
    r(
        &broken(|d| {
            d["functions"][1]["differs"] =
                identity_record::other()["functions"][0]["differs"].clone()
        }),
        "unknown-key",
        "functions[1].differs",
    );
    // same-references: no import or export differs.
    r(
        &other_broken(|d| {
            below(d)["differs"][1]["here"] = json!({"import": {"nid": "EEEEEEEEEEE"}});
        }),
        "contradiction",
        "functions[0].differs",
    );
    // same-instructions: an import or an export differs.
    let mut third = identity_record::third();
    third["functions"][0]["differs"] = json!([{"offset": "0x20", "here": {"data": "0x1"},
                                               "there": {"data": "0x2"}}]);
    r(&third, "contradiction", "functions[0].differs");
    // The control: an export of other NIDs differs at same-instructions.
    let mut export = identity_record::third();
    export["functions"][0]["differs"] = json!([{"offset": "0x20",
        "here": {"export": {"nids": ["AAAAAAAAAAA"], "address": "0x10"}},
        "there": {"export": {"nids": ["CCCCCCCCCCC"], "address": "0x10"}}}]);
    assert_eq!(check_identity(&export), Vec::<Fault>::new());
}

/// A position whose two sides name the same import, or exports of the same NIDs, is no difference.
/// The control: the valid record's imports of two NIDs.
#[test]
fn a_difference_that_names_the_same_is_refused() {
    let mut same = identity_record::third();
    same["functions"][0]["differs"][0]["there"] =
        same["functions"][0]["differs"][0]["here"].clone();
    assert!(
        check_identity(&same)
            .iter()
            .any(|f| f.code == "contradiction" && f.at.contains("functions[0].differs[0]")),
        "{:#?}",
        check_identity(&same)
    );
    // An import of the same NID from another library is another import.
    let mut other_library = identity_record::third();
    other_library["functions"][0]["differs"][0]["there"] =
        json!({"import": {"nid": "FFFFFFFFFFF", "library": "libSceLibcInternal"}});
    assert_eq!(check_identity(&other_library), Vec::<Fault>::new());
}

#[test]
fn an_offset_outside_the_function_is_refused() {
    let mut outside = identity_record::third();
    outside["functions"][0]["differs"][0]["offset"] = json!("0x1e8");
    assert!(check_identity(&outside)
        .iter()
        .any(|f| f.code == "bad-value" && f.at.contains("differs[0].offset")));
    // The control: the last byte.
    let mut last = identity_record::third();
    last["functions"][0]["differs"][0]["offset"] = json!("0x1e7");
    assert_eq!(check_identity(&last), Vec::<Fault>::new());
}

#[test]
fn counts_that_disagree_are_refused() {
    refused(
        &broken(|d| d["counts"]["read"] = json!(8)),
        "contradiction",
        "identity.counts",
    );
    refused(
        &broken(|d| {
            d["counts"]["short"] = json!(10);
            d["counts"]["short_by_length"]["0-7"] = json!(8);
        }),
        "contradiction",
        "counts.short",
    );
    refused(
        &broken(|d| d["counts"]["short_by_length"]["8-15"] = json!(2)),
        "contradiction",
        "counts.short_by_length",
    );
    refused(
        &broken(|d| {
            d["counts"]["short_by_length"]
                .as_object_mut()
                .unwrap()
                .remove("1024-");
        }),
        "missing-key",
        "short_by_length.1024-",
    );
    refused(
        &broken(|d| d["counts"]["listed"] = json!(2)),
        "contradiction",
        "counts.listed",
    );
    refused(
        &broken(|d| d["counts"]["invalid"] = json!(-1)),
        "bad-value",
        "counts.invalid",
    );
}

// --- the class file ---------------------------------------------------------------------------

/// The class record is refused for `code` at a path holding `at`.
#[track_caller]
fn class_refused(edit: impl FnOnce(&mut Value), code: &str, at: &str) {
    let mut doc = classes();
    edit(&mut doc);
    let faults = check_classes(&doc);
    assert!(
        faults.iter().any(|f| f.code == code && f.at.contains(at)),
        "expected {code} at {at}, got {faults:#?}"
    );
}

fn class0(doc: &mut Value) -> &mut Value {
    &mut doc["classes"][0]
}

#[test]
fn a_valid_class_record_has_no_fault() {
    assert_eq!(check_classes(&classes()), Vec::<Fault>::new());
    // A platform with no class is valid.
    let mut none = classes();
    none["classes"] = json!([]);
    none["counts"] = json!({"images": 3, "classes": 0, "members": 0});
    assert_eq!(check_classes(&none), Vec::<Fault>::new());
}

#[test]
fn a_class_record_of_another_shape_is_refused() {
    class_refused(|d| class0(d)["score"] = json!(1), "unknown-key", "score");
    class_refused(
        |d| class0(d)["first"]["library"] = json!("libSceTiny"),
        "unknown-key",
        "first.library",
    );
    class_refused(
        |d| class0(d)["identical"] = json!([]),
        "empty-array",
        "identical",
    );
    class_refused(
        |d| class0(d)["first"]["nids"] = json!([{"nid": "AAAAAAAAAAA", "library": "libSceTiny"}]),
        "bad-type",
        "first.nids[0]",
    );
    class_refused(|d| d["platform"] = json!("ps3"), "bad-value", "platform");
    class_refused(
        |d| {
            class0(d)["first"]["image"] =
                json!("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")
        },
        "fingerprint",
        "first.image",
    );
}

/// The first member is the known function: an export, the first of the class's exports by image
/// and address. The control: an unexported member before it (libSceOther sorts before
/// libSceTiny) is allowed.
#[test]
fn a_first_member_that_is_no_export_or_not_first_is_refused() {
    class_refused(
        |d| {
            class0(d)["first"].as_object_mut().unwrap().remove("nids");
        },
        "bad-value",
        "first",
    );
    class_refused(
        |d| class0(d)["same-instructions"][0]["image"] = json!("libSceAlpha.sprx"),
        "bad-order",
        "same-instructions[0]",
    );
    assert_eq!(check_classes(&classes()), Vec::<Fault>::new());
}

#[test]
fn classes_and_members_out_of_order_are_refused() {
    class_refused(|d| class0(d)["id"] = json!(1), "bad-value", "classes[0].id");
    class_refused(
        |d| {
            let second = d["classes"][0].clone();
            let mut first = second.clone();
            first["first"]["image"] = json!("libSceZeta.sprx");
            d["classes"] = json!([first, second]);
            d["classes"][1]["id"] = json!(1);
            d["counts"]["classes"] = json!(2);
            d["counts"]["members"] = json!(8);
        },
        "bad-order",
        "classes[1]",
    );
    class_refused(
        |d| {
            class0(d)["identical"] = json!([{"image": "libSceTiny.sprx", "at": "0x6360"},
                                            {"image": "libSceOther.sprx", "at": "0x6360"}]);
            d["counts"]["members"] = json!(5);
        },
        "bad-order",
        "identical[1]",
    );
    class_refused(
        |d| {
            class0(d)["identical"] = json!([{"image": "libSceOther.sprx", "at": "0x2000"}]);
        },
        "contradiction",
        "same-references[0]",
    );
    class_refused(
        |d| class0(d)["first"]["nids"] = json!(["ZZZZZZZZZZZ", "AAAAAAAAAAA"]),
        "bad-order",
        "first.nids",
    );
}

#[test]
fn a_class_of_one_member_and_counts_that_disagree_are_refused() {
    class_refused(
        |d| {
            let c = class0(d).as_object_mut().unwrap();
            for k in ["identical", "same-references", "same-instructions"] {
                c.remove(k);
            }
            c.insert("nid_sets".into(), json!(1));
            d["counts"]["members"] = json!(1);
        },
        "bad-value",
        "classes[0]",
    );
    class_refused(
        |d| class0(d)["nid_sets"] = json!(1),
        "contradiction",
        "nid_sets",
    );
    class_refused(
        |d| d["counts"]["members"] = json!(3),
        "contradiction",
        "counts.members",
    );
    class_refused(
        |d| d["counts"]["classes"] = json!(2),
        "contradiction",
        "counts.classes",
    );
    // One NID set exported twice is one.
    let mut one = classes();
    one["classes"][0]["same-instructions"][0]["nids"] = json!(["AAAAAAAAAAA"]);
    one["classes"][0]["nid_sets"] = json!(1);
    assert_eq!(check_classes(&one), Vec::<Fault>::new());
}

// --- the files held to one another --------------------------------------------------------------

/// The platform's files, edited, are refused for `code` at a path holding `at`.
#[track_caller]
fn files_refused(
    edit_classes: impl FnOnce(&mut Value),
    edit_files: impl FnOnce(&mut Vec<(String, Value)>),
    code: &str,
    at: &str,
) {
    let mut c = classes_doc(classes());
    edit_classes(&mut c);
    let mut f = files();
    edit_files(&mut f);
    let faults = check_identity_files(&c, &f);
    assert!(
        faults.iter().any(|x| x.code == code && x.at.contains(at)),
        "expected {code} at {at}, got {faults:#?}"
    );
}

/// The image file of `image` among `files`.
fn file_of<'f>(files: &'f mut [(String, Value)], image: &str) -> &'f mut Value {
    &mut files
        .iter_mut()
        .find(|(_, d)| d["image"] == image)
        .expect("a file of the image")
        .1["identity"]
}

#[test]
fn a_platforms_valid_files_have_no_fault() {
    assert_eq!(
        check_identity_files(&classes_doc(classes()), &files()),
        Vec::<Fault>::new()
    );
    // Two libraries measured from one image, each with its file of the same record.
    let mut twice = files();
    let mut copy = twice[0].clone();
    copy.0 = "libSceTinyToo/identity.json".into();
    twice.push(copy);
    assert_eq!(
        check_identity_files(&classes_doc(classes()), &twice),
        Vec::<Fault>::new()
    );
}

#[test]
fn a_class_a_function_names_and_the_class_file_does_not_hold_it_is_refused() {
    files_refused(
        |_| {},
        |f| file_of(f, "libSceOther.sprx")["functions"][0]["class"] = json!(7),
        "contradiction",
        "function 0x2000",
    );
    // The class does not hold this function.
    files_refused(
        |_| {},
        |f| {
            let r = file_of(f, "libSceTiny.sprx");
            r["functions"][2]["class"] = json!(0);
            r["functions"][2]["end"] = json!("0x13d70");
            r["functions"][2]["instructions"] = json!(40);
        },
        "contradiction",
        "function 0x13c70",
    );
}

#[test]
fn a_level_the_class_does_not_say_is_refused() {
    // The file says same-instructions, the class same-references.
    files_refused(
        |_| {},
        |f| {
            let r = file_of(f, "libSceOther.sprx");
            r["functions"][0]["level"] = json!("same-instructions");
            r["functions"][0]["differs"][0]["here"] = json!({"import": {"nid": "QQQQQQQQQQQ"}});
        },
        "contradiction",
        "function 0x2000",
    );
    // The class's first member, with a level.
    files_refused(
        |_| {},
        |f| {
            let r = file_of(f, "libSceTiny.sprx");
            r["functions"][0]["level"] = json!("same-references");
            r["functions"][0]["differs"] =
                json!([{"offset": "0x10", "here": {"data": "0x1"}, "there": {"data": "0x2"}}]);
        },
        "contradiction",
        "function 0x6150",
    );
    // The class says identical; the file a level below.
    files_refused(
        |c| {
            let class = &mut c["identity"]["classes"][0];
            let member = class["same-references"][0].clone();
            class["identical"].as_array_mut().unwrap().insert(0, member);
            class.as_object_mut().unwrap().remove("same-references");
        },
        |_| {},
        "contradiction",
        "libSceOther.sprx 0x2000",
    );
}

#[test]
fn a_member_its_image_does_not_list_is_refused() {
    files_refused(
        |_| {},
        |f| f.retain(|(_, d)| d["image"] != "libSceUpper.sprx"),
        "contradiction",
        "libSceUpper.sprx 0x3000",
    );
    files_refused(
        |_| {},
        |f| {
            let r = file_of(f, "libSceTiny.sprx");
            r["functions"].as_array_mut().unwrap().remove(1);
            r["counts"]["listed"] = json!(3);
        },
        "contradiction",
        "libSceTiny.sprx 0x6360",
    );
    // Exported under other NIDs than the class says.
    files_refused(
        |_| {},
        |f| file_of(f, "libSceUpper.sprx")["functions"][0]["exported"] = json!(["KKKKKKKKKKK"]),
        "contradiction",
        "libSceUpper.sprx 0x3000",
    );
    // A member of two classes.
    files_refused(
        |c| {
            let mut second = c["identity"]["classes"][0].clone();
            second["id"] = json!(1);
            second["first"]["image"] = json!("libSceZeta.sprx");
            c["identity"]["classes"]
                .as_array_mut()
                .unwrap()
                .push(second);
        },
        |_| {},
        "contradiction",
        "class 1",
    );
}

#[test]
fn two_files_of_one_image_that_disagree_are_refused() {
    files_refused(
        |_| {},
        |f| {
            let mut copy = f[0].clone();
            copy.0 = "libSceTinyToo/identity.json".into();
            copy.1["identity"]["task"] = json!("ATL-0");
            f.push(copy);
        },
        "contradiction",
        "libSceTinyToo/identity.json",
    );
}

/// A broken file is refused through the set too, said where it is.
#[test]
fn a_files_own_fault_is_said_where_it_is() {
    files_refused(
        |_| {},
        |f| file_of(f, "libSceOther.sprx")["functions"][0]["level"] = json!("similar"),
        "bad-value",
        "images/libSceOther.sprx/identity.json",
    );
    files_refused(
        |c| c["identity"]["classes"][0]["nid_sets"] = json!(5),
        |_| {},
        "contradiction",
        "classes",
    );
}
