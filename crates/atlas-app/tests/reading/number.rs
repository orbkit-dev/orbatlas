//! What the instruction that a value cites does with a number (atl-107.93), over numbers.c: each
//! form that shows one beside a shape that does not.
use super::*;
use serde_json::json;
use std::sync::Arc;

struct Numbers {
    image: Arc<Image>,
    evidence: Evidence,
    _dir: atlas_testkit::temp::TempDir,
}

fn numbers() -> Numbers {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let built = atlas_testkit::sce::build_numbers(&dir).unwrap();
    let elf = atlas_image::sce::unwrap_self(std::fs::read(built).unwrap()).unwrap();
    let image = Arc::new(Image::read(elf.clone()).unwrap());
    Numbers {
        evidence: Evidence::read(&elf, &image).unwrap(),
        image,
        _dir: dir,
    }
}

const SET: &str = "SceNumber";
const ENUM: Base = Base {
    bits: 32,
    flags: false,
};
const NONE: [i64; 0] = [];

/// `function` takes `types`, and returns `returns`.
fn uses_of(function: &str, types: &[&str], returns: &str) -> Vec<Use> {
    let params: Vec<_> = types.iter().map(|ty| json!({"type": ty})).collect();
    let doc = json!({
        "library": "libSceNumbers",
        "functions": [{"function": function, "params": params, "returns": returns}],
        "constants": [{"set": SET, "kind": "enum", "base": "int32_t", "values": []}],
        "structures": [{"structure": "SceNumberData", "size": 0x40, "fields": [
            {"offset": 0x38, "name": "mode", "type": SET}]}],
    });
    uses(doc.as_object().unwrap(), &Value::Null, SET, &[], |_| true)
}

/// The first argument of `function` is of the set.
fn first(function: &str) -> Vec<Use> {
    uses_of(function, &[SET], "int32_t")
}

impl Numbers {
    /// The instructions that print as `text`, in the order of the code.
    fn all(&self, text: &str) -> Vec<u64> {
        self.printed(|printed| printed == text)
    }

    fn printed(&self, is: impl Fn(&str) -> bool) -> Vec<u64> {
        let naming = atlas_decomp::listing::Naming::default();
        let mut out = Vec::new();
        for (start, end) in &self.evidence.functions {
            for at in *start..*end {
                let Some(code) = self.evidence.listed(&self.image, at).unwrap() else {
                    continue;
                };
                let printed = code.text(&self.image, &naming, at);
                if printed.is_some_and(|p| is(&crate::reading::normalize_instruction(&p))) {
                    out.push(at);
                }
            }
        }
        out
    }

    fn at(&self, text: &str) -> u64 {
        let all = self.all(text);
        assert_eq!(all.len(), 1, "{text}: {all:x?}");
        all[0]
    }

    /// The one instruction that begins with `text`.
    fn starting(&self, text: &str) -> u64 {
        let all = self.printed(|printed| printed.starts_with(text));
        assert_eq!(all.len(), 1, "{text}: {all:x?}");
        all[0]
    }

    fn of(&self, at: u64, uses: &[Use], value: i64) -> Answer {
        self.read(at, uses, ENUM).of(value, None)
    }

    /// Of 0 to `to`, those that the instruction at `at` shows.
    fn shown(&self, at: u64, uses: &[Use], to: i64) -> Vec<i64> {
        self.shown_of(at, uses, to, ENUM, None)
    }

    fn read(&self, at: u64, uses: &[Use], base: Base) -> Read {
        read(&self.image, &self.evidence, at, uses, base, Ok(None))
    }

    /// The same for a set of `base`, where `quoted` is cited.
    fn shown_of(
        &self,
        at: u64,
        uses: &[Use],
        to: i64,
        base: Base,
        quoted: Option<&str>,
    ) -> Vec<i64> {
        let read = self.read(at, uses, base);
        let mut all = -2..=to;
        let shows = |v: &i64| read.of(*v, quoted) == Answer::Shown;
        all.by_ref().filter(shows).collect()
    }
}

/// The words of a citation that shows nothing.
fn why(answer: Answer) -> String {
    match answer {
        Answer::Not(why) | Answer::Part(why) => why,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_compare_shows_the_number_that_it_asks_to_be_equal() {
    let n = numbers();
    let uses = first("sceNumbersCompares");
    for (text, shown) in [
        ("cmp r15d, 0xff", vec![0xff]),
        ("test r15d, r15d", vec![0]),
        ("cmp r15d, 0xfffffffe", vec![-2]),
        ("cmp dil, 0x21", vec![0x21]),
        ("cmp r15d, 6", vec![6]),
        ("cmp r15d, 1", vec![0]),
        ("cmp eax, 0x10", vec![0x13]),
        ("sub r15d, 0x30", vec![0x30]),
        ("dec r15d", vec![0x31]),
    ] {
        assert_eq!(n.shown(n.at(text), &uses, 0x200), shown, "{text}");
    }
    let other = n.of(n.at("cmp r15d, 0xff"), &uses, 7);
    assert_eq!(other, Answer::Mismatch("it compares with 0xff".into()));
    // The same number, whichever way it is written.
    let at = n.at("cmp r15d, 0xfffffffe");
    assert_eq!(n.of(at, &uses, 0xffff_fffe), Answer::Shown);
}

#[test]
fn a_range_shows_no_number() {
    let n = numbers();
    let uses = uses_of(
        "sceNumbersCompares",
        &["int32_t", "int32_t", "const SceNumberData *"],
        "int32_t",
    );
    let range = n.at("cmp dword ptr [rdx+0x38], 2");
    for value in 0..3 {
        let why = why(n.of(range, &uses, value));
        assert!(why.contains("a range names no single number"), "{why}");
    }
    assert_eq!(n.shown(n.at("cmp dword ptr [rdx+0x38], 1"), &uses, 9), [1]);
    // The field beside it.
    let beside = why(n.of(n.at("cmp dword ptr [rdx+0x3c], 1"), &uses, 1));
    assert!(beside.contains("+0x3c of integer argument 2"), "{beside}");
    let first = first("sceNumbersCompares");
    assert_eq!(n.shown(n.at("cmp eax, 1"), &first, 9), NONE);
    let unasked = why(n.of(n.at("cmp r15d, 0x44"), &first, 0x44));
    assert!(unasked.contains("nothing that asks"), "{unasked}");
}

#[test]
fn a_compare_of_another_argument_shows_nothing() {
    let n = numbers();
    let at = n.at("cmp esi, 9");
    let other = why(n.of(at, &first("sceNumbersCompares"), 9));
    assert!(other.contains("integer argument 1"), "{other}");
    let second = uses_of("sceNumbersCompares", &["int32_t", SET], "int32_t");
    assert_eq!(n.shown(at, &second, 20), [9]);
    // What is returned is not what is compared.
    let returned = uses_of("sceNumbersCompares", &[], SET);
    why(n.of(at, &returned, 9));
    // Where no use of the set is known, the number alone is held to.
    assert!(matches!(n.of(at, &[], 9), Answer::Unfollowed(_)));
    assert!(matches!(n.of(at, &[], 8), Answer::Mismatch(_)));
}

#[test]
fn a_test_shows_exactly_its_bits() {
    let n = numbers();
    let uses = first("sceNumbersBits");
    for (text, shown) in [
        ("test edi, 0x100", vec![0x100]),
        ("test dil, dil", vec![]),
        ("bt edi, 9", vec![0x200]),
        ("and edi, 0x800", vec![0x10000]),
        ("and eax, 1", vec![1]),
        ("test edi, 0xfffefffe", vec![]),
    ] {
        assert_eq!(n.shown(n.at(text), &uses, 0x10001), shown, "{text}");
    }
    // A jump for a negative number names one of flags alone.
    let flags = Base {
        flags: true,
        ..ENUM
    };
    let sign = n.at("test dil, dil");
    assert_eq!(n.shown_of(sign, &uses, 0x200, flags, None), [0x80]);
    let negative = why(n.of(sign, &uses, 0x80));
    assert!(
        negative.contains("whether the value is negative"),
        "{negative}"
    );
    let any = why(n.of(n.at("test edi, 0xfffefffe"), &uses, 0x10000));
    assert!(any.contains("any bit but those of 0x10001"), "{any}");
}

/// `bt` takes the number modulo the bits of its mask, so only a number below them is shown.
#[test]
fn a_bit_of_a_constant_mask_shows_its_place() {
    let n = numbers();
    let uses = first("sceNumbersMember");
    for text in ["bt eax, edi", "mov eax, 0x10005"] {
        let at = n.at(text);
        assert_eq!(n.shown(at, &uses, 0x80), [0, 2, 0x10], "{text}");
        for value in [1, 0xf] {
            let Answer::Mismatch(why) = n.of(at, &uses, value) else {
                panic!("{text} {value}");
            };
            assert!(
                why.contains("is clear") || why.contains("it makes"),
                "{why}"
            );
        }
    }
    assert_eq!(n.shown(n.at("bt eax, ecx"), &uses, 0x80), NONE);
    assert_eq!(n.shown(n.at("bt ecx, esi"), &uses, 0x80), NONE);
}

#[test]
fn bits_of_the_argument_that_every_way_brings_are_the_argument() {
    let n = numbers();
    let uses = first("sceNumbersTwoWays");
    let shown = n.shown(n.at("bt rax, rdi"), &uses, 0x100);
    assert_eq!(shown, [0, 1, 2, 3, 4, 10, 14]);
    // One way alone has this number.
    assert_eq!(n.shown(n.at("cmp edi, 0x85"), &uses, 0x100), NONE);
}

#[test]
fn one_way_that_brings_the_argument_is_enough() {
    let n = numbers();
    let uses = first("sceNumbersOtherWays");
    for (text, number) in [("cmp ebx, 0xb1", 0xb1), ("cmp r14d, 0xb2", 0xb2)] {
        assert_eq!(n.shown(n.at(text), &uses, 0x100), [number], "{text}");
    }
    // Here it is the first argument or the second.
    let either = n.of(n.at("cmp r15d, 0xb3"), &uses, 0xb3);
    assert!(matches!(either, Answer::Unfollowed(_)), "{either:?}");
    // For a set that is returned, a compare shows nothing, whatever it asks about.
    let returned = uses_of("sceNumbersOtherWays", &[], SET);
    let compared = why(n.of(n.at("cmp r15d, 0xb3"), &returned, 0xb3));
    assert!(compared.contains("what the function returns"), "{compared}");
}

#[test]
fn a_switch_shows_the_numbers_that_have_a_case() {
    let n = numbers();
    let uses = first("sceNumbersSwitch");
    let two = |text: &str| -> [u64; 2] {
        let all = n.all(text);
        let count = format!("{text}: {all:x?}");
        all.try_into().expect(&count)
    };
    let [load, in_code] = two("movsxd rax, [rcx+rax*4]");
    let [jump, jump_in_code] = two("jmp rax");
    for at in [load, jump] {
        assert_eq!(n.shown(at, &uses, 9), [0, 1, 3, 4], "{at:#x}");
    }
    let uses = first("sceNumbersSwitchInCode");
    for at in [in_code, jump_in_code] {
        assert_eq!(n.shown(at, &uses, 9), [0, 1, 2], "{at:#x}");
    }
    // The range before it shows none.
    assert_eq!(
        n.shown(n.at("cmp edi, 4"), &first("sceNumbersSwitch"), 9),
        NONE
    );
}

#[test]
fn a_table_shows_its_indices_and_its_rows() {
    let n = numbers();
    let uses = first("sceNumbersIndex");
    // The bound before it shows no number, neither the least nor the greatest.
    assert_eq!(n.shown(n.at("cmp edi, 3"), &uses, 0x30), NONE);
    assert_eq!(n.shown(n.at("mov eax, [rcx+r8*4]"), &uses, 0x30), [0, 1, 2]);
    // The rows within the bound are returned, and the one after them is not.
    let returned = uses_of("sceNumbersReturnsFromTable", &[], SET);
    let at = n.at("mov ebx, [rcx+rax*4]");
    assert_eq!(n.shown(at, &returned, 0x30), [0x21, 0x22, 0x23]);
    let uses = first("sceNumbersSearches");
    let rows = n.evidence.functions.iter().find_map(|(start, end)| {
        let body = (*start..*end).filter(|at| {
            let i = flow(&n).instruction(*at);
            i.is_some_and(|i| i.mnemonic() == Mnemonic::Lea && i.ip_rel_memory_address() != 0)
        });
        let export = n.image.exports().get(start)?;
        let ours = export.contains(&atlas_shared::nid("sceNumbersSearches"));
        ours.then(|| body.collect::<Vec<_>>())
    });
    let rows = rows.unwrap();
    assert_eq!(n.shown(rows[0], &uses, 0x60), [0x51, 0x52, 0x53]);
    assert_eq!(n.shown(*rows.last().unwrap(), &uses, 0x60), NONE);
}

fn flow(n: &Numbers) -> Flow<'_> {
    Flow {
        image: &n.image,
        evidence: &n.evidence,
        at: 0,
        made_by: None,
    }
}

#[test]
fn a_number_made_is_shown_where_it_goes_where_the_set_is_used() {
    let n = numbers();
    let uses = uses_of("sceNumbersReturns", &[], SET);
    assert_eq!(n.shown(n.at("mov ebx, 0x31"), &uses, 0x40), [0x31]);
    let of = |text: &str| -> Vec<Vec<i64>> {
        let shown = n.all(text).into_iter().map(|at| n.shown(at, &uses, 0x40));
        shown.filter(|all| !all.is_empty()).collect()
    };
    assert_eq!(of("xor ebx, ebx"), [[0]]);
    assert_eq!(of("or ebx, 2"), [[2, 3]]);
    assert_eq!(of("mov eax, ebx"), Vec::<Vec<i64>>::new());
    let nowhere = why(n.of(n.at("mov ecx, 0x32"), &uses, 0x32));
    assert!(nowhere.contains("is not shown"), "{nowhere}");

    let made = n.at("mov eax, 0x61");
    assert_eq!(
        n.shown(made, &uses_of("sceNumbersReturnsCalled", &[], SET), 0x70),
        [0x61]
    );
    why(n.of(made, &uses_of("sceNumbersDropsCalled", &[], SET), 0x61));

    let pointer = uses_of("sceNumbersStores", &["SceNumber *"], "int32_t");
    assert_eq!(
        n.shown(n.at("mov dword ptr [rdi], 0x71"), &pointer, 0x80),
        [0x71]
    );
    why(n.of(n.at("mov dword ptr [rdi+8], 0x72"), &pointer, 0x72));

    let given = [
        uses_of("sceNumbersGives", &[], SET),
        first("sceNumbersCompares"),
    ]
    .concat();
    assert_eq!(n.shown(n.at("mov edi, 0x91"), &given, 0x100), [0x91]);
    why(n.of(n.at("mov esi, 0x92"), &given, 0x92));
}

#[test]
fn a_called_function_shows_a_number_of_the_value_that_it_is_handed() {
    let n = numbers();
    let uses = first("sceNumbersHands");
    assert_eq!(n.shown(n.at("cmp esi, 0x81"), &uses, 0x100), [0x81]);
    assert_eq!(n.shown(n.at("cmp esi, 0x82"), &uses, 0x100), [0x82]);
    let other = why(n.of(n.at("cmp esi, 0x81"), &first("sceNumbersHandsOther"), 0x81));
    assert!(other.contains("integer argument 1"), "{other}");
    // A function that the one using the set does not call.
    let apart = n.of(n.at("cmp esi, 0x81"), &first("sceNumbersBits"), 0x81);
    assert!(matches!(apart, Answer::Unfollowed(_)), "{apart:?}");
}

#[test]
fn an_argument_on_the_stack_is_followed() {
    let n = numbers();
    let at = n.at("cmp eax, 0xa1");
    let of = |place: usize| {
        let mut types = ["int32_t"; 8];
        types[place] = SET;
        n.shown(at, &uses_of("sceNumbersSeventh", &types, "int32_t"), 0x100)
    };
    assert_eq!(of(6), [0xa1]);
    assert_eq!(of(7), NONE);
}

/// The table of values that a compiler makes of a switch: the number without a case has the value
/// of every other number there, whether the two ways meet or each returns, and whether it is a
/// number or an address. Where the ways are not seen to meet, or an entry is filled by another
/// module, no number is shown.
#[test]
fn a_table_of_values_shows_no_number_without_a_case() {
    let n = numbers();
    let values = first("sceNumbersValues");
    let met = n.at("mov eax, [rcx+rax*4]");
    assert_eq!(n.shown(met, &values, 9), [0, 1, 3, 4, 5]);
    let without = why(n.of(met, &values, 2));
    assert!(without.contains("in common with others"), "{without}");
    assert!(matches!(n.of(met, &values, 6), Answer::Mismatch(_)));
    let apart = n.at("mov eax, [rcx+rdx*4]");
    let ours = first("sceNumbersValuesApart");
    assert_eq!(n.shown(apart, &ours, 9), [0, 1, 3, 4, 5]);
    let signed = n.at("movsx eax, byte ptr [rcx+rdx]");
    let ours = first("sceNumbersValuesSigned");
    assert_eq!(n.shown(signed, &ours, 9), [0, 2]);
    let text = n.at("mov rax, [rcx+rax*8]");
    assert_eq!(n.shown(text, &first("sceNumbersTexts"), 9), [0, 2]);
    // The file has 0 in each word, and the loader an address.
    let text = n.at("mov rax, [rcx+rdx*8]");
    let ours = first("sceNumbersTextsOrNone");
    assert_eq!(n.shown(text, &ours, 9), [0, 1, 2]);
    for (load, function) in [
        ("mov rax, [rcx+rsi*8]", "sceNumbersTextsElsewhere"),
        ("mov eax, [rcx+rsi*4]", "sceNumbersValuesTested"),
    ] {
        let (load, ours) = (n.at(load), first(function));
        assert_eq!(n.shown(load, &ours, 9), NONE, "{function}");
        let unknown = why(n.of(load, &ours, 0));
        assert!(unknown.contains("is not known here"), "{unknown}");
    }
}

/// A function that is handed a part of the value asks for a number that the part cannot be: that is
/// not the number's own low bits. The controls: a number that the part can be, and the sign of the
/// part carried up.
#[test]
fn a_part_of_the_value_is_held_to_the_whole_number() {
    let n = numbers();
    let wide = "cmp edi, 0xe01";
    let own = "cmp edi, 0x35";
    let negative = "cmp edi, 0xfffffffe";
    let searched = "lea rdx, ";
    let table = |text: &str| n.starting(text);
    for (function, text, shown) in [
        ("sceNumbersHandsBit", wide, vec![]),
        ("sceNumbersHandsByte", wide, vec![]),
        ("sceNumbersHandsByte", own, vec![0x35]),
        ("sceNumbersHandsByte", negative, vec![]),
        ("sceNumbersHandsSigned", wide, vec![]),
        ("sceNumbersHandsSigned", own, vec![0x35]),
        ("sceNumbersHandsSigned", negative, vec![-2, 0xfe]),
        ("sceNumbersHandsBit", searched, vec![]),
        ("sceNumbersHandsByte", searched, vec![0x36]),
    ] {
        let uses = first(function);
        assert_eq!(
            n.shown(table(text), &uses, 0x1000),
            shown,
            "{function} {text}"
        );
    }
}

/// A compare of a part of the bits shows the number that has no others, and says nothing against
/// one that has: that is no other number. A mask alone shows none.
#[test]
fn a_compare_behind_a_mask_shows_its_number() {
    let n = numbers();
    let uses = first("sceNumbersMasks");
    let compare = n.at("cmp eax, 0x20");
    assert_eq!(n.shown(compare, &uses, 0x100), [0x20]);
    for value in [0x21, 0x60] {
        let part = why(n.of(compare, &uses, value));
        assert!(part.contains("in common with others"), "{part}");
    }
    assert!(matches!(n.of(compare, &uses, 0x10), Answer::Mismatch(_)));
    // That two bits are clear is no number.
    let clear = n.at("cmp ecx, 0");
    assert_eq!(n.shown(clear, &uses, 0x100), NONE);
    why(n.of(clear, &uses, 0));
    let any = why(n.of(n.at("test dil, 0xf"), &uses, 0xf));
    assert!(any.contains("whether any of them is set"), "{any}");
    for (mask, value) in [
        ("and eax, 0x30", 0x30),
        ("and ecx, 0xc", 0xc),
        ("and edx, 7", 7),
    ] {
        let alone = why(n.of(n.at(mask), &uses, value));
        assert!(alone.contains("asks for no number"), "{alone}");
    }
}

/// A number that is changed before it arrives is not what arrives: only its width may be. The
/// controls beside each: the same with nothing done to it.
#[test]
fn a_number_that_is_changed_after_it_is_made_is_not_shown() {
    let n = numbers();
    let uses = uses_of("sceNumbersChanges", &[], SET);
    for (text, shown) in [
        ("mov eax, 0x62", vec![]),
        ("mov eax, 0x163", vec![]),
        ("mov eax, 0x64", vec![0x64]),
        ("mov cl, 0xfe", vec![-2]),
        ("mov cl, 0xfd", vec![0xfd]),
        ("mov al, 0x65", vec![0x65]),
        ("mov al, 0x66", vec![]),
    ] {
        assert_eq!(n.shown(n.at(text), &uses, 0x200), shown, "{text}");
    }
    let changed = why(n.of(n.at("mov eax, 0x62"), &uses, 0x62));
    assert!(changed.contains("goes unchanged"), "{changed}");

    let pointer = uses_of("sceNumbersStoresBytes", &["SceNumber *"], "int32_t");
    let byte = Base { bits: 8, ..ENUM };
    let (first, second) = ("mov byte ptr [rdi], 0x74", "mov byte ptr [rdi+1], 0x75");
    for (text, base, shown) in [
        (first, ENUM, vec![]),
        (first, byte, vec![0x74]),
        (second, ENUM, vec![]),
        (second, byte, vec![]),
    ] {
        let found = n.shown_of(n.at(text), &pointer, 0x80, base, None);
        assert_eq!(found, shown, "{text} {base:?}");
    }
}

/// Bytes of data count where the code steps to them: the rows that it compares or returns, and not
/// the column beside them, a row behind the last, or what another function has.
#[test]
fn quoted_data_counts_where_the_code_steps_to_it() {
    let n = numbers();
    let table = |function: &str| {
        let nid = atlas_shared::nid(function);
        let mut exports = n.image.exports().iter();
        let start = *exports.find(|(_, nids)| nids.contains(&nid)).unwrap().0;
        let mut body = (start..start + 0x80).filter_map(|at| flow(&n).instruction(at));
        let lea = body.find(|i| i.mnemonic() == Mnemonic::Lea && i.is_ip_rel_memory_operand());
        lea.unwrap().ip_rel_memory_address()
    };
    let shown = |at: u64, uses: &[Use], bytes: usize| {
        let quoted = vec!["00"; bytes].join(" ");
        n.shown_of(at, uses, 0x200, ENUM, Some(&quoted))
    };
    let rows = table("sceNumbersSearches");
    let uses = first("sceNumbersSearches");
    assert_eq!(shown(rows, &uses, 32), [0x51, 0x52, 0x53]);
    assert_eq!(shown(rows, &uses, 4), [0x51]);
    assert_eq!(shown(rows + 8, &uses, 4), [0x52]);
    assert_eq!(shown(rows + 4, &uses, 4), NONE);
    assert_eq!(shown(rows + 24, &uses, 8), NONE);
    assert_eq!(shown(rows, &first("sceNumbersBits"), 32), NONE);
    assert_eq!(shown(rows, &[], 32), NONE);
    let beside = n.read(rows + 4, &uses, ENUM).of(0, Some("00 00 00 00"));
    assert!(why(beside).contains("no code that was followed"));
    let none = why(n.read(rows, &uses, ENUM).of(0x51, None));
    assert!(none.contains("no code that was followed"), "{none}");

    // What is returned is one of the rows within the bound.
    let speeds = table("sceNumbersReturnsFromTable");
    let returned = uses_of("sceNumbersReturnsFromTable", &[], SET);
    assert_eq!(shown(speeds, &returned, 16), [0x21, 0x22, 0x23]);
    assert_eq!(shown(speeds + 4, &returned, 4), [0x22]);
    // The values of a table are no numbers of its index.
    assert_eq!(shown(speeds, &first("sceNumbersIndex"), 16), NONE);
    // The function that is called may be the one that searches.
    let calls = first("sceNumbersCallsSearch");
    assert_eq!(shown(rows, &calls, 32), [0x51, 0x52, 0x53]);
    // Two calls below is too far, where the one between has no use of the set.
    let twice = first("sceNumbersCallsTwice");
    assert_eq!(shown(rows, &twice, 32), NONE);
    let both = [twice, calls].concat();
    assert_eq!(shown(rows, &both, 32), [0x51, 0x52, 0x53]);
}
