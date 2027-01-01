// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What the code was read doing through an argument, beside what a run saw (atl-107.87): each rule
//! of `atlas_choices::reach` with a control that takes away what it rests on. Every measurement and
//! names document is written here.

use std::collections::BTreeSet;

mod support;

use atlas_choices::names::{constant_set_sizes, SCHEMA};
use atlas_choices::reach::{self, accesses, largest, lay, said, unplaced};
use atlas_format::measured::{Structure, StructureRecord};
use atlas_format::reach::{
    Access, Argument, By, Copied, Counts, Direction, Function, Handed, Length, OwnCopy, Reach,
};
use serde_json::{json, Map, Value};
use support::check;

const NAME: &str = "sceInventedReadState";
const STRUCT: &str = "SceInventedState";

fn key() -> String {
    format!("libInvented:{}:arg1", atlas_shared::nid(NAME))
}

/// A measurement of a library with no layout.
fn image() -> Value {
    json!({"schema": "orbatlas-measured/1", "library": "libInvented",
           "image": {"name": "libInvented.sprx", "sha256": "0".repeat(64), "firmware": "11.00"},
           "functions": {}, "structures": {}})
}

/// A run's access at `at`.
fn saw(offset: i64, width: u64, access: &str, zero: bool, at: u64) -> Value {
    json!({"offset": offset, "width": width, "access": access, "zero": zero,
           "evidence": "observed", "at": format!("{at:#x}"), "method": "a run", "task": "ABI-1"})
}

/// `doc` with a run's layout of the argument: `written` bytes, where it wrote any.
fn ran(mut doc: Value, written: Option<u64>, accesses: Value) -> Value {
    let extent = |bytes: u64| json!({"bytes": bytes, "method": "a run", "assumes": "one path", "task": "ABI-1"});
    let reached = accesses
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some(a["offset"].as_u64()? + a["width"].as_u64()?))
        .max();
    let mut record = json!({"from": {"function_nid": atlas_shared::nid(NAME), "arg": 1},
                            "accesses": accesses, "holes": []});
    if let Some(bytes) = written {
        record["write_extent"] = extent(bytes);
    }
    if let Some(bytes) = reached {
        record["access_extent"] = extent(bytes);
    }
    doc["structures"][key()] = record;
    doc
}

fn at(offset: i64, width: u64, access: Direction, at: u64) -> Access {
    Access {
        offset,
        width,
        access,
        at,
        function: 0x100,
        fill: None,
        steps: Vec::new(),
        through: vec![0x20, 0x90],
    }
}

fn write(offset: i64, width: u64, address: u64) -> Access {
    at(offset, width, Direction::Write, address)
}

fn read(offset: i64, width: u64, address: u64) -> Access {
    at(offset, width, Direction::Read, address)
}

fn fill(offset: i64, width: u64, byte: u8, address: u64) -> Access {
    Access {
        fill: Some(byte),
        ..write(offset, width, address)
    }
}

fn step(offset: i64, width: u64, steps: &[u64], address: u64) -> Access {
    Access {
        steps: steps.to_vec(),
        ..write(offset, width, address)
    }
}

fn reading(lost: &[&str], accesses: Vec<Access>) -> Reach {
    Reach {
        image: "libInvented.sprx".into(),
        sha256: "0".repeat(64),
        method: "the code read".into(),
        assumes: "an invented image".into(),
        task: "atl-107.87".into(),
        counts: Counts {
            exports: 1,
            read: 1,
            no_extent: 0,
        },
        ceilings: Default::default(),
        functions: vec![Function {
            address: 0x10,
            nids: vec![atlas_shared::nid(NAME)],
            arguments: vec![Argument {
                arg: 1,
                lost: lost.iter().map(|l| l.to_string()).collect(),
                accesses,
                handed: Vec::new(),
                copies: Vec::new(),
                lengths: Vec::new(),
                own_copy: Vec::new(),
            }],
        }],
    }
}

/// As [`with`] nothing lost, and the pointer handed to an import.
fn with_handed(mut doc: Value, accesses: Vec<Access>) -> Value {
    let mut read = reading(&[], accesses);
    read.functions[0].arguments[0].handed = vec![Handed {
        offset: 0,
        nid: atlas_shared::nid("sceInventedTake"),
        library: Some("libOther".into()),
        parameter: 0,
        at: 0x130,
        function: 0x100,
        steps: Vec::new(),
        through: Vec::new(),
    }];
    lay(&mut doc, &json!(read)).expect("a reading of the image");
    doc
}

/// `doc` with the reading of `accesses` laid over it, `lost` of its pointer not followed.
fn with(mut doc: Value, lost: &[&str], accesses: Vec<Access>) -> Value {
    lay(&mut doc, &json!(reading(lost, accesses))).expect("a reading of the image");
    doc
}

/// Names that divide the argument's layout into `fields`: each an offset, a name and a type.
fn divided(fields: &[(u64, &str, &str)]) -> Map<String, Value> {
    let source = |parts: &[&str]| json!([{"for": parts, "kind": "reading", "image": "libInvented.sprx", "at": "0x10"}]);
    let fields: Vec<Value> = fields
        .iter()
        .map(|(o, name, ty)| json!({"offset": o, "name": name, "type": ty, "sources": source(&["name", "type"])}))
        .collect();
    let mut entry = json!({"structure": STRUCT, "measured": key(), "fields": fields,
                           "sources": source(&["structure"])});
    atlas_choices::structure_id::assign(&[], &mut entry);
    let doc = json!({"schema": SCHEMA, "library": "libInvented", "functions": [],
                     "structures": [entry]});
    doc.as_object().expect("an object").clone()
}

fn codes(names: &Map<String, Value>, measured: &Value) -> Vec<&'static str> {
    check(names, measured).into_iter().map(|f| f.code).collect()
}

fn record(doc: &Value) -> Structure {
    doc["structures"][key()].structure().into_owned()
}

fn starts(doc: &Value, size: Option<u64>) -> BTreeSet<i64> {
    accesses(&record(doc), size)
        .into_iter()
        .map(|a| a.offset)
        .collect()
}

/// The size of the layout, and whether only the reading gives it.
fn sized(doc: &Value) -> Option<(u64, bool)> {
    largest(&[&key()], doc).map(|(bytes, said)| (bytes, said.is_some()))
}

const NOT_AT_A_START: &str = "field-not-at-an-access-start";
const NOT_THE_SIZE: &str = "size-differs-from-the-measured-extent";

/// The shape reported: a run saw only a clear of the whole, and a callee writes the fields. The
/// reading divides it where the callee writes. The controls: without the reading, and at an offset
/// inside a write, a field is refused.
#[test]
fn a_field_begins_where_the_code_was_read_writing_one() {
    let run = ran(image(), Some(24), json!([saw(0, 24, "write", true, 0x40)]));
    let wrote = vec![
        fill(0, 24, 0, 0x40),
        write(0, 4, 0x110),
        write(4, 1, 0x114),
        write(5, 1, 0x118),
    ];
    let read = with(run.clone(), &["stored"], wrote);
    let at_five = divided(&[
        (0, "buttons", "uint32_t"),
        (4, "x", "uint8_t"),
        (5, "y", "uint8_t"),
        (6, "unmeasured6", "uint8_t[18]"),
    ]);
    assert_eq!(Vec::<&str>::new(), codes(&at_five, &read));
    assert_eq!(vec![NOT_AT_A_START; 3], codes(&at_five, &run));
    let at_one = divided(&[
        (0, "unmeasured0", "uint8_t[1]"),
        (1, "inside", "uint8_t"),
        (2, "unmeasured2", "uint8_t[22]"),
    ]);
    assert_eq!(vec![NOT_AT_A_START], codes(&at_one, &read));
}

/// A layout no run measured has the reading's size and starts, and says that no run saw it. The
/// controls: the pointer not followed completely, reads past the writes, an index inside, and an
/// access below the pointer give no size, and only the last says why no structure begins there.
#[test]
fn a_layout_no_run_measured_takes_its_size_only_from_a_whole_reading() {
    let fields = divided(&[(0, "a", "uint32_t"), (4, "b", "uint32_t")]);
    let wrote = || vec![write(0, 4, 0x110), write(4, 4, 0x114)];
    let whole = with(image(), &[], wrote());
    assert_eq!(Some((8, true)), sized(&whole));
    assert_eq!(Vec::<&str>::new(), codes(&fields, &whole));
    assert!(reach::is_read_only(&whole["structures"][key()]));
    let (_, said) = largest(&[&key()], &whole).expect("a size");
    let said = said.expect("by the reading alone");
    assert!(said.starts_with("at least 8 bytes, by the writes read in the code"));

    let and = |more: Access| [wrote(), vec![more]].concat();
    for (why, doc) in [
        ("stored", with(image(), &["stored"], wrote())),
        ("unknown-index", with(image(), &["unknown-index"], wrote())),
        ("indirect-jump", with(image(), &["indirect-jump"], wrote())),
        ("indirect-call", with(image(), &["indirect-call"], wrote())),
        ("handed", with_handed(image(), wrote())),
        ("read past", with(image(), &[], and(read(8, 4, 0x118)))),
        ("an index", with(image(), &[], and(step(2, 1, &[8], 0x118)))),
        ("only read", with(image(), &[], vec![read(0, 8, 0x110)])),
    ] {
        assert_eq!(None, sized(&doc), "{why}");
        assert_eq!(vec!["no-measured-size"], codes(&fields, &doc), "{why}");
    }
    let taken = format!(
        "handed to the import libOther:{}",
        atlas_shared::nid("sceInventedTake")
    );
    let handed = with_handed(image(), wrote());
    assert_eq!(vec![taken], reach::lost(&record(&handed)));
    assert!(reach::lost(&record(&whole)).is_empty());
    let below = with(image(), &[], and(write(-8, 8, 0x118)));
    assert_eq!(None, sized(&below));
    // Beside a run, which says nothing of what is below the pointer: its size stands.
    let run = || ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    let further = |accesses| sized(&with(run(), &[], accesses));
    assert_eq!(Some((4, false)), further(and(write(-8, 8, 0x118))));
    assert_eq!(Some((8, true)), further(wrote()));
    assert_eq!(vec!["below-pointer-record"], codes(&fields, &below));
}

/// Beside a run's extent a larger reading is valid too, and the fields say which one they were laid
/// out by. The controls: a size between the two, a larger reading that was not whole, and a
/// console's exact size, beside which the run's stands alone.
#[test]
fn a_run_s_size_stays_valid_beside_a_larger_reading() {
    let run = ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    let wrote = || vec![write(0, 4, 0x110), write(4, 4, 0x114), write(8, 4, 0x118)];
    let read = with(run.clone(), &[], wrote());
    let first = divided(&[(0, "a", "uint32_t")]);
    let two = divided(&[(0, "a", "uint32_t"), (4, "b", "uint32_t")]);
    let all = divided(&[
        (0, "a", "uint32_t"),
        (4, "b", "uint32_t"),
        (8, "c", "uint32_t"),
    ]);
    assert_eq!(Vec::<&str>::new(), codes(&first, &read));
    assert_eq!(Vec::<&str>::new(), codes(&all, &read));
    assert_eq!(vec![NOT_THE_SIZE], codes(&two, &read));
    assert_eq!(Some((12, true)), sized(&read));

    let not_whole = with(run.clone(), &["stored"], wrote());
    assert_eq!(Vec::<&str>::new(), codes(&first, &not_whole));
    assert!(!codes(&all, &not_whole).is_empty());
    let mut console = read;
    console["structures"][key()]["write_extent"]["console"] = json!("an invented run");
    assert_eq!(Some((4, false)), sized(&console));
    assert!(!codes(&all, &console).is_empty());

    // A run that comes later and reaches less breaks nothing; one that reaches further does.
    let later = |bytes, more: Value| with(ran(image(), Some(bytes), more), &[], wrote());
    let less = later(8, json!([saw(4, 4, "write", false, 0x114)]));
    assert_eq!(Vec::<&str>::new(), codes(&all, &less));
    let further = later(16, json!([saw(12, 4, "write", false, 0x11c)]));
    assert_eq!(Some((16, false)), sized(&further));
    assert!(!codes(&all, &further).is_empty());
}

/// An element of an array of the structure is at one offset of it whatever the index is, counted
/// from the first or from the last. The controls: a step smaller than the structure is an array
/// inside, shown and no start; so are one whose steps disagree, and one that begins past it.
#[test]
fn an_index_begins_a_field_only_where_every_step_is_the_whole_structure() {
    let run = ran(image(), Some(16), json!([saw(0, 16, "write", true, 0x40)]));
    let at = |accesses: Vec<Access>| with(run.clone(), &["unknown-index"], accesses);
    let placed = at(vec![step(4, 2, &[16], 0x110), step(-8, 4, &[16], 0x114)]);
    assert_eq!(BTreeSet::from([0, 4, 8]), starts(&placed, Some(16)));
    assert!(unplaced(&record(&placed), Some(16)).is_empty());
    for (why, access) in [
        ("an array inside", step(4, 2, &[8], 0x110)),
        ("one of two steps inside", step(4, 2, &[8, 16], 0x110)),
        ("steps that disagree", step(-4, 2, &[16, 24], 0x110)),
        ("past the structure", step(20, 2, &[16], 0x110)),
        ("before the element before", step(-20, 2, &[16], 0x110)),
    ] {
        let doc = at(vec![access]);
        assert_eq!(BTreeSet::from([0]), starts(&doc, Some(16)), "{why}");
        let shown = unplaced(&record(&doc), Some(16));
        assert_eq!(1, shown.len(), "{why}");
        assert!(said(&shown[0]).expect("read").contains("in steps of"));
    }
    // Without a size no step is known to be one.
    assert_eq!(BTreeSet::from([0]), starts(&placed, None));
    // An access that runs past the element's end is none of it.
    let across = at(vec![step(14, 4, &[16], 0x110)]);
    assert_eq!(BTreeSet::from([0]), starts(&across, Some(16)));
}

/// Where a run and the reading both have the instruction the run's record stands, and takes from
/// the reading that the bytes are the same. An instruction at another offset than the run saw is a
/// fault that names both. The controls: the same offset, one a step away, and another instruction.
#[test]
fn a_run_and_a_reading_that_disagree_are_a_fault_that_names_both() {
    let run = ran(image(), Some(24), json!([saw(8, 8, "write", false, 0x110)]));
    let of = |a: Access| with(run.clone(), &[], vec![a]);
    let same = of(fill(8, 8, 0xff, 0x110));
    let one = accesses(&record(&same), Some(24));
    assert_eq!(1, one.len());
    assert_eq!(
        (Some("observed"), None),
        (one[0].evidence.as_deref(), said(&one[0]))
    );
    assert_eq!(Some(&json!(0xff)), one[0].rest.get("fill"));
    assert!(reach::contradictions(&same).is_empty());
    assert!(reach::contradictions(&of(step(0, 8, &[8], 0x110))).is_empty());
    assert!(reach::contradictions(&of(write(16, 8, 0x114))).is_empty());

    let other = of(write(16, 8, 0x110));
    let found = reach::contradictions(&other);
    assert_eq!(1, found.len());
    assert_eq!(key(), found[0].0);
    assert!(
        found[0].1.contains("at +8") && found[0].1.contains("at +16"),
        "{}",
        found[0].1
    );
    let names = divided(&[(0, "unmeasured0", "uint8_t[24]")]);
    assert_eq!(vec![reach::CONTRADICTION], codes(&names, &other));
    assert_eq!(Vec::<&str>::new(), codes(&names, &same));
}

/// A store of one repeated byte, wider than each field it overlaps, begins no field; one as wide as
/// a field, and one of unequal bytes, begin it as before. One field more, and the store that began
/// the first is a clear.
#[test]
fn a_store_of_one_repeated_byte_is_a_clear_over_narrower_fields() {
    let two = divided(&[(0, "a", "uint32_t"), (4, "b", "uint32_t")]);
    let one = divided(&[(0, "whole", "uint64_t")]);
    let rest = divided(&[(0, "a", "uint32_t"), (4, "unmeasured4", "uint8_t[4]")]);
    let half = divided(&[(0, "a", "uint16_t"), (2, "unmeasured2", "uint8_t[6]")]);
    for byte in [0, 0xff] {
        let doc = with(image(), &[], vec![fill(0, 8, byte, 0x110)]);
        assert_eq!(vec![NOT_AT_A_START; 2], codes(&two, &doc), "{byte}");
        assert_eq!(vec![NOT_AT_A_START], codes(&rest, &doc), "{byte}");
        assert_eq!(vec![NOT_AT_A_START], codes(&half, &doc), "{byte}");
        assert_eq!(Vec::<&str>::new(), codes(&one, &doc), "{byte}");
    }
    // Over no field nothing says it is a clear: it begins one. And only a store clears.
    let alone = with(image(), &[], vec![fill(8, 4, 0, 0x110)]);
    let begun = |doc: &Value, fields: &[(u64, u64)]| {
        let accesses = accesses(&record(doc), None);
        atlas_choices::names::access_starts(&accesses, fields).len()
    };
    assert_eq!(
        (1, 0),
        (begun(&alone, &[(0, 4)]), begun(&alone, &[(8, 10)]))
    );
    let mut loaded = fill(8, 4, 0, 0x110);
    loaded.access = Direction::Read;
    assert_eq!(1, begun(&with(image(), &[], vec![loaded]), &[(8, 10)]));
    let unequal = with(image(), &[], vec![write(0, 8, 0x110)]);
    assert_eq!(Vec::<&str>::new(), codes(&rest, &unequal));
    assert_eq!(vec![NOT_AT_A_START], codes(&two, &unequal));
    // Ending or beginning inside a field narrower than itself it clears none.
    let over = |offset, width| {
        let doc = with(image(), &[], vec![fill(offset, width, 0xff, 0x110)]);
        begun(&doc, &[(0, 4), (4, 10), (10, 16)])
    };
    assert_eq!((1, 1), (over(4, 8), over(8, 8)));
    assert_eq!((0, 0), (over(4, 12), over(0, 10)));
    // As wide as the field beside: no clear, whatever lies in front of it.
    let filler = divided(&[(0, "a", "uint32_t"), (4, "unmeasured4", "uint8_t[8]")]);
    let store = vec![fill(0, 8, 0, 0x110), write(4, 8, 0x114)];
    assert_eq!(
        Vec::<&str>::new(),
        codes(&filler, &with(image(), &[], store))
    );
}

/// The shape of a structure the library only copies and reads: 32-byte reads across fields that
/// narrower reads prove. The narrower fields stand, one a copy alone covers begins only where the
/// copy does, and reads alone give no size: the structure stays opaque. The control: with a write
/// as far as the reads it is sized, and the same fields pass.
#[test]
fn a_copied_structure_keeps_its_narrower_fields_and_reads_give_no_size() {
    let copied = vec![
        read(0, 32, 0x110),
        read(32, 32, 0x114),
        read(0, 4, 0x118),
        read(8, 8, 0x11c),
        read(40, 4, 0x120),
    ];
    let fields = |extra: &[(u64, &'static str, &'static str)]| {
        let mut all = vec![
            (0, "id", "uint32_t"),
            (4, "unmeasured4", "uint8_t[4]"),
            (8, "title", "uint64_t"),
            (16, "unmeasured16", "uint8_t[16]"),
            (32, "options", "uint64_t"),
            (40, "limit", "uint32_t"),
        ];
        all.extend_from_slice(extra);
        divided(&all)
    };
    let whole = fields(&[(44, "unmeasured44", "uint8_t[20]")]);
    let only_read = with(image(), &[], copied.clone());
    assert_eq!(None, sized(&only_read));
    assert_eq!(vec!["no-measured-size"], codes(&whole, &only_read));

    let written = [copied, vec![write(60, 4, 0x124)]].concat();
    let written = with(image(), &[], written);
    assert_eq!(Vec::<&str>::new(), codes(&whole, &written));
    let inside_a_copy = fields(&[
        (44, "unmeasured44", "uint8_t[4]"),
        (48, "only_copied", "uint64_t"),
        (56, "unmeasured56", "uint8_t[8]"),
    ]);
    assert_eq!(vec![NOT_AT_A_START], codes(&inside_a_copy, &written));
}

/// A structure copied in three loads, the last over the one before it: a field begins where the copy
/// does and where another access does, and at no other load. The controls: the same loads that are
/// no copy, by another function, or stores; a second copy that starts there; and a run that saw it.
#[test]
fn a_piece_of_a_copy_begins_no_field() {
    let loads = || {
        vec![
            read(0, 32, 0x110),
            read(12, 32, 0x114),
            read(8, 4, 0x118),
            read(44, 8, 0x11c),
        ]
    };
    let whole = copy(0, 52, &[0x110, 0x114, 0x11c]);
    let doc = |copies: Vec<Copied>| with_copies(image(), loads(), copies);
    let named = |at: u64, ty: &str, size: u64| {
        let (before, after) = (
            format!("uint8_t[{at}]"),
            format!("uint8_t[{}]", 52 - at - size),
        );
        let all = [(0, "unmeasured0", before.as_str()), (at, "value", ty)];
        let rest = format!("unmeasured{}", at + size);
        let rest = (at + size < 52).then_some((at + size, rest.as_str(), after.as_str()));
        divided(&all.into_iter().chain(rest).collect::<Vec<_>>())
    };
    let copied = doc(vec![whole.clone()]);
    assert_eq!(BTreeSet::from([0, 8]), starts_of_fields(&copied));
    assert_eq!(
        vec![NOT_AT_A_START],
        codes(&named(12, "uint32_t", 4), &copied)
    );
    assert_eq!(
        vec![NOT_AT_A_START],
        codes(&named(44, "uint32_t", 4), &copied)
    );
    assert_eq!(Vec::<&str>::new(), codes(&named(8, "uint32_t", 4), &copied));
    assert_eq!(
        Vec::<&str>::new(),
        codes(
            &divided(&[(0, "value", "uint32_t"), (4, "unmeasured4", "uint8_t[48]")]),
            &copied
        )
    );
    let read = accesses(&record(&copied), Some(52));
    let of = |at| {
        read.iter()
            .find(|a| a.offset == at)
            .and_then(said)
            .expect("read")
    };
    assert!(of(12).contains(", a piece of a copy, which begins no field; no run saw it"));
    assert!(!of(0).contains("piece") && !of(8).contains("piece"));

    let every = BTreeSet::from([0, 8, 12, 44]);
    let elsewhere = Copied {
        function: 0x900,
        ..whole.clone()
    };
    let onto = Copied {
        access: Direction::Write,
        ..whole.clone()
    };
    for (why, copies) in [
        ("no copy", vec![]),
        ("another function's", vec![elsewhere]),
        ("copied to", vec![onto]),
    ] {
        assert_eq!(every, starts_of_fields(&doc(copies)), "{why}");
    }
    let inner = copy(12, 40, &[0x114, 0x11c]);
    assert_eq!(
        BTreeSet::from([0, 8, 12]),
        starts_of_fields(&doc(vec![whole.clone(), inner]))
    );
    // The one instruction of two copies, by a function called for each half: each starts its own.
    let halves = vec![read_at(0), read_at(32)];
    let two = with_copies(
        image(),
        halves,
        vec![copy(0, 40, &[0x110, 0x114]), copy(32, 40, &[0x110, 0x114])],
    );
    assert_eq!(BTreeSet::from([0, 32]), starts_of_fields(&two));
    let run = ran(image(), None, json!([saw(12, 32, "read", false, 0x114)]));
    let run = with_copies(run, loads(), vec![whole]);
    assert_eq!(BTreeSet::from([0, 8, 12]), starts_of_fields(&run));
}

/// An element of an array copied in two loads, at an index: its second load begins no field, as at an
/// exact offset. The controls: the same loads that are no copy; another access that begins there;
/// and the copy's first load. It gives no size, and no size is refused by it.
#[test]
fn a_piece_of_an_element_s_copy_begins_no_field() {
    let at = |offset, width, address| Access {
        steps: vec![24],
        ..read(offset, width, address)
    };
    let loads = || vec![at(0, 16, 0x110), at(16, 8, 0x114)];
    let element = Copied {
        steps: vec![24],
        ..copy(0, 24, &[0x110, 0x114])
    };
    let starts = |more: Option<Access>, copies: Vec<Copied>| {
        let doc = with_copies(image(), loads().into_iter().chain(more).collect(), copies);
        let accesses = accesses(&record(&doc), Some(24));
        let starts = atlas_choices::names::access_starts(&accesses, &[]);
        starts.into_iter().map(|(o, _)| o).collect::<Vec<_>>()
    };
    assert_eq!(starts(None, vec![element.clone()]), [0]);
    assert_eq!(starts(None, vec![]), [0, 16]);
    let written = write(16, 4, 0x130);
    assert_eq!(starts(Some(written), vec![element.clone()]), [0, 16]);
    // The code goes from there on over an array inside the element: values of 2 bytes, one after
    // the other, counted from this element or from the next. The controls: from elsewhere, and
    // values with something between them, or that lie over each other. ⚠ From elsewhere is the known
    // limit: a loop that fills the array at 8 and goes on into a neighbour at 16 shows no second one.
    let array = |offset, width, by| {
        let value = step(offset, width, &[by], 0x130);
        starts(Some(value), vec![element.clone()])
    };
    assert_eq!(
        (array(16, 2, 2), array(40, 2, 2)),
        (vec![0, 16], vec![0, 16])
    );
    assert_eq!((array(18, 2, 2), array(8, 2, 2)), (vec![0], vec![0]));
    assert_eq!((array(16, 2, 4), array(16, 16, 2)), (vec![0], vec![0]));
    // An unrolled loop over an array at 12 has an access at 16 as well, in the middle of it. The
    // controls: what lies before the value at 16 is a field of each element, is of another width, or
    // is the start of another array, farther away.
    let before = |more: &[Access]| {
        let value = step(16, 4, &[4], 0x130);
        let all = loads().into_iter().chain(more.iter().cloned());
        let doc = with_copies(image(), all.chain([value]).collect(), vec![element.clone()]);
        let starts = accesses(&record(&doc), Some(24));
        let starts = atlas_choices::names::access_starts(&starts, &[]);
        starts.iter().any(|(o, _)| *o == 16)
    };
    let unrolled = [12, 20].map(|at| step(at, 4, &[4], 0x130));
    assert!(!before(&unrolled));
    assert!(before(&[step(12, 4, &[24], 0x130)]));
    assert!(before(&[step(12, 2, &[4], 0x130)]));
    assert!(before(&[step(8, 4, &[4], 0x130)]));
    // Nor are values wider than any field is.
    assert_eq!((array(16, 8, 8), array(16, 12, 12)), (vec![0, 16], vec![0]));
    // Of a copy at an exact offset, that says nothing.
    let value = step(16, 2, &[2], 0x130);
    let exact = copied().into_iter().chain([value]).collect();
    let exact = with_copies(image(), exact, vec![copy(0, 24, &[0x110, 0x114])]);
    assert_eq!(BTreeSet::from([0]), starts_of_fields(&exact));

    let doc = with_copies(image(), loads(), vec![element]);
    assert_eq!(None, sized(&doc));
    assert_eq!(None, reach::copies_refused(&[(&key(), record(&doc))]));
    assert_eq!(
        reach::copies(&record(&doc)),
        [
            "the library copies 0x18 bytes of it, and any multiple of 0x18 further, read in the \
             code at 0x110, 0x114 (fn_100), through the call at 0x20"
        ]
    );
}

fn read_at(offset: i64) -> Access {
    read(offset, 32, 0x110)
}

/// Where the rules of a field say one may begin.
fn starts_of_fields(doc: &Value) -> BTreeSet<u64> {
    let accesses = accesses(&record(doc), None);
    let starts = atlas_choices::names::access_starts(&accesses, &[]);
    starts.into_iter().map(|(offset, _)| offset).collect()
}

/// A read of `width` bytes of the library's own copy, which two instructions made.
fn own(offset: i64, width: u64, at: u64) -> OwnCopy {
    OwnCopy {
        offset,
        width,
        at,
        function: 0x200,
        copied: vec![0x110, 0x118],
        through: vec![0x20],
    }
}

/// [`with_copies`], and reads of the library's own copy.
fn with_own(doc: Value, accesses: Vec<Access>, copies: Vec<Copied>, own: Vec<OwnCopy>) -> Value {
    let mut read = reading(&["stored"], accesses);
    read.functions[0].arguments[0].copies = copies;
    read.functions[0].arguments[0].own_copy = own;
    let mut doc = doc;
    lay(&mut doc, &json!(read)).expect("a reading of the image");
    doc
}

/// The library copies the structure and reads a field of its copy: the field begins there, and what
/// is said of it names the instruction that copied and the one that read. The control is the copy
/// alone, whose pieces begin no field.
#[test]
fn a_read_of_the_library_s_own_copy_begins_a_field() {
    let whole = || vec![copy(0, 24, &[0x110, 0x114])];
    let fields = divided(&[
        (0, "unmeasured0", "uint8_t[4]"),
        (4, "mode", "uint32_t"),
        (8, "unmeasured8", "uint8_t[16]"),
    ]);
    let doc = with_own(image(), copied(), whole(), vec![own(4, 4, 0x210)]);
    assert_eq!(BTreeSet::from([0, 4]), starts_of_fields(&doc));
    assert_eq!(Vec::<&str>::new(), codes(&fields, &doc));
    let control = with_own(image(), copied(), whole(), Vec::new());
    assert_eq!(BTreeSet::from([0]), starts_of_fields(&control));
    assert_eq!(vec![NOT_AT_A_START], codes(&fields, &control));
    let all = accesses(&record(&doc), None);
    let of = all.iter().find(|a| a.offset == 4).expect("the read");
    assert_eq!(
        said(of).expect("read in the code"),
        "read in the code at 0x210 (fn_200), through the call at 0x20, of the library's own copy of \
         the structure, copied at 0x110 and 0x118; no run saw it, and it may be on a way that no \
         run takes"
    );
    let mut many = own(4, 4, 0x210);
    many.copied = (0x110..0x118).collect();
    let doc = with_own(image(), copied(), whole(), vec![many]);
    let all = accesses(&record(&doc), None);
    let of = all.iter().find(|a| a.offset == 4).and_then(said);
    let of = of.expect("read in the code");
    assert!(
        of.contains("copied at 0x110, 0x111, 0x112, 0x113, 0x114, 0x115 and 2 other instructions"),
        "{of}"
    );
}

/// It gives no size, and what goes past a size is evidence against it, as an access is.
#[test]
fn a_read_of_the_library_s_own_copy_gives_no_size() {
    let alone = with_own(image(), Vec::new(), Vec::new(), vec![own(4, 4, 0x210)]);
    assert_eq!(BTreeSet::from([4]), starts_of_fields(&alone));
    assert_eq!(None, sized(&alone));
    assert!(reach::is_read_only(&alone["structures"][key()]));

    let whole = || vec![copy(0, 24, &[0x110, 0x114])];
    let of = |offset| with_own(image(), copied(), whole(), vec![own(offset, 4, 0x210)]);
    assert_eq!(Some((24, true)), sized(&of(20)));
    assert_eq!(None, sized(&of(24)));
    let why = reach::copies_refused(&[(&key(), record(&of(24)))]).expect("refused");
    assert!(
        why.contains("the access at 0x210 is of 4 bytes at +24"),
        "{why}"
    );

    // A cited length.
    let cites = |offset: i64| {
        let mut read = reading(&["stored"], vec![write(0, 4, 0x130)]);
        read.functions[0].arguments[0].lengths = vec![length(0x10, &[0x120])];
        read.functions[0].arguments[0].own_copy = vec![own(offset, 4, 0x210)];
        let mut doc = image();
        lay(&mut doc, &json!(read)).expect("a reading of the image");
        refused(&doc, reads("0x120")).0
    };
    assert_eq!(cites(12), Vec::<&str>::new());
    assert!(cites(16).contains(&NO_SIZE));

    // The writes of a pointer followed completely.
    let writes = |offset: i64| {
        let mut read = reading(&[], vec![write(0, 8, 0x130)]);
        read.functions[0].arguments[0].own_copy = vec![own(offset, 4, 0x210)];
        let mut doc = image();
        lay(&mut doc, &json!(read)).expect("a reading of the image");
        sized(&doc)
    };
    assert_eq!((writes(4), writes(8)), (Some((8, true)), None));
}

/// A run that saw the instruction through the same argument stands, and one that saw it at another
/// place contradicts the reading.
#[test]
fn a_run_s_record_of_the_same_read_stands() {
    let run = |offset: i64| {
        ran(
            image(),
            Some(24),
            json!([saw(offset, 4, "read", false, 0x210)]),
        )
    };
    let laid = |offset| with_own(run(offset), Vec::new(), Vec::new(), vec![own(4, 4, 0x210)]);
    let all = accesses(&record(&laid(4)), None);
    assert_eq!((1, None), (all.len(), said(&all[0])));
    assert!(reach::contradictions(&laid(4)).is_empty());
    assert_eq!(1, reach::contradictions(&laid(8)).len());
}

/// As [`with`] the pointer stored elsewhere, and `copies` of what it points at.
fn with_copies(mut doc: Value, accesses: Vec<Access>, copies: Vec<Copied>) -> Value {
    let mut read = reading(&["stored"], accesses);
    read.functions[0].arguments[0].copies = copies;
    lay(&mut doc, &json!(read)).expect("a reading of the image");
    doc
}

/// `bytes` copied from `offset` on in as many pieces as `at` has instructions.
fn copy(offset: i64, bytes: u64, at: &[u64]) -> Copied {
    Copied {
        offset,
        bytes,
        access: Direction::Read,
        by: By::Moves,
        at: at.to_vec(),
        function: 0x100,
        steps: vec![],
        through: vec![0x20],
    }
}

/// The reads of a copy of 24 bytes.
fn copied() -> Vec<Access> {
    vec![read(0, 16, 0x110), read(16, 8, 0x114)]
}

/// A structure the library copies whole has the copy's length for its size, though the pointer was
/// not followed completely, and says that it is a copy. The controls: the same reads and no copy, a
/// copy of one piece, one that does not begin at the pointer, one to the structure, a call of
/// memcpy, and an access that goes further; two copies of one length are one, and of two lengths
/// none, which the refusal names.
#[test]
fn a_copy_of_the_whole_structure_gives_its_size() {
    let fields = divided(&[(0, "a", "uint64_t"), (8, "unmeasured8", "uint8_t[16]")]);
    let whole = copy(0, 24, &[0x110, 0x114]);
    let of = |more: Option<Access>, copies: Vec<Copied>| {
        with_copies(image(), copied().into_iter().chain(more).collect(), copies)
    };
    let doc = of(None, vec![whole.clone()]);
    assert_eq!(Some((24, true)), sized(&doc));
    assert_eq!(Vec::<&str>::new(), codes(&fields, &doc));
    let (_, said) = largest(&[&key()], &doc).expect("a size");
    assert_eq!(
        "at least 24 bytes: the library copies 0x18 bytes, read in the code at 0x110, 0x114 \
         (fn_100), through the call at 0x20; the pointer was not followed completely (stored), so \
         the structure may be longer; no run measured it",
        said.expect("by the reading alone")
    );
    // Followed completely, that is not said.
    let mut whole_read = reading(&[], copied());
    whole_read.functions[0].arguments[0].copies = vec![whole.clone()];
    let mut followed = image();
    lay(&mut followed, &json!(whole_read)).expect("a reading of the image");
    let (_, said) = largest(&[&key()], &followed).expect("a size");
    assert!(said
        .expect("read")
        .ends_with("the call at 0x20; no run measured it"));
    let string = Copied {
        by: By::String,
        at: vec![0x110],
        ..whole.clone()
    };
    assert_eq!(Some((24, true)), sized(&of(None, vec![string])));
    let again = copy(0, 24, &[0x130, 0x134, 0x138]);
    assert_eq!(
        Some((24, true)),
        sized(&of(None, vec![whole.clone(), again]))
    );
    let element = step(8, 8, &[24], 0x118);
    assert_eq!(
        Some((24, true)),
        sized(&of(Some(element), vec![whole.clone()]))
    );
    // The one before it is an element too.
    let before = step(8 - 24, 8, &[24], 0x118);
    assert_eq!(
        Some((24, true)),
        sized(&of(Some(before), vec![whole.clone()]))
    );

    let import = Copied {
        by: By::Import,
        at: vec![0x110],
        ..whole.clone()
    };
    let onto = Copied {
        access: Direction::Write,
        ..whole.clone()
    };
    for (why, copies) in [
        ("no copy", vec![]),
        ("one piece", vec![copy(0, 16, &[0x110])]),
        ("from further on", vec![copy(8, 16, &[0x110, 0x114])]),
        ("copied to", vec![onto]),
        ("memcpy", vec![import]),
    ] {
        let doc = of(None, copies);
        assert_eq!(None, sized(&doc), "{why}");
        assert_eq!(vec!["no-measured-size"], codes(&fields, &doc), "{why}");
        assert_eq!(
            None,
            reach::copies_refused(&[(&key(), record(&doc))]),
            "{why}"
        );
    }
    let refused = |doc: &Value, says: &[&str]| {
        assert_eq!(None, sized(doc));
        assert_eq!(
            vec!["copies-give-no-size", "no-measured-size"],
            codes(&fields, doc)
        );
        let why = reach::copies_refused(&[(&key(), record(doc))]).expect("refused");
        assert!(says.iter().all(|s| why.contains(s)), "{why}");
    };
    let shorter = copy(0, 20, &[0x140, 0x144]);
    refused(
        &of(None, vec![whole.clone(), shorter]),
        &["0x18 bytes", "0x14 bytes", "0x110", "0x140"],
    );
    let further = step(48 + 8, 8, &[24], 0x118);
    for past in [
        read(24, 4, 0x118),
        read(20, 8, 0x118),
        write(32, 1, 0x118),
        further,
    ] {
        let doc = of(Some(past), vec![whole.clone()]);
        refused(&doc, &["0x18 bytes", "0x118"]);
    }
    // An access of a run counts as well.
    let run = ran(image(), None, json!([saw(24, 4, "read", false, 0x118)]));
    refused(
        &with_copies(run, copied(), vec![whole.clone()]),
        &["0x18 bytes", "0x118", "+24"],
    );
    let below = of(Some(write(-8, 8, 0x118)), vec![whole]);
    assert_eq!(None, sized(&below));
    let why = reach::copies_refused(&[(&key(), record(&below))]).expect("refused");
    assert!(why.contains("0x118") && why.contains("-8"), "{why}");
}

/// The writes of a complete reading give no size where something was reached past them, by a run or
/// through another layout the structure is bound to, nor beside a layout that begins below its
/// pointer. The control is each with that taken away.
#[test]
fn a_size_by_the_writes_is_held_to_everything_reached() {
    let written = || vec![write(0, 8, 0x110), write(8, 8, 0x114)];
    let run = |offset: i64| ran(image(), None, json!([saw(offset, 4, "read", false, 0x118)]));
    assert_eq!(
        Some((16, true)),
        sized(&with(run(12), &[], written())),
        "inside"
    );
    assert_eq!(None, sized(&with(run(16), &[], written())), "past");

    let other = "libInvented:AAAAAAAAAAA:arg0";
    let beside = |second: Vec<Access>, below: bool| {
        let one = with(image(), &["stored"], second);
        let mut both = with(image(), &[], written());
        both["structures"][other] = one["structures"][key()].clone();
        if below {
            both["structures"][other]["kind"] = json!("below_pointer");
        }
        largest(&[&key(), other], &both).map(|(bytes, _)| bytes)
    };
    assert_eq!(Some(16), beside(vec![read(8, 8, 0x140)], false));
    assert_eq!(None, beside(vec![read(8, 16, 0x140)], false));
    // At an index: of an array of the structure, and of one that begins past it.
    assert_eq!(Some(16), beside(vec![step(8, 8, &[16], 0x140)], false));
    assert_eq!(None, beside(vec![step(16, 8, &[4], 0x140)], false));
    // From inside the element before, over its end.
    assert_eq!(None, beside(vec![step(8 - 16, 12, &[16], 0x140)], false));
    assert_eq!(None, beside(vec![read(8, 8, 0x140)], true));
}

/// A reading that does not list the argument says nothing of it: no size, no access and no fault,
/// though an argument with no loss listed is one followed completely. The control lists it.
#[test]
fn an_argument_not_listed_is_not_one_followed_completely() {
    let fields = divided(&[(0, "a", "uint64_t")]);
    let run = || ran(image(), None, json!([saw(0, 8, "read", false, 0x118)]));
    let listed = with(run(), &[], vec![write(0, 8, 0x110)]);
    assert_eq!(Some((8, true)), sized(&listed));
    assert_eq!(Vec::<&str>::new(), codes(&fields, &listed));

    let mut none = reading(&[], Vec::new());
    none.functions[0].arguments.clear();
    let mut without_argument = run();
    lay(&mut without_argument, &json!(none)).expect("a reading of the image");
    none.functions.clear();
    let mut without_function = run();
    lay(&mut without_function, &json!(none)).expect("a reading of the image");
    for doc in [without_argument, without_function] {
        assert_eq!(run(), doc);
        assert_eq!(None, sized(&doc));
        assert_eq!(vec!["no-measured-size"], codes(&fields, &doc));
        assert_eq!(None, reach::copies_refused(&[(&key(), record(&doc))]));
        assert_eq!(BTreeSet::from([0]), starts(&doc, None));
    }
    // One listed with no access of its own has none to give a size either.
    let nothing = with(run(), &[], Vec::new());
    assert_eq!(None, sized(&nothing));
}

/// Beside a run's writes a longer copy is a size too, and beside a console's exact size it is none.
/// Bound to a layout with another copy, the two are held together.
#[test]
fn a_copy_stands_beside_a_run_and_beside_another_layout() {
    let run = ran(image(), Some(8), json!([saw(0, 8, "write", false, 0x150)]));
    let doc = with_copies(run, copied(), vec![copy(0, 24, &[0x110, 0x114])]);
    assert_eq!(Some((24, true)), sized(&doc));
    let written = divided(&[(0, "a", "uint64_t")]);
    assert_eq!(Vec::<&str>::new(), codes(&written, &doc));
    let mut console = doc.clone();
    console["structures"][key()]["write_extent"]["console"] = json!("an invented run");
    assert_eq!(Some((8, false)), sized(&console));

    let other = "libInvented:AAAAAAAAAAA:arg0";
    let two = |bytes: u64| {
        let one = with_copies(image(), copied(), vec![copy(0, bytes, &[0x140, 0x144])]);
        let mut both = with_copies(image(), copied(), vec![copy(0, 24, &[0x110, 0x114])]);
        both["structures"][other] = one["structures"][key()].clone();
        largest(&[&key(), other], &both).map(|(bytes, _)| bytes)
    };
    assert_eq!((Some(24), None), (two(24), two(32)));
}

/// The reading is laid over its own image's measurement alone, a layout of another image takes
/// nothing of it, and without a file the measurement is as it was. The control is the same
/// directory with the file.
#[test]
fn a_reading_is_laid_over_its_own_image_alone() {
    let mut other = image();
    other["image"]["sha256"] = json!("1".repeat(64));
    let why = lay(&mut other, &json!(reading(&[], vec![write(0, 4, 0x110)]))).unwrap_err();
    assert!(why.contains("measure one of them again"), "{why}");

    let mut beside = ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    beside["structures"][key()]["only_in"] = json!("libInvented_sys.sprx");
    let beside = with(beside, &[], vec![write(8, 4, 0x114)]);
    assert_eq!(BTreeSet::from([0]), starts(&beside, None));
    assert_eq!(Some((4, false)), sized(&beside));
}

/// What an access says it rests on: the instruction, the function and the calls, in order.
#[test]
fn an_access_read_in_the_code_says_where_and_through_which_calls() {
    let say = |through: &[u64]| {
        let mut a = write(4, 4, 0x11fd);
        a.through = through.to_vec();
        let doc = with(image(), &[], vec![a]);
        said(&accesses(&record(&doc), None)[0]).expect("read in the code")
    };
    assert_eq!(
        "read in the code at 0x11fd (fn_100), through the calls at 0x20a2 and 0xd63; no run saw it",
        say(&[0x20a2, 0xd63])
    );
    assert!(say(&[0x20a2]).contains("(fn_100), through the call at 0x20a2; no run"));
    assert_eq!(
        "read in the code at 0x11fd (fn_100); no run saw it",
        say(&[])
    );
    let run = ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    assert_eq!(None, said(&accesses(&record(&run), None)[0]));
}

/// A field's size may be a constant set's, and the entry's end counts it.
#[test]
fn the_end_of_the_fields_counts_a_constant_set() {
    let mut names = divided(&[(0, "a", "uint32_t"), (4, "mode", "SceInventedMode")]);
    let entry = names["structures"][0].clone();
    assert_eq!(None, reach::fields_end(&entry, &constant_set_sizes(&names)));
    names.insert(
        "constants".into(),
        json!([{"set": "SceInventedMode", "base": "uint32_t", "values": []}]),
    );
    assert_eq!(
        Some(8),
        reach::fields_end(&entry, &constant_set_sizes(&names))
    );
}

/// `bytes` handed on with the pointer in a pair, the number set at `set`.
fn length(bytes: u64, set: &[u64]) -> Length {
    Length {
        offset: 0,
        bytes,
        parameter: 5,
        set: set.to_vec(),
        data: None,
        at: 0x190,
        function: 0x100,
        through: vec![0x44],
    }
}

/// `doc` with the reading of `accesses` laid over it, the pointer stored, and `lengths` handed on.
fn with_lengths(mut doc: Value, accesses: Vec<Access>, lengths: Vec<Length>) -> Value {
    let mut read = reading(&["stored"], accesses);
    read.functions[0].arguments[0].lengths = lengths;
    lay(&mut doc, &json!(read)).expect("a reading of the image");
    doc
}

/// [`divided`], its size by a `source` that cites `at` of `image`.
fn cited(fields: &[(u64, &str, &str)], source: Value) -> Map<String, Value> {
    let mut names = divided(fields);
    let sources = names["structures"][0]["sources"].as_array_mut();
    sources.expect("sources").push(source);
    names
}

fn reads(at: &str) -> Value {
    json!({"for": ["size"], "kind": "reading", "image": "libInvented.sprx", "at": at})
}

const SIXTEEN: [(u64, &str, &str); 2] =
    [(0, "result", "int32_t"), (4, "unmeasured4", "uint8_t[12]")];
const NO_SIZE: &str = "length-gives-no-size";

/// The faults of a structure of [`SIXTEEN`] whose size cites 0x120, and what is said of the size.
fn refused(doc: &Value, source: Value) -> (Vec<&'static str>, String) {
    let faults = check(&cited(&SIXTEEN, source), doc);
    let said = faults.iter().find(|f| f.code == NO_SIZE);
    let said = said.map(|f| f.message.clone()).unwrap_or_default();
    (faults.into_iter().map(|f| f.code).collect(), said)
}

/// The case the rule was made for: the code writes 4 bytes and hands the pointer on with 0x10. A
/// reading that cites where the number is set gives the size, and says what is read and what is
/// somebody's word. The control is the same without the source: the number proposes no size.
#[test]
fn a_cited_length_is_the_structure_s_size() {
    let doc = with_lengths(
        image(),
        vec![write(0, 4, 0x110)],
        vec![length(0x10, &[0x11c, 0x120])],
    );
    assert_eq!(None, sized(&doc));
    assert_eq!(vec!["no-measured-size"], codes(&divided(&SIXTEEN), &doc));
    let shown = reach::lengths(&record(&doc));
    assert_eq!(shown.len(), 1);
    assert!(shown[0].contains("the number 0x10 (set at 0x11c and 0x120)"));
    assert!(shown[0].contains("gives no size unless a reading cited"));

    for at in ["0x120", "0x11c"] {
        assert_eq!(Vec::<&str>::new(), codes(&cited(&SIXTEEN, reads(at)), &doc));
    }
    let model = json!({"for": ["size"], "kind": "model-reading", "model": "example/model",
                       "image": "libInvented.sprx", "at": "0x120", "insn": "mov [rbp-8], 0x10"});
    assert_eq!(
        Vec::<&str>::new(),
        codes(&cited(&SIXTEEN, model.clone()), &doc)
    );
    let said = |source: Value| {
        let names = cited(&SIXTEEN, source);
        let entry = &names["structures"][0];
        let (bytes, said) = reach::largest_of(entry, &[&key()], &doc).expect("a size");
        assert_eq!(0x10, bytes);
        said.expect("said")
    };
    let person = said(reads("0x120"));
    for part in [
        "the library hands on 0x10 bytes with the pointer",
        "the call at 0x190 (fn_100), through the call at 0x44",
        "That the number is the length is a person's reading, at 0x120 (fn_100)",
        "no run measured it",
    ] {
        assert!(person.contains(part), "{person}");
    }
    assert!(said(model).contains("is the reading of example/model, at 0x120"));
    // The fields end there and nowhere else.
    for end in ["uint8_t[4]", "uint8_t[20]"] {
        let fields = [(0, "result", "int32_t"), (4, "unmeasured4", end)];
        let codes = codes(&cited(&fields, reads("0x120")), &doc);
        assert!(codes.contains(&"size-not-the-length"), "{codes:?}");
    }
}

/// The number is the one the cited instruction sets, and goes with the structure's own pointer.
#[test]
fn a_length_is_cited_where_it_is_set_and_of_the_pointer_itself() {
    let of = |length: Length| with_lengths(image(), vec![write(0, 4, 0x110)], vec![length]);
    let holds = refused(&of(length(0x10, &[0x120])), reads("0x120"));
    assert_eq!((vec![], String::new()), holds);
    // Cited where another number is set, or none.
    let (codes, why) = refused(&of(length(0x10, &[0x120])), reads("0x124"));
    assert_eq!(vec![NO_SIZE, "no-measured-size"], codes);
    assert!(why.contains("no constant number set at 0x124"), "{why}");
    assert!(
        why.contains("What goes with it: 0x10 (set at 0x120)"),
        "{why}"
    );
    // Another number than the fields end at.
    let (codes, _) = refused(&of(length(0x18, &[0x120])), reads("0x120"));
    assert!(codes.contains(&"size-not-the-length"), "{codes:?}");
    // With a pointer into the structure.
    let inside = Length {
        offset: 4,
        ..length(0x10, &[0x120])
    };
    let (codes, why) = refused(&of(inside), reads("0x120"));
    assert_eq!(vec![NO_SIZE, "no-measured-size"], codes);
    assert!(why.contains("the pointer +0x4"), "{why}");
    // Nothing handed on, of this argument.
    let none = with_lengths(image(), vec![write(0, 4, 0x110)], Vec::new());
    let (codes, why) = refused(&none, reads("0x120"));
    assert_eq!(vec![NO_SIZE, "no-measured-size"], codes);
    assert!(why.contains("None goes with it"), "{why}");
    // Two numbers go with it, set at one instruction on two ways or at two: whichever is cited, or
    // both. The control is the same number twice.
    let two = |bytes: u64, at: u64| {
        let two = vec![length(0x10, &[0x120]), length(bytes, &[at])];
        with_lengths(image(), vec![write(0, 4, 0x110)], two)
    };
    for (at, cites) in [(0x120, "0x120"), (0x124, "0x120"), (0x124, "0x124")] {
        let (codes, why) = refused(&two(0x18, at), reads(cites));
        assert_eq!(vec![NO_SIZE, "no-measured-size"], codes);
        for part in [
            "two numbers",
            "0x10 (set at 0x120)",
            &format!("0x18 (set at {at:#x})"),
        ] {
            assert!(why.contains(part), "{why}");
        }
    }
    let mut both = cited(&SIXTEEN, reads("0x120"));
    let sources = both["structures"][0]["sources"].as_array_mut();
    sources.expect("sources").push(reads("0x124"));
    assert!(self::codes(&both, &two(0x18, 0x124)).contains(&NO_SIZE));
    assert_eq!(Vec::<&str>::new(), self::codes(&both, &two(0x10, 0x124)));
    // In another image, or with nothing read.
    let mut other = reads("0x120");
    other["image"] = json!("libOther.sprx");
    let (codes, why) = refused(&of(length(0x10, &[0x120])), other);
    assert!(
        codes.contains(&NO_SIZE) && why.contains("libOther.sprx"),
        "{why}"
    );
    // By a program that calls the library: its code is not what was read.
    let mut corpus = reads("0x120");
    corpus["corpus"] = json!("example");
    assert!(refused(&of(length(0x10, &[0x120])), corpus)
        .0
        .contains(&NO_SIZE));
    let run = ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    assert!(refused(&run, reads("0x120")).1.contains("--kind reach"));
}

/// What is known of the structure holds against the length: whatever reaches past it, and another
/// size shown. What ends inside it says nothing against it.
#[test]
fn a_length_something_reaches_past_gives_no_size() {
    let of = |doc: Value, more: Access| {
        let accesses = vec![write(0, 4, 0x110), more];
        with_lengths(doc, accesses, vec![length(0x10, &[0x120])])
    };
    let inside = of(image(), read(12, 4, 0x130));
    assert_eq!(Vec::<&str>::new(), refused(&inside, reads("0x120")).0);
    for past in [read(16, 1, 0x130), write(12, 8, 0x130)] {
        let (codes, why) = refused(&of(image(), past), reads("0x120"));
        assert!(codes.contains(&NO_SIZE), "{codes:?}");
        assert!(why.contains("0x130"), "{why}");
    }
    // One below the pointer: no structure begins there, whatever the number is.
    let below = of(image(), write(-4, 4, 0x130));
    let entry = &cited(&SIXTEEN, reads("0x120"))["structures"][0];
    let why = reach::cited_size(entry, &[(&key(), record(&below))]);
    assert!(why.expect("cited").expect_err("refused").contains("at -4"));
    // An array inside ends there as well as it can be known.
    let array = of(image(), step(8, 4, &[4], 0x130));
    assert_eq!(Vec::<&str>::new(), refused(&array, reads("0x120")).0);
    let array = of(image(), step(16, 4, &[4], 0x130));
    assert!(refused(&array, reads("0x120")).0.contains(&NO_SIZE));

    // A run's own: shorter is one path's reach, longer is not.
    let run = |bytes: u64| {
        let doc = ran(
            image(),
            Some(bytes),
            json!([saw(0, bytes, "write", true, 0x150)]),
        );
        of(doc, read(12, 4, 0x130))
    };
    assert_eq!(Vec::<&str>::new(), refused(&run(4), reads("0x120")).0);
    let (codes, why) = refused(&run(24), reads("0x120"));
    assert!(codes.contains(&NO_SIZE), "{codes:?}");
    assert!(why.contains("0x18 bytes"), "{why}");
    // A console's is exact, shorter as well.
    let console = |bytes: u64| {
        let mut doc = run(bytes);
        doc["structures"][key()]["write_extent"]["console"] = json!("a run");
        refused(&doc, reads("0x120"))
    };
    assert!(!console(16).0.contains(&NO_SIZE));
    let (codes, why) = console(8);
    assert!(codes.contains(&NO_SIZE), "{codes:?}");
    assert!(why.contains("a console's size"), "{why}");

    // A copy of the whole.
    let copied = |bytes: u64| {
        let mut read = reading(
            &["stored"],
            vec![read(0, 8, 0x140), read(bytes as i64 - 8, 8, 0x144)],
        );
        let argument = &mut read.functions[0].arguments[0];
        argument.lengths = vec![length(0x10, &[0x120])];
        argument.copies = vec![Copied {
            offset: 0,
            bytes,
            access: Direction::Read,
            by: By::Moves,
            at: vec![0x140, 0x144],
            function: 0x100,
            steps: vec![],
            through: Vec::new(),
        }];
        let mut doc = image();
        lay(&mut doc, &json!(read)).expect("a reading of the image");
        refused(&doc, reads("0x120"))
    };
    assert!(!copied(16).0.contains(&NO_SIZE));
    assert!(copied(12).0.contains(&NO_SIZE));
    assert!(copied(24).0.contains(&NO_SIZE));
}

/// Each thing known holds alone: a run's access, how far a run reached, and a copy of a part.
#[test]
fn each_thing_that_reaches_past_a_length_is_enough() {
    let laid = |doc: Value, copies: Vec<Copied>| {
        let mut read = reading(&["stored"], vec![write(0, 4, 0x110)]);
        let argument = &mut read.functions[0].arguments[0];
        argument.lengths = vec![length(0x10, &[0x120])];
        argument.copies = copies;
        let mut doc = doc;
        lay(&mut doc, &json!(read)).expect("a reading of the image");
        refused(&doc, reads("0x120"))
    };
    let run = |offset: i64, extent: Option<u64>| {
        let mut doc = ran(image(), None, json!([saw(offset, 4, "read", false, 0x150)]));
        let record = &mut doc["structures"][key()];
        match extent {
            Some(bytes) => record["access_extent"]["bytes"] = json!(bytes),
            None => {
                record.as_object_mut().expect("one").remove("access_extent");
            }
        }
        laid(doc, Vec::new())
    };
    assert!(!run(12, None).0.contains(&NO_SIZE));
    assert!(run(16, None).1.contains("the access at 0x150"));
    assert!(!run(12, Some(16)).0.contains(&NO_SIZE));
    assert!(run(12, Some(17)).1.contains("access extent"));
    let copied = |bytes: u64, steps: &[u64]| {
        let part = Copied {
            offset: 8,
            bytes,
            access: Direction::Read,
            by: By::Moves,
            at: vec![0x140, 0x144],
            function: 0x100,
            steps: steps.to_vec(),
            through: Vec::new(),
        };
        laid(image(), vec![part])
    };
    assert!(!copied(8, &[]).0.contains(&NO_SIZE));
    assert!(copied(12, &[]).1.contains("a copy of 0xc bytes from +0x8"));
    // An element's next one goes past no length.
    assert!(!copied(12, &[16]).0.contains(&NO_SIZE));
}

/// A number handed on with an address inside the structure holds as a copy from there does: a header of
/// 16 bytes and a body of 32 behind it are no structure of 16. The control ends where the length does.
#[test]
fn a_length_from_further_on_that_ends_past_gives_no_size() {
    let of = |offset: i64, bytes: u64| {
        let further = Length {
            offset,
            ..length(bytes, &[0x124])
        };
        let both = vec![length(0x10, &[0x120]), further];
        let doc = with_lengths(image(), vec![write(0, 4, 0x110)], both);
        refused(&doc, reads("0x120"))
    };
    for (offset, bytes) in [(4, 12), (4, 4), (15, 1)] {
        assert_eq!((vec![], String::new()), of(offset, bytes));
    }
    // The body, the second element of an array, one byte too many, and one that begins below.
    for (offset, bytes) in [(16, 32), (16, 16), (4, 13), (-4, 4)] {
        let (codes, why) = of(offset, bytes);
        assert_eq!(vec![NO_SIZE, "no-measured-size"], codes);
        for part in [
            &format!("the pointer {offset:+#x}"),
            &format!("goes past them: {bytes:#x} (set at 0x124)"),
        ] {
            assert!(why.contains(part), "{why}");
        }
    }
}

/// A run that gives the same size stands: it says more than a number does. The control is a run that
/// saw less.
#[test]
fn a_run_s_size_stands_beside_the_same_length() {
    let names = cited(&SIXTEEN, reads("0x120"));
    let entry = &names["structures"][0];
    let by_citation = |written: u64| {
        let doc = ran(
            image(),
            Some(written),
            json!([saw(0, written, "write", true, 0x150)]),
        );
        let doc = with_lengths(doc, vec![write(0, 4, 0x110)], vec![length(0x10, &[0x120])]);
        assert_eq!(Vec::<&str>::new(), codes(&names, &doc));
        let (bytes, said) = reach::largest_of(entry, &[&key()], &doc).expect("a size");
        assert_eq!(16, bytes);
        let cited = reach::is_sized_by_citation(entry, &doc, &constant_set_sizes(&names));
        assert_eq!(said.is_some(), cited);
        cited
    };
    assert_eq!((false, true), (by_citation(16), by_citation(4)));
}

/// A size the fields' alignment does not allow is refused here, and not first by the compiler that
/// reads the header.
#[test]
fn a_size_holds_the_alignment_of_the_fields() {
    let of = |bytes: u64, field: &str, rest: &str| {
        let doc = with_lengths(
            image(),
            vec![write(0, 8, 0x110)],
            vec![length(bytes, &[0x120])],
        );
        let fields = [(0, "value", field), (8, "unmeasured8", rest)];
        codes(&cited(&fields, reads("0x120")), &doc)
    };
    assert_eq!(vec!["size-not-aligned"], of(22, "uint64_t", "uint8_t[14]"));
    assert_eq!(Vec::<&str>::new(), of(24, "uint64_t", "uint8_t[16]"));
    // An array is aligned as its element.
    assert_eq!(Vec::<&str>::new(), of(22, "uint8_t[8]", "uint8_t[14]"));
}

/// Where a run measured such a size, the refusal names the field to give as bytes, and with it so given
/// nothing is refused. Of a length only cited it does not: that one may be the wrong number.
#[test]
fn an_unaligned_size_a_run_measured_is_laid_out_with_bytes() {
    let fields = |first| [(0, "value", first), (8, "count", "uint32_t")];
    let saw_both = json!([
        saw(0, 8, "write", false, 0x110),
        saw(8, 4, "write", false, 0x114)
    ]);
    let run = ran(image(), Some(12), saw_both);
    let faults = check(&divided(&fields("uint64_t")), &run);
    let [fault] = &faults[..] else {
        panic!("{faults:?}")
    };
    assert_eq!("size-not-aligned", fault.code);
    let said = &fault.message;
    assert!(said.contains("(value) as uint8_t[8]"), "{said}");
    assert!(!said.contains("(count)"), "{said}");
    assert_eq!(
        Vec::<&str>::new(),
        codes(&divided(&fields("uint8_t[8]")), &run)
    );

    let read = vec![write(0, 8, 0x110), write(8, 4, 0x114)];
    let doc = with_lengths(image(), read, vec![length(12, &[0x120])]);
    let faults = check(&cited(&fields("uint64_t"), reads("0x120")), &doc);
    let [fault] = &faults[..] else {
        panic!("{faults:?}")
    };
    assert_eq!("size-not-aligned", fault.code);
    assert!(!fault.message.contains("uint8_t"), "{}", fault.message);
}

/// A structure laid out by a run's size keeps it: a longer length it cites is refused as not the
/// fields' end, and takes nothing from the size they are held to.
#[test]
fn a_longer_length_does_not_move_the_size_the_fields_end_at() {
    let doc = ran(image(), Some(4), json!([saw(0, 4, "write", false, 0x110)]));
    let doc = with_lengths(doc, vec![write(0, 4, 0x110)], vec![length(0x10, &[0x120])]);
    let four = [(0, "result", "int32_t")];
    assert_eq!(Vec::<&str>::new(), codes(&divided(&four), &doc));
    assert_eq!(
        vec!["size-not-the-length"],
        codes(&cited(&four, reads("0x120")), &doc)
    );
    // The control: the fields go on to the length.
    assert_eq!(
        Vec::<&str>::new(),
        codes(&cited(&SIXTEEN, reads("0x120")), &doc)
    );
}

/// Only somebody's reading of the instruction says the number is a length, and only of a structure
/// that has fields.
#[test]
fn only_a_reading_gives_a_size_and_only_to_a_structure_with_fields() {
    let doc = with_lengths(
        image(),
        vec![write(0, 4, 0x110)],
        vec![length(0x10, &[0x120])],
    );
    for source in [
        json!({"for": ["size"], "kind": "measurement", "fact": "0x10 bytes"}),
        json!({"for": ["size"], "kind": "decision", "ref": "decision-1"}),
    ] {
        let codes = codes(&cited(&SIXTEEN, source), &doc);
        assert!(codes.contains(&"bad-source"), "{codes:?}");
    }
    let mut opaque = cited(&SIXTEEN, reads("0x120"));
    let entry = opaque["structures"][0].as_object_mut().expect("an entry");
    entry.remove("fields");
    entry.insert("opaque".into(), json!(true));
    let found = codes(&opaque, &doc);
    assert!(found.contains(&"opaque-with-a-size"), "{found:?}");
    let entry = opaque["structures"][0].as_object_mut().expect("an entry");
    entry["sources"].as_array_mut().expect("sources").pop();
    assert_eq!(Vec::<&str>::new(), codes(&opaque, &doc));
    // Of a field, a size is no part.
    let mut field = divided(&SIXTEEN);
    field["structures"][0]["fields"][0]["sources"][0]["for"] = json!(["name", "type", "size"]);
    let found = codes(&field, &doc);
    assert!(found.contains(&"bad-source"), "{found:?}");
}
