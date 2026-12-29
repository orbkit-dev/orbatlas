// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atl-107.76: a function's C takes in no case of a jump table past the table's end. Over jumps.c's
//! module, whose tables lie one after another, and the pinned decomp. The control of every reading
//! is the same one with the image's tables kept from decomp: it shows the other function's code, or
//! is the same where decomp reads the table right itself. ⚠ A missing decomp or LLVM is a failure,
//! never a skip.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use atlas_decomp::decomp::{Decomp, Decompiler};
use atlas_decomp::listing::{self, Decoded, Line, Naming};
use atlas_decomp::tables::{End, Listed, Tables};
use atlas_image::callsites;
use atlas_image::ghidra_image::{binary_image, BinaryImage};
use atlas_image::image::{self, Image};
use atlas_testkit::sce::JUMPS_EXPORTS;
use atlas_testkit::{nid, sha256};
use serde_json::json;

fn raw() -> &'static Vec<u8> {
    static RAW: OnceLock<Vec<u8>> = OnceLock::new();
    RAW.get_or_init(|| {
        let dir = atlas_testkit::temp::TempDir::new().expect("fixture directory");
        let module = atlas_testkit::sce::build_jumps(&dir).unwrap_or_else(|e| panic!("{e}"));
        std::fs::read(module).expect("jumps.oelf")
    })
}

struct Module {
    image: Arc<Image>,
    written: BinaryImage,
    tables: Arc<Tables>,
    /// What `.eh_frame` lists.
    functions: Vec<(u64, u64)>,
}

fn module() -> Module {
    let image = Image::read(raw().clone()).expect("jumps' image");
    let naming = Naming {
        image: image::Naming {
            names: JUMPS_EXPORTS
                .iter()
                .map(|n| (nid(n), n.to_string()))
                .collect(),
            ..Default::default()
        },
        ..Default::default()
    };
    let written = binary_image(&image, &naming);
    let image = Arc::new(image);
    let functions = callsites::Image::parse(raw()).expect("jumps").functions();
    let tables = Arc::new(Tables::new(Arc::clone(&image), &functions));
    Module {
        image,
        written,
        tables,
        functions,
    }
}

impl Module {
    fn at(&self, name: &str) -> u64 {
        self.image.export_address(&nid(name)).expect("exported")
    }

    /// The C of `names`, one after another in one decomp, and what it was sent; without `told`, the
    /// image's tables are kept from it.
    fn read(&self, names: &[&str], told: bool) -> (Vec<String>, String) {
        let dir = atlas_testkit::temp::TempDir::new().expect("trace directory");
        let trace = dir.join("trace.txt");
        let root = atlas_testkit::pins::ghidra().unwrap_or_else(|e| panic!("{e}"));
        let mut d = Decompiler::new(Decomp {
            trace: Some(trace.clone()),
            ..Decomp::at(&root)
        });
        let sha = sha256(raw());
        let callees = ["sceJumpsByte", "sceJumpsOpen", "sceJumpsDead"].map(String::from);
        d.open_recovering(
            &sha,
            self.written.clone(),
            Vec::new(),
            callees.into_iter().collect(),
        );
        if told {
            d.set_tables(&sha, self.tables.clone());
        }
        let read = |name: &&str| {
            // One read before is read again.
            d.forget(&sha, self.at(name));
            match d.decompile(&sha, self.at(name)) {
                Ok(c) => c.tokens.iter().map(|t| t.text.as_str()).collect(),
                Err(e) => e.to_string(),
            }
        };
        let c = names.iter().map(read).collect();
        (c, std::fs::read_to_string(&trace).expect("the trace"))
    }

    /// The start of the function before the one at `next`, and its last byte.
    fn before(&self, next: u64) -> (u64, u64) {
        let mut held = (next - 0x40..next)
            .rev()
            .map(|a| (self.tables.holder(a), a));
        held.find(|(held, a)| a != held).expect("a function")
    }

    /// Where `.eh_frame` ends the function `name`.
    fn end(&self, name: &str) -> u64 {
        let at = self.at(name);
        self.functions.iter().find(|f| f.0 == at).expect(name).1
    }

    /// The listing of `name`, with `tables` or by its branches alone.
    fn listing(&self, name: &str, tables: Option<&Tables>) -> Vec<Line> {
        let naming = Naming {
            tables,
            ..Default::default()
        };
        listing::list_export(&self.image, &nid(name), &naming).expect(name)
    }

    fn c(&self, name: &str, told: bool) -> String {
        self.read(&[name], told).0.remove(0)
    }
}

/// Whether `c` shows code of sceJumpsNext, by the numbers its cases alone return.
fn foreign(c: &str) -> bool {
    c.contains("0x7005e0")
}

/// What each value of the one `switch` of `c` returns, `None` for its `default`.
fn returns(c: &str) -> std::collections::BTreeMap<Option<u64>, &str> {
    let (mut out, mut open) = (std::collections::BTreeMap::new(), Vec::new());
    for l in c.lines().map(str::trim) {
        if let Some(v) = l.strip_prefix("case ").and_then(|v| v.strip_suffix(':')) {
            let hex = v.strip_prefix("0x").map(|v| u64::from_str_radix(v, 16));
            open.push(Some(hex.unwrap_or_else(|| v.parse()).expect(l)));
        } else if l == "default:" {
            open.push(None);
        } else if let Some(v) = l.strip_prefix("return ").and_then(|v| v.strip_suffix(';')) {
            out.extend(open.drain(..).map(|o| (o, v)));
        }
    }
    out
}

/// Every value of a table goes where its entry does, also where the last ones lead where earlier ones
/// do: decomp is told one address more, and the C says which case is none of the table's. The control:
/// what each value returned before, and that without a word to tell the first reading stands and
/// says where the table ends.
#[test]
fn each_value_of_a_table_goes_where_its_entry_does() {
    let m = module();
    let (own, c) = (m.c("sceJumpsTail", false), m.c("sceJumpsTail", true));
    assert!(own.matches("0x7005e0").count() > 1, "the control: {own}");
    let (before, after) = (returns(&own), returns(&c));
    let entries = [0, 1, 2, 2, 1, 0, 0];
    for (value, to) in entries.iter().enumerate() {
        let is = format!("0x700340{to}");
        for r in [&before, &after] {
            let at = r.get(&Some(value as u64)).or_else(|| r.get(&None));
            assert_eq!(Some(&is.as_str()), at, "{value}: {own}{c}");
        }
    }
    assert_eq!(1, c.matches("0x7005e0").count(), "{c}");
    assert!(
        c.contains("cases from 7 to 7 are none of the table's"),
        "{c}"
    );
    // And where none can be told.
    let c = m.c("sceJumpsKept", true);
    let (said, rest) = c.split_once('\n').expect(&c);
    assert!(
        said.contains("the cases from 3 on are read from what follows"),
        "{c}"
    );
    assert_eq!(m.c("sceJumpsKept", false), rest);
}

/// A table of four entries by a compare decomp does not match, followed at once by another
/// function's: the four cases and the compare's other way, none of the next table's.
#[test]
fn a_table_ends_at_its_compare_and_not_in_the_next_functions() {
    let m = module();
    let c = m.c("sceJumpsByte", true);
    for own in [
        "0x7000b00",
        "0x7000b01",
        "0x7000b02",
        "0x7000b03",
        "0x7000bff",
    ] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c) && !c.contains("WARNING"), "{c}");
    let own = m.c("sceJumpsByte", false);
    assert!(foreign(&own), "the control: {own}");
}

/// A table decomp reads right stays as it is, the function that owns the next one's too, also where
/// a function read again came before it in the same process; and the reading asks for nothing more.
#[test]
fn a_table_read_right_stays_as_it_is() {
    let m = module();
    let names = ["sceJumpsByte", "sceJumpsNext", "sceJumpsPlain"];
    let (told, sent) = m.read(&names, true);
    let (own, _) = m.read(&names, false);
    assert_ne!(told[0], own[0]);
    assert_eq!(told[1..], own[1..]);
    assert!(foreign(&told[1]) && !foreign(&told[2]), "{told:?}");
    assert!(sent.contains("togglerule"), "{sent}");
    // Words past a table that lead into a function that is read anyway say nothing of the table.
    let (front, sent) = m.read(&["sceJumpsFront"], true);
    assert!(front[0].contains("0x7000700") && front[0].contains("0x7000711"));
    assert!(!sent.contains("togglerule"), "{sent}");
    let (_, sent) = m.read(&names[1..], true);
    assert!(
        !sent.contains("togglerule") && !sent.contains("override"),
        "{sent}"
    );
}

/// The word before the table is no case of it either, where the index is one less than what was
/// compared.
#[test]
fn a_table_begins_where_it_does() {
    let m = module();
    let c = m.c("sceJumpsStep", true);
    for own in ["0x7000601", "0x7000602", "0x7000603", "0x70006ff"] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c) && c.contains("has 3 cases"), "{c}");
    let own = m.c("sceJumpsStep", false);
    assert!(foreign(&own), "the control: {own}");
}

/// The case in the function's cold part stays the function's, and only the next table's go.
#[test]
fn a_case_in_the_functions_cold_part_stays() {
    let m = module();
    let c = m.c("sceJumpsCold", true);
    for own in [
        "0x7000c00",
        "0x7000c01",
        "0x7000c02",
        "0x7000cc3",
        "0x7000cff",
    ] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c), "{c}");
    let own = m.c("sceJumpsCold", false);
    assert!(foreign(&own), "the control: {own}");
}

/// A function decomp refuses, its table read on to an address the image does not have, is read.
#[test]
fn a_function_refused_for_its_table_is_read() {
    let m = module();
    let c = m.c("sceJumpsNear", true);
    for own in [
        "0x7000900",
        "0x7000901",
        "0x7000902",
        "0x7000903",
        "0x70009ff",
    ] {
        assert!(c.contains(own), "{own}: {c}");
    }
    let own = m.c("sceJumpsNear", false);
    assert!(own.contains("are not mapped"), "the control: {own}");
}

/// A function decomp refuses only after its flow is read: the flow says which jump is why.
#[test]
fn a_function_refused_after_its_flow_is_read() {
    let m = module();
    let own = m.c("sceJumpsChosen", false);
    assert!(own.contains("Backward normalization"), "the control: {own}");
    let c = m.c("sceJumpsChosen", true);
    for own in ["0x7003300", "0x7003301", "0x7003302"] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c) && c.contains("the 3 entries"), "{c}");
    // Read with the one case too many that keeps the last entry.
    let own = m.c("sceJumpsChosenTail", false);
    assert!(own.contains("Backward normalization"), "the control: {own}");
    let c = m.c("sceJumpsChosenTail", true);
    let r = returns(&c);
    let at = |v| r.get(&Some(v)).or_else(|| r.get(&None)).copied();
    assert_eq!(
        [Some("0x7003d00"), Some("0x7003d01"), Some("0x7003d00")],
        [at(0), at(1), at(2)],
        "{c}"
    );
    assert!(
        c.contains("cases from 3 to 3 are none of the table's"),
        "{c}"
    );
}

/// With nothing that says where the table ends, the entries before the first that leaves the
/// function are shown and the C says that is all they are; with no table read, none is.
#[test]
fn a_table_whose_end_is_not_known_says_so_and_shows_no_other_functions_code() {
    let m = module();
    let c = m.c("sceJumpsOpen", true);
    assert!(c.contains("ends is not known: the 3 entries"), "{c}");
    for own in ["0x7000d00", "0x7000d01", "0x7000d02"] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c), "{c}");
    let c = m.c("sceJumpsHidden", true);
    assert!(
        c.contains("leads is not known: decomp took for its cases what is not"),
        "{c}"
    );
    assert!(!foreign(&c) && !c.contains("0x7000e00"), "{c}");
    // What the call no longer leads to is the function's own.
    assert!(
        c.contains("does not show") && c.contains("instructions of the function itself"),
        "{c}"
    );
    for name in ["sceJumpsOpen", "sceJumpsHidden"] {
        let c = m.c(name, false);
        assert!(foreign(&c) && !c.contains("not known"), "{name}: {c}");
    }
}

/// A tail call through a table of functions is a call, none of them read into the C.
#[test]
fn a_table_of_functions_is_called_through() {
    let m = module();
    let c = m.c("sceJumpsCalls", true);
    assert!(!c.contains("0x7000f0a") && !c.contains("0x7000f0b"), "{c}");
    assert!(c.contains("0x7000fff") && !c.contains("switch"), "{c}");
    let own = m.c("sceJumpsCalls", false);
    assert!(own.contains("0x7000f0a") || foreign(&own), "{own}");
}

/// A tail call through a field of a table's records, which is read as no table: a call too, and the
/// C says that where it leads is not known.
#[test]
fn a_jump_through_a_record_shows_no_other_function() {
    let m = module();
    let c = m.c("sceJumpsRecords", true);
    assert!(!c.contains("0x7000f0a") && !c.contains("0x7000f0b"), "{c}");
    assert!(
        c.contains("leads is not known") && c.contains("0x7000ffe"),
        "{c}"
    );
    let own = m.c("sceJumpsRecords", false);
    assert!(own.contains("0x7000f0a"), "the control: {own}");
}

/// A callee whose parameters decomp recovers from its code is read with its table's end too, and
/// what is read after it in the same process is what a process of its own reads.
#[test]
fn a_callee_is_read_with_its_tables_end() {
    let m = module();
    let names = ["sceJumpsOther", "sceJumpsOpen", "sceJumpsByte"];
    let (all, sent) = m.read(&names, true);
    let told = sent.find("override jumptable").expect(&sent);
    let caller = sent.rfind("\nlo fu sceJumpsOther").expect(&sent);
    assert!(
        told < caller,
        "the callee is told before its caller is read over it"
    );
    // decomp keeps what it was told, and refuses it a second time.
    assert!(sent.contains("existing jumptable"), "{sent}");
    for (name, c) in names.iter().zip(&all) {
        assert_eq!(&m.c(name, true), c, "{name}");
    }
}

/// Every command that tells decomp of a jump is one line of one form, of addresses alone.
#[test]
fn a_jump_is_told_in_one_line_of_addresses() {
    let m = module();
    let (_, sent) = m.read(&["sceJumpsOpen", "sceJumpsHidden", "sceJumpsCalls"], true);
    let address = |w: &str| {
        w.strip_prefix("r0x")
            .is_some_and(|h| u64::from_str_radix(h, 16).is_ok())
    };
    let mut told = 0;
    for l in sent
        .lines()
        .filter(|l| l.contains("override ") && !l.starts_with("#>"))
    {
        let w: Vec<&str> = l.split(' ').collect();
        assert!(
            match w[..] {
                ["override", "flow", at, "callreturn"] => address(at),
                ["override", "jumptable", at, "table", ref to @ ..] =>
                    address(at) && !to.is_empty() && to.iter().all(|t| address(t)),
                _ => false,
            },
            "{l}"
        );
        told += 1;
    }
    assert!(told >= 3, "{sent}");
}

/// The commands of `sent` that tell decomp of a jump, or turn a rule: none for a function read right.
fn told(sent: &str) -> Vec<&str> {
    let tells = |l: &&str| l.contains("togglerule") || l.contains("override ");
    let commands = sent.lines().filter(|l| !l.starts_with("#>"));
    commands.filter(tells).collect()
}

/// A reading with nothing wrong in it is not touched, whatever its instructions say of the table: a
/// mask that leaves more values than the table has entries, a case in a part of its own that nothing
/// else leads to, with a compare or without one, an entry that is another table's of the function.
/// The control: decomp's own C, and that a function read wrong is told something.
#[test]
fn a_function_with_nothing_wrong_in_its_reading_is_sent_nothing() {
    let m = module();
    for (name, own) in [
        ("sceJumpsMask", ["0x7001000", "0x7001003"]),
        ("sceJumpsSpill", ["0x70016cc", "0x7001602"]),
        ("sceJumpsFirst", ["0x70017cc", "0x7001701"]),
        ("sceJumpsWords", ["0x7002300", "0x7002302"]),
        ("sceJumpsLower", ["0x7001300", "0x7001303"]),
        ("sceJumpsSingle", ["0x7002b00", "0x7000f0b"]),
        ("sceJumpsRuns", ["0x7002e00", "0x7002eff"]),
        ("sceJumpsApart", ["0x7003100", "0x70030ee"]),
    ] {
        let (c, sent) = m.read(&[name], true);
        assert_eq!(m.c(name, false), c[0], "{name}");
        assert!(own.iter().all(|own| c[0].contains(own)), "{name}: {}", c[0]);
        assert!(told(&sent).is_empty(), "{name}: {sent}");
    }
    let (_, sent) = m.read(&["sceJumpsMasked"], true);
    assert!(!told(&sent).is_empty(), "the control: {sent}");
}

/// What a mask or a shift leaves of the index is the most it can be: a table of fewer entries is
/// shown to the last that leads into the function, and the C says that its end is not known; one
/// whose entries all fit is said to be no longer than that, and maybe shorter.
#[test]
fn a_mask_or_a_shift_is_no_end_of_a_table() {
    let m = module();
    for (name, own, said) in [
        (
            "sceJumpsMasked",
            ["0x7001100", "0x7001101", "0x7001102", "0x7001103"],
            "ends is not known: the 4 entries",
        ),
        (
            "sceJumpsShift",
            ["0x7001400", "0x7001401", "0x7001402", "0x7001403"],
            "its table may be shorter",
        ),
        (
            "sceJumpsHoist",
            ["0x7002400", "0x7002401", "0x7002402", "0x7002403"],
            "its table may be shorter",
        ),
    ] {
        let c = m.c(name, true);
        assert!(own.iter().all(|own| c.contains(own)), "{name}: {c}");
        assert!(!foreign(&c) && c.contains(said), "{name}: {c}");
        assert!(foreign(&m.c(name, false)), "the control: {name}");
    }
}

/// Of a compare and a mask, and of two compares of one register, the lower ends the table, though it
/// is of fewer bits than the index.
#[test]
fn the_lowest_bound_ends_a_table() {
    let m = module();
    for (name, own) in [
        (
            "sceJumpsBoth",
            ["0x7001200", "0x7001201", "0x7001202", "0x70012ff"],
        ),
        (
            "sceJumpsNearer",
            ["0x7001500", "0x7001501", "0x7001502", "0x70015ff"],
        ),
    ] {
        let c = m.c(name, true);
        assert!(own.iter().all(|own| c.contains(own)), "{name}: {c}");
        assert!(!foreign(&c) && c.contains("has 3 cases"), "{name}: {c}");
        assert!(foreign(&m.c(name, false)), "the control: {name}");
    }
}

/// A case in a part of its own that returns, and that nothing but the table leads to, stays where
/// the next table's cases go, whether the table's end is known or not.
#[test]
fn a_case_in_a_part_only_the_table_leads_to_stays() {
    let m = module();
    for (name, own) in [
        ("sceJumpsRare", ["0x7001800", "0x7001802", "0x70018cc"]),
        ("sceJumpsOpenRare", ["0x7001900", "0x7001901", "0x70019cc"]),
    ] {
        let c = m.c(name, true);
        assert!(own.iter().all(|own| c.contains(own)), "{name}: {c}");
        assert!(!foreign(&c), "{name}: {c}");
        assert!(foreign(&m.c(name, false)), "the control: {name}");
    }
}

/// So does one that a jump leads to no table is read for, where its reading enters it at its start.
#[test]
fn a_cold_part_of_a_jump_not_read_stays() {
    let m = module();
    let (c, sent) = m.read(&["sceJumpsCool"], true);
    assert!(c[0].contains("0x7003a02"), "{}", c[0]);
    assert!(!sent.contains("togglerule"), "{sent}");
    let (cool, next) = (m.at("sceJumpsCool"), m.at("sceJumpsGarbled"));
    let (part, _) = m.before(next);
    assert!(cool < part);
    let foreign = |at: u64| m.tables.wrong(cool, &BTreeSet::from([cool, at])).foreign;
    assert_eq!(BTreeSet::new(), foreign(part));
    assert_eq!(BTreeSet::from([part]), foreign(part + 5));
}

/// What only a wrong reading leads to is no part of the function, though nothing else names it and it is
/// entered at its start; so the C does not miss it either.
#[test]
fn what_a_wrong_reading_alone_leads_to_is_not_the_functions() {
    let m = module();
    let (at, to) = (m.at("sceJumpsGarbled"), m.before(m.at("sceJumpsBase")).0);
    let wrong = m.tables.wrong(at, &BTreeSet::from([at, to]));
    assert_eq!(BTreeSet::from([to]), wrong.foreign);
    let c = m.c("sceJumpsGarbled", true);
    assert!(c.contains("0x7003c00") && c.contains("0x7003c01"), "{c}");
    assert!(
        !c.contains("0x7003c0f") && !c.contains("does not show"),
        "{c}"
    );
    assert!(
        m.c("sceJumpsGarbled", false).contains("0x7003c0f"),
        "the control"
    );
}

/// A function nothing names, calls or points at is still another where the table leads into the middle
/// of it: a part of the function's own is entered at its start.
#[test]
fn a_case_in_the_middle_of_a_function_nothing_names_goes() {
    let m = module();
    let c = m.c("sceJumpsSilent", true);
    assert!(c.contains("0x7002700") && c.contains("0x7002701"), "{c}");
    assert!(!foreign(&c) && c.contains("the 2 entries"), "{c}");
    assert!(foreign(&m.c("sceJumpsSilent", false)), "the control");
}

/// The cold part of another function is no part of this one, though nothing names it, nor is a
/// function that only another's branch leads to, or an instruction makes the address of.
#[test]
fn a_case_in_what_leads_to_another_function_goes() {
    let m = module();
    for (name, own, other) in [
        ("sceJumpsChill", ["0x7002900", "0x7002901"], "0x7000cc3"),
        ("sceJumpsPassed", ["0x7002a00", "0x7002a01"], "0x7005e0a"),
        ("sceJumpsPointed", ["0x7002d00", "0x7002d01"], "0x7005e0b"),
    ] {
        let c = m.c(name, true);
        assert!(own.iter().all(|own| c.contains(own)), "{name}: {c}");
        assert!(
            !c.contains(other) && c.contains("the 2 entries"),
            "{name}: {c}"
        );
        let own = m.c(name, false);
        assert!(own.contains(other), "the control: {own}");
    }
}

/// Where one table accounts for all that is wrong, a switch no table is read for stays.
#[test]
fn a_switch_that_is_not_to_blame_stays() {
    let m = module();
    let c = m.c("sceJumpsBesides", true);
    for own in ["0x7002c00", "0x7002c01", "0x7002c02", "0x7002c03"] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(!foreign(&c) && !c.contains("leads is not known"), "{c}");
    assert!(foreign(&m.c("sceJumpsBesides", false)), "the control");
    // Nor where the table leads on to code no function is listed for.
    let c = m.c("sceJumpsWild", true);
    for own in ["0x7003800", "0x7003801", "0x7003802", "0x7003803"] {
        assert!(c.contains(own), "{own}: {c}");
    }
    assert!(
        !c.contains("0x70030ee") && !c.contains("leads is not known"),
        "{c}"
    );
    assert!(
        m.c("sceJumpsWild", false).contains("0x70030ee"),
        "the control"
    );
}

/// Cases in the middle of the function's own instructions are none of its cases.
#[test]
fn a_case_in_the_middle_of_an_instruction_goes() {
    let m = module();
    for (name, own) in [
        (
            "sceJumpsMiddle",
            ["0x7002200", "0x7002201", "0x7002202", "0x7002203"].as_slice(),
        ),
        ("sceJumpsInside", &["0x7002800", "0x7002801"]),
    ] {
        let c = m.c(name, true);
        assert!(own.iter().all(|own| c.contains(own)), "{name}: {c}");
        assert!(
            !c.contains("ad instruction") && c.contains("the 2 entries"),
            "{name}: {c}"
        );
        let own = m.c(name, false);
        assert!(own.contains("ad instruction"), "the control: {own}");
    }
}

/// The rule is off for the function that needs it alone: on again before the next is loaded, also
/// where decomp refuses the function without it too.
#[test]
fn decomps_rule_is_put_back() {
    let m = module();
    let names = [
        "sceJumpsByte",
        "sceJumpsPlain",
        "sceJumpsLost",
        "sceJumpsNext",
    ];
    let (c, sent) = m.read(&names, true);
    assert!(c[2].contains("are not mapped"), "{}", c[2]);
    let (mut off, mut turned) = (false, 0);
    for l in sent.lines().filter(|l| !l.starts_with("#>")) {
        if l.contains("togglerule subzext") {
            turned += usize::from(off != l.ends_with("off"));
            off = l.ends_with("off");
        }
        for right in ["sceJumpsPlain", "sceJumpsNext"] {
            assert!(
                !(off && l.ends_with(right)),
                "{right} read without the rule"
            );
        }
    }
    assert!(!off && turned >= 4 && turned % 2 == 0, "{turned}: {sent}");
    let of = |name: &str| sent.rfind(&format!("lo fu {name}")).expect(name);
    let last = sent.rfind("togglerule subzext off").expect("the rule off");
    assert!(
        of("sceJumpsLost") < last + 200 && last < of("sceJumpsNext"),
        "{sent}"
    );
}

/// decomp keeps a table it was given: where the rule turns out to do as well, and a table was tried
/// after it, the function is read in a new process, which is given none.
#[test]
fn a_table_tried_and_not_taken_is_not_left_in_the_process() {
    let m = module();
    let (c, sent) = m.read(&["sceJumpsDead", "sceJumpsPlain"], true);
    for own in [
        "0x7002000",
        "0x7002001",
        "0x7002002",
        "0x7002003",
        "0x70030ee",
    ] {
        assert!(c[0].contains(own), "{own}: {}", c[0]);
    }
    assert!(!foreign(&c[0]) && !c[0].contains("overridden"), "{}", c[0]);
    // What only the over-read led to is not missed.
    assert!(
        !c[0].contains("0x7002004") && !c[0].contains("does not show"),
        "{}",
        c[0]
    );
    assert!(sent.contains("override jumptable"), "{sent}");
    assert_eq!(m.c("sceJumpsPlain", false), c[1]);
    assert!(foreign(&m.c("sceJumpsDead", false)), "the control");
}

/// Where nothing decomp can be told makes the reading better the first stands, and the C says so.
#[test]
fn a_reading_nothing_makes_better_stands() {
    let m = module();
    let c = m.c("sceJumpsFar", true);
    let (said, rest) = c.split_once('\n').expect(&c);
    assert!(said.contains("left it no better"), "{c}");
    assert_eq!(m.c("sceJumpsFar", false), rest);
    // What was tried once is not tried again.
    let tries = |names: &[&str]| {
        let (_, sent) = m.read(names, true);
        let toggles = sent.lines().filter(|l| l.starts_with("option togglerule"));
        toggles.count()
    };
    let once = tries(&["sceJumpsFar"]);
    assert!(once > 0);
    assert_eq!(once, tries(&["sceJumpsFar", "sceJumpsFar"]));
    assert!(
        rest.contains("0x7003000") && rest.contains("0x70030ee"),
        "{c}"
    );
}

/// Two callees, one tried with a table that was not taken: the caller is read over them in a new
/// process, which is told the other's table and not that one.
#[test]
fn a_callee_is_told_its_table_again_in_a_new_process() {
    let m = module();
    let (_, sent) = m.read(&["sceJumpsCaller"], true);
    let (_, last) = sent.rsplit_once("\nrestore ").expect("a second process");
    assert!(sent.starts_with("restore "), "the first");
    let open = m.at("sceJumpsOpen")..m.at("sceJumpsTwo");
    let mut to = BTreeSet::new();
    for l in last.lines().filter(|l| l.starts_with("override ")) {
        let at = l.split(' ').nth(2).and_then(|w| w.strip_prefix("r0x"));
        let at = u64::from_str_radix(at.expect(l), 16).expect(l);
        to.insert(open.contains(&at));
    }
    assert_eq!(BTreeSet::from([true]), to, "{last}");
}

/// The type a case of another function gave the image's data does not stay in the C.
#[test]
fn what_the_wrong_reading_made_of_the_data_is_forgotten() {
    let m = module();
    let c = m.c("sceJumpsDatum", true);
    assert!(c.contains("0x7002503") && !c.contains("0x7002601"), "{c}");
    assert!(c.contains("Ram0000") && !c.contains("fRam"), "{c}");
    let own = m.c("sceJumpsDatum", false);
    assert!(own.contains("fRam"), "the control: {own}");
}

/// Tables are read for a function read wrong and for no other, once.
#[test]
fn nothing_is_read_of_a_function_read_right() {
    let m = module();
    m.read(&["sceJumpsNext", "sceJumpsPlain", "sceJumpsMask"], true);
    assert_eq!((0, false), m.tables.asked());
    m.read(&["sceJumpsByte"], true);
    let asked = m.tables.asked();
    assert!(asked.0 > 0 && asked.1, "{asked:?}");
    m.read(&["sceJumpsByte"], true);
    assert_eq!(asked, m.tables.asked());
}

/// A branch to itself before an indexed jump, as a console's data decoded as code has, is walked back
/// over in an end.
#[test]
fn a_branch_to_itself_ends_the_walk() {
    let m = module();
    let (tables, at) = (Arc::clone(&m.tables), m.at("sceJumpsSelf"));
    let (say, said) = std::sync::mpsc::channel();
    std::thread::spawn(move || say.send(tables.jumps(at, &BTreeSet::new()).len()));
    let jumps = said.recv_timeout(std::time::Duration::from_secs(60));
    assert_eq!(Ok(1), jumps);
}

/// What says nothing of the index is no end: a signed compare, one of another register, of one
/// written before the branch or after the index was copied from it, of its second byte, or on one of
/// two paths. The controls are the ends of [`each_table_is_read_with_what_ends_it`].
#[test]
fn a_compare_that_does_not_bound_the_index_ends_no_table() {
    let m = module();
    for name in [
        "sceJumpsSigned",
        "sceJumpsAnother",
        "sceJumpsBetween",
        "sceJumpsStale",
        "sceJumpsHigh",
        "sceJumpsPaths",
    ] {
        let jumps = m.tables.jumps(m.at(name), &BTreeSet::new());
        let t = jumps[0].1.as_ref().expect(name);
        assert_eq!((End::Extent, 3), (t.end, t.targets.len()), "{name}: {t:x?}");
    }
}

/// What each table is read as: its end and what says it, and how many entries.
#[test]
fn each_table_is_read_with_what_ends_it() {
    let m = module();
    let one = |name: &str| {
        let jumps = m.tables.jumps(m.at(name), &BTreeSet::new());
        assert_eq!(1, jumps.len(), "{name}: {jumps:x?}");
        jumps[0].1.clone()
    };
    for name in [
        "sceJumpsByte",
        "sceJumpsNext",
        "sceJumpsPlain",
        "sceJumpsCold",
    ] {
        let t = one(name).expect(name);
        assert!(matches!(t.end, End::Compare(_)), "{name}: {t:x?}");
        assert_eq!((4, false), (t.targets.len(), t.calls), "{name}: {t:x?}");
    }
    assert_eq!(
        Some(m.at("sceJumpsNext")),
        one("sceJumpsByte")
            .and_then(|t| t.beyond.first().copied())
            .map(|t| m.tables.holder(t))
    );
    let t = one("sceJumpsOpen").expect("a table");
    assert_eq!((End::Extent, 3), (t.end, t.targets.len()));
    // Two entries, where the function's second table begins.
    let two = m.tables.jumps(m.at("sceJumpsTwo"), &BTreeSet::new());
    let two: Vec<_> = two
        .iter()
        .map(|(_, t)| t.clone().expect("a table"))
        .collect();
    assert_eq!([2, 2], [two[0].targets.len(), two[1].targets.len()]);
    assert_eq!(End::Extent, two[0].end);
    assert_eq!(two[1].at, two[0].at + 8);
    // Also where every entry of the second leads into the function.
    let words = m.tables.jumps(m.at("sceJumpsWords"), &BTreeSet::new());
    let words: Vec<_> = words
        .iter()
        .map(|(_, t)| t.clone().expect("a table"))
        .collect();
    assert_eq!([2, 2], [words[0].targets.len(), words[1].targets.len()]);
    for (name, count) in [("sceJumpsBoth", 3), ("sceJumpsNearer", 3)] {
        let t = one(name).expect(name);
        assert!(matches!(t.end, End::Compare(_)), "{name}: {t:x?}");
        assert_eq!(count, t.targets.len(), "{name}: {t:x?}");
    }
    let hoist = m.tables.jumps(m.at("sceJumpsHoist"), &BTreeSet::new());
    let hoist: Vec<_> = hoist
        .iter()
        .map(|(_, t)| t.as_ref().map(|t| t.targets.len()))
        .collect();
    assert_eq!(vec![Some(4), Some(2), None], hoist);
    assert_eq!(None, one("sceJumpsEither"));
    assert_eq!(None, one("sceJumpsBase"));
    // A compare of a byte says nothing of the rest of the register.
    let t = one("sceJumpsWidth").expect("a table");
    assert_eq!((End::Extent, 3), (t.end, t.targets.len()));
    // Nor one of a table longer than decomp reads one.
    let t = one("sceJumpsLong").expect("a table");
    assert_eq!((End::Extent, 1024), (t.end, t.targets.len()));
    for name in ["sceJumpsLower", "sceJumpsShift"] {
        let t = one(name).expect(name);
        assert!(matches!(t.end, End::Mask(_)), "{name}: {t:x?}");
        assert_eq!(4, t.targets.len(), "{name}: {t:x?}");
    }
    assert_eq!(None, one("sceJumpsHidden"));
    let t = one("sceJumpsCalls").expect("a table");
    assert_eq!((2, true), (t.targets.len(), t.calls), "{t:x?}");
}

/// A function whose last call does not return runs on into the next, but no farther than one is aligned.
#[test]
fn a_function_runs_on_into_the_next_alone() {
    let m = module();
    let next = m.at("sceJumpsSingle");
    let (apart, last) = m.before(next);
    assert!(next - last > 16);
    let wrong = m.tables.wrong(apart, &BTreeSet::from([apart, next]));
    assert_eq!(BTreeSet::from([next]), wrong.foreign);
    let runs = m.at("sceJumpsRuns");
    let after = m.tables.holder(m.at("sceJumpsFar") - 0x10);
    assert!(
        after > runs
            && m.tables
                .wrong(runs, &BTreeSet::from([runs, after]))
                .is_empty()
    );
}

fn shown(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text() + "\n").collect()
}

/// The instructions of `lines`, each at its address.
fn instructions(lines: &[Line]) -> Vec<u64> {
    lines.iter().filter_map(|l| l.address).collect()
}

/// The notes of `lines` that speak of a jump or of where the listing ends.
fn said(lines: &[Line]) -> Vec<&str> {
    lines
        .iter()
        .flat_map(|l| &l.notes)
        .map(String::as_str)
        .filter(|n| {
            n.contains("jump")
                || n.contains("words")
                || n.contains("cases")
                || n.contains("the listing stops")
        })
        .collect()
}

/// atl-107.86: the cases of a table lie past what the function's branches lead to, and the listing has
/// them, and what a case jumps on to; it is then the listing `.eh_frame`'s bounds give, in which a source
/// is read. The control: without the tables it ends before the first case.
#[test]
fn a_listing_has_the_cases_its_table_leads_to() {
    let m = module();
    let lines = m.listing("sceJumpsEarly", Some(&m.tables));
    let (text, alone) = (shown(&lines), m.listing("sceJumpsEarly", None));
    for own in ["0x7003500", "0x7003501", "0x7003502", "0x70035ff"] {
        assert!(text.contains(own), "{own}: {text}");
    }
    assert!(
        text.contains("add    eax, 0x10") && said(&lines).is_empty(),
        "{text}"
    );
    assert!(!foreign(&text), "{text}");
    let (start, end) = (m.at("sceJumpsEarly"), m.end("sceJumpsEarly"));
    let range = Decoded::range(&m.image, start, end).unwrap();
    assert!(instructions(&lines).iter().all(|a| range.starts(*a)));
    assert_eq!(
        range.bounds().unwrap().1,
        *instructions(&lines).last().unwrap()
    );
    let alone = shown(&alone);
    assert!(alone.contains("0x70035ff"), "{alone}");
    assert!(!alone.contains("0x7003500"), "the control: {alone}");
}

/// A table no compare ends: its cases are listed, the listing says how many words were read, and nothing
/// of the function the words after them lead to. The control: those words do lead there.
#[test]
fn a_listing_reads_a_table_of_no_known_end_no_farther() {
    let m = module();
    let lines = m.listing("sceJumpsOpen", Some(&m.tables));
    let text = shown(&lines);
    assert!(
        text.contains("0x7000d00") && text.contains("0x7000d02"),
        "{text}"
    );
    assert!(!foreign(&text), "{text}");
    let [note] = said(&lines)[..] else {
        panic!("{text}")
    };
    assert!(
        note.contains("the end of the jump's table is not known: 3 of its words"),
        "{note}"
    );
    assert!(said(&m.listing("sceJumpsOpen", None)).is_empty());
    let jumps = m.tables.jumps(m.at("sceJumpsOpen"), &BTreeSet::new());
    let beyond = &jumps[0].1.as_ref().expect("a table").beyond;
    let (next, end) = (m.at("sceJumpsNext"), m.end("sceJumpsNext"));
    assert!(
        beyond.iter().any(|t| (next..end).contains(t)),
        "the control"
    );
}

/// Where no table is read the listing ends as its branches do, and says so at the jump. The controls:
/// a table that is read, and a call through a table of functions, say nothing.
#[test]
fn a_listing_says_which_jump_is_not_read() {
    let m = module();
    let lines = m.listing("sceJumpsHidden", Some(&m.tables));
    let alone = m.listing("sceJumpsHidden", None);
    assert_eq!(instructions(&alone), instructions(&lines));
    let [note, last] = said(&lines)[..] else {
        panic!("{}", shown(&lines))
    };
    assert_eq!("where this jump leads is not read", note);
    let end = m.end("sceJumpsHidden");
    assert!(
        last.contains(&format!("the function at {end:#x}")),
        "{last}"
    );
    let jump = lines.iter().find(|l| !l.notes.is_empty()).unwrap();
    assert!(jump.text().contains("jmp    rax"), "{}", jump.text());
    // As a range of its bounds too, which holds all of it, so nothing more is said.
    let naming = Naming {
        tables: Some(&m.tables),
        ..Default::default()
    };
    let start = m.at("sceJumpsHidden");
    let range = listing::list_range(&m.image, start, end, &naming).unwrap();
    assert_eq!(vec![note], said(&range));
    for name in ["sceJumpsEarly", "sceJumpsCalls"] {
        assert!(said(&m.listing(name, Some(&m.tables))).is_empty(), "{name}");
    }
    let of = |name| m.tables.listed(m.at(name));
    assert_eq!(Listed::default(), of("sceJumpsCalls"), "no case of it");
    assert!(of("sceJumpsEarly").cases, "the control");
    let calls = |tables| instructions(&m.listing("sceJumpsCalls", tables));
    assert_eq!(calls(None), calls(Some(&m.tables)));
}

/// Where the image does not say where the function ends, nothing is listed past its branches, and the
/// listing says so. The control: the same tables with the function's end.
#[test]
fn a_function_of_no_known_end_gains_no_code() {
    let m = module();
    let blind = Tables::new(Arc::clone(&m.image), &[]);
    let lines = m.listing("sceJumpsEarly", Some(&blind));
    let alone = instructions(&m.listing("sceJumpsEarly", None));
    assert_eq!(alone, instructions(&lines));
    let [note] = said(&lines)[..] else {
        panic!("{}", shown(&lines))
    };
    assert!(
        note.contains("does not say where the function ends"),
        "{note}"
    );
    // The extent it would be read in can be most of the image, so nothing is.
    assert_eq!((0, false), blind.asked());
    let known = instructions(&m.listing("sceJumpsEarly", Some(&m.tables)));
    assert!(known.len() > alone.len(), "the control");
}

/// A listing holds 4000 instructions, and one a table leads past them says where it is cut.
#[test]
fn a_listing_cut_short_says_where() {
    let m = module();
    let lines = m.listing("sceJumpsVast", Some(&m.tables));
    let listed = instructions(&lines);
    assert_eq!(4000, listed.len());
    let end = m.end("sceJumpsVast");
    let note = lines.last().unwrap().text();
    assert!(
        note.contains("the listing stops at")
            && note.contains(&format!("the function at {end:#x}")),
        "{note}"
    );
    assert!(said(&m.listing("sceJumpsEarly", Some(&m.tables))).is_empty());
}

/// Every function of the module keeps the listing its branches give it, and gains only its own code; a
/// jump into what it gains names it by its label. The control: some do gain.
#[test]
fn a_listing_only_gains_and_only_its_own_code() {
    let m = module();
    let mut gained = BTreeSet::new();
    for name in JUMPS_EXPORTS {
        let (alone, lines) = (m.listing(name, None), m.listing(name, Some(&m.tables)));
        let text = |l: &Line| Some((l.address?, listed_text(l)));
        let (before, after): (Vec<_>, Vec<_>) = (
            alone.iter().filter_map(text).collect(),
            lines.iter().filter_map(text).collect(),
        );
        let kept = after[..before.len()].iter().map(|(at, text)| {
            let label = text.split_once(".L").map(|(_, to)| to);
            let to = label.and_then(|to| u64::from_str_radix(to, 16).ok());
            let gained = to.is_some_and(|to| before.iter().all(|(at, _)| *at != to));
            let text = text.replace(".L", if gained { "0x" } else { ".L" });
            (*at, text)
        });
        assert_eq!(before, kept.collect::<Vec<_>>(), "{name}");
        let last = after.last().expect(name).0;
        if after.len() > before.len() {
            assert!(last < m.end(name), "{name}");
            gained.insert(*name);
        }
    }
    for name in [
        "sceJumpsEarly",
        "sceJumpsOpen",
        "sceJumpsMask",
        "sceJumpsVast",
    ] {
        assert!(gained.contains(name), "{name}: {gained:?}");
    }
    assert!(!gained.contains("sceJumpsPlain"), "{gained:?}");
}

/// The bytes of a table that lies among a function's instructions, its words and no more: the jump goes
/// through the address the `lea` before it loads.
fn table_in(m: &Module, name: &str) -> (u64, u64) {
    let jumps = m.tables.jumps(m.at(name), &BTreeSet::new());
    let table = jumps[0].1.as_ref().expect(name);
    (table.at, table.at + 4 * table.targets.len() as u64)
}

/// The instructions of `lines` that have a byte in `[from, to)`.
fn among(m: &Module, lines: &[Line], (from, to): (u64, u64)) -> usize {
    let holds = |at: &u64| {
        let bytes = listing::range_bytes(&m.image, *at, *at + 15).unwrap();
        let one = iced_x86::Decoder::with_ip(64, &bytes, *at, 0).decode();
        *at < to && one.next_ip() > from
    };
    instructions(lines).iter().filter(|a| holds(a)).count()
}

/// atl-107.86: a table can lie among the function's own instructions. None of its bytes is listed, as an
/// export's code or as a range, whole or a few instructions; one line says what lies there, and the code
/// behind it is listed. The control: the bytes do decode, and are listed where no table is known.
#[test]
fn a_table_among_the_code_is_not_listed_as_code() {
    let m = module();
    for (name, entries, behind) in [
        ("sceJumpsWithin", 3, "0x7003c10"),
        ("sceJumpsWithout", 2, "0x7003d10"),
    ] {
        let (start, end) = (m.at(name), m.end(name));
        let table = table_in(&m, name);
        assert!(start < table.0 && table.1 < end, "{name}: among its code");
        let naming = |tables| Naming {
            tables,
            ..Default::default()
        };
        let all = |tables| {
            let naming = naming(tables);
            [
                listing::list_export(&m.image, &nid(name), &naming),
                listing::list_range(&m.image, start, end, &naming),
                listing::list_range_prefix(&m.image, start, end, &naming, 100),
                // From the last instruction before the table on.
                listing::list_range_prefix(&m.image, table.0 - 1, end, &naming, 100),
            ]
        };
        for lines in all(Some(&*m.tables)) {
            let lines = lines.expect(name);
            let text = shown(&lines);
            // The word after a table of no known end is none of the code either.
            let word = 4 * u64::from(name == "sceJumpsWithout");
            let data = (table.0, table.1 + word);
            assert_eq!(0, among(&m, &lines, data), "{name}: {text}");
            assert!(text.contains(behind), "{name}: {text}");
            let says =
                |l: &&Line| l.address.is_none() && l.text().contains("a jump table, no code");
            let [line] = lines.iter().filter(says).collect::<Vec<_>>()[..] else {
                panic!("{name}: {text}")
            };
            let line = line.text();
            assert!(line.contains(&format!("{:#x}", table.0)), "{line}");
            assert!(line.contains(&format!("{entries} ")), "{line}");
            assert_eq!(name == "sceJumpsWithout", line.contains("is not known"));
        }
        let blind = listing::list_range_prefix(&m.image, table.0, end, &naming(None), 100);
        assert!(among(&m, &blind.unwrap(), table) > 0, "the control: {name}");
    }
}

/// So too a table behind the end of its function, in no function: the code of a range that runs on into
/// it leaves it out. The control: the same range without the tables.
#[test]
fn a_table_behind_its_function_is_not_listed_as_code() {
    let m = module();
    let (from, table) = (m.at("sceJumpsAfter"), table_in(&m, "sceJumpsAfter"));
    assert!(table.0 >= m.end("sceJumpsAfter"), "behind its end");
    let list = |tables| {
        let naming = Naming {
            tables,
            ..Default::default()
        };
        listing::list_range_prefix(&m.image, from, table.1, &naming, 100).unwrap()
    };
    let lines = list(Some(&*m.tables));
    assert_eq!(0, among(&m, &lines, table), "{}", shown(&lines));
    assert!(shown(&lines).contains("0x7003e01"), "{}", shown(&lines));
    assert!(lines.last().unwrap().text().contains(listing::NO_CODE));
    assert!(among(&m, &list(None), table) > 0, "the control");
    let code = |count| Decoded::code(&m.tables, table.0, table.1, count).unwrap();
    assert!(!code(Some(1)).starts(table.0) && !code(None).starts(table.0));
}

/// The note at a jump counts the words that lead into the function listed, and apart from them those
/// that lead elsewhere, a cold part here. The control: a table that leads nowhere else.
#[test]
fn a_note_counts_the_cases_of_the_function_alone() {
    let m = module();
    let elsewhere = "1 of the table's words lead to code outside the function's extent";
    let noted = |name| {
        let lines = m.listing(name, Some(&m.tables));
        said(&lines).concat()
    };
    let rare = noted("sceJumpsOpenRare");
    assert!(rare.contains(elsewhere), "{rare}");
    let (own, all) = own_and_all(&m, "sceJumpsOpenRare");
    assert_eq!(all, own + 1);
    let count = format!("{own} of its words lead into");
    assert!(rare.contains(&count), "{rare}");
    let known = noted("sceJumpsCold");
    assert!(known.contains(elsewhere), "{known}");
    assert!(!known.contains("is not known"), "{known}");
    let open = noted("sceJumpsOpen");
    assert!(
        !open.contains("outside the function"),
        "the control: {open}"
    );
}

/// Where one entry of `.eh_frame` covers more than one function, a listing still ends at the next one's
/// start; and of two entries with one start the nearer end counts. The control: the function alone.
#[test]
fn a_listing_ends_at_the_next_function_and_at_the_nearest_end() {
    let m = module();
    let (at, next) = (m.at("sceJumpsEarly"), m.at("sceJumpsVast"));
    let (end, far) = (m.end("sceJumpsEarly"), m.end("sceJumpsVast"));
    let list = |functions: &[(u64, u64)]| {
        let tables = Tables::new(Arc::clone(&m.image), functions);
        let lines = m.listing("sceJumpsEarly", Some(&tables));
        *instructions(&lines).last().unwrap()
    };
    let last = list(&[(at, end)]);
    assert!(at < last && last < end);
    let covering = list(&[(at, far)]);
    assert!(last <= covering && covering < next, "{covering:#x}");
    // The last case alone lies past this end.
    let near = m.listing("sceJumpsEarly", Some(&m.tables));
    let cut = instructions(&near)[instructions(&near).len() - 2];
    for both in [[(at, end), (at, cut)], [(at, cut), (at, end)]] {
        assert!(list(&both) < cut, "{both:x?}");
    }
}

/// A jump through a pointer loaded from memory goes through no table and gets no note, whether the
/// function's end is known or not. The control: a jump of which nothing is known gets one in both.
#[test]
fn a_jump_through_a_pointer_gets_no_note() {
    let m = module();
    let blind = Tables::new(Arc::clone(&m.image), &[]);
    let at = |name| {
        let jumps = m.tables.jumps(m.at(name), &BTreeSet::new());
        jumps.iter().find(|(_, t)| t.is_none()).expect(name).0
    };
    let has = |name, tables: &Tables| tables.listed(m.at(name)).said.contains_key(&at(name));
    for tables in [&*m.tables, &blind] {
        assert!(!has("sceJumpsHoist", tables));
        assert!(!has("sceJumpsLoaded", tables));
        assert!(has("sceJumpsHidden", tables), "the control");
    }
}

/// atl-59.15 with atl-107.86: a call in a case only a table leads to is the function's own, so it is the
/// one named before a callee's that lies lower. The control: without the tables it is not.
#[test]
fn a_register_passed_along_in_a_case_is_the_functions_own() {
    let m = module();
    let name = "sceJumpsEarly";
    let case = *instructions(&m.listing(name, Some(&m.tables)))
        .last()
        .unwrap();
    let callee = m.at("sceJumpsByte");
    assert!(callee < case);
    let edge = |at: u64| {
        json!({"position": 0, "callee_position": 0, "at": format!("{at:#x}"),
               "to": "import", "nid": nid("sceJumpsImported"), "moved": false})
    };
    let measured = json!({"functions": {nid(name): {
        "address": format!("{:#x}", m.at(name)),
        "arity": {"floor": {"value": 0}, "ceiling": {"value": 1}},
        "flows": {"edges": [edge(callee), edge(case)]}}}});
    let first = |tables| {
        let naming = Naming {
            tables,
            ..Default::default()
        };
        listing::passed_along(&m.image, &measured, &nid(name), &naming, 0)[0].at
    };
    assert_eq!(case, first(Some(&*m.tables)));
    assert_eq!(callee, first(None), "the control");
}

/// How many words of the table of `name` lead into the function, and how many it has.
fn own_and_all(m: &Module, name: &str) -> (usize, usize) {
    let (start, end) = (m.at(name), m.end(name));
    // Asked for all the code it reads, its cold parts with it.
    let far = BTreeSet::from([start, m.at("sceJumpsNext")]);
    let jumps = m.tables.jumps(start, &far);
    let targets = &jumps[0].1.as_ref().expect(name).targets;
    let own = targets.iter().filter(|t| (start..end).contains(t)).count();
    (own, targets.len())
}

/// The instruction of a line, without its notes.
fn listed_text(l: &Line) -> String {
    let spans = &l.spans[..l.note_at.unwrap_or(l.spans.len())];
    spans.iter().map(|s| s.text.as_str()).collect()
}
