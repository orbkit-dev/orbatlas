//! What the code shows of a compare in an image that gives a structure to an import (atl-107.96),
//! over field_user.c: each instruction beside one that differs in the thing that decides it.
use super::*;
use crate::reading::Evidence;
use atlas_image::image::Image;
use atlas_measure::reach::{ceiling, Ceilings};
use std::sync::Arc;

const IMPORT: &str = "sceTinyPassesField";

struct User {
    image: Arc<Image>,
    evidence: Evidence,
    _dir: atlas_testkit::temp::TempDir,
}

fn user() -> User {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let built = atlas_testkit::sce::build_field_user(&dir, IMPORT, "libSceTiny").unwrap();
    let elf = atlas_image::sce::unwrap_self(std::fs::read(built).unwrap()).unwrap();
    let image = Arc::new(Image::read(elf.clone()).unwrap());
    User {
        evidence: Evidence::read(&elf, &image).unwrap(),
        image,
        _dir: dir,
    }
}

fn field(offset: u64, width: u32) -> Field {
    Field {
        offset,
        width,
        size: Some(24),
        library: "libSceTiny".into(),
        takers: BTreeSet::from([(atlas_shared::nid(IMPORT), 0)]),
    }
}

impl User {
    /// The instruction `n` (from 0) of the function `name` that prints as `text`, or whose print
    /// ends with it where it begins with a comma.
    fn at(&self, name: &str, text: &str, n: usize) -> u64 {
        let nid = atlas_shared::nid(name);
        let start = self.image.export_address(&nid).unwrap();
        let end = self.evidence.functions.iter().find(|f| f.0 == start);
        let end = end.unwrap().1;
        let naming = atlas_decomp::listing::Naming::default();
        let listed = |at: u64| {
            let code = self.evidence.listed(&self.image, at).unwrap()?;
            let text = code.text(&self.image, &naming, at)?;
            Some(crate::reading::normalize_instruction(&text))
        };
        let all: Vec<_> = (start..end)
            .filter_map(|at| Some((at, listed(at)?)))
            .collect();
        let mut found = all
            .iter()
            .filter(|(_, printed)| match text.starts_with(',') {
                true => printed.ends_with(text),
                false => printed == text,
            });
        found
            .nth(n)
            .unwrap_or_else(|| panic!("no {text:?} ({n}) in {all:#?}"))
            .0
    }

    /// The one test of the bits `number` in the image, wherever it is.
    fn number(&self, number: u64) -> u64 {
        let code = Code::of(&self.image, &self.evidence.functions).unwrap();
        let mut reader = Reader::new(&code);
        let mut found = Vec::new();
        for (start, _) in &self.evidence.functions {
            let body = reader.known(*start).body;
            let tests = body.iter().filter(|(_, i)| {
                i.mnemonic() == Mnemonic::Test && i.op1_kind() != OpKind::Register
            });
            found.extend(tests.filter_map(|(at, i)| (i.immediate(1) == number).then_some(*at)));
        }
        assert_eq!(found.len(), 1, "{number:#x}: {found:x?}");
        found[0]
    }

    fn shown(&self, field: &Field, at: u64) -> Shown {
        self.held_to(field, at, Ceilings::default())
    }

    fn held_to(&self, field: &Field, at: u64, ceilings: Ceilings) -> Shown {
        let callers = self.evidence.import_callers.values().flatten().copied();
        let code = Code::of(&self.image, &self.evidence.functions).unwrap();
        let code = code.held_to(ceilings);
        let mut follow = Follow::new(&code, &self.evidence.functions, &self.evidence.calls, field);
        follow.read(at, &callers.collect())
    }
}

fn says(shown: &Shown, words: &str) {
    let (Shown::Not(why) | Shown::NotFollowed(why)) = shown else {
        panic!("{words}: {shown:?}");
    };
    assert!(why.contains(words), "{words}: {shown:?}");
}

/// The number of each form of a test, two functions away from the call, in the field's own bits.
#[test]
fn a_test_of_the_field_shows_its_number() {
    let user = user();
    let f = field(4, 4);
    let of = |text: &str, n: usize| {
        let at = user.at("sceTinyUserTests", text, n);
        user.shown(&f, at)
    };
    for (text, n, number) in [
        ("test cl, 8", 0, 8),
        ("test cl, cl", 0, 0x80),
        ("test cx, cx", 0, 0x8000),
        ("test ecx, ecx", 0, 0x8000_0000),
        ("test ecx, 0x100000", 0, 0x10_0000),
        ("bt ecx, 9", 0, 0x200),
        ("test byte ptr [r14+6], 0x40", 0, 0x40_0000),
        ("cmp ecx, 0x25", 0, 0x25),
        ("and eax, 0x4000", 0, 0x4000),
        ("bt rax, 0x24", 0, 0x10),
    ] {
        assert_eq!(of(text, n), Shown::Number(number), "{text}");
    }
    // The function that has the structure cleared it first, so the zero may be its own.
    let zero = of("test ecx, ecx", 1);
    says(&zero, "the code wrote them");
    assert!(matches!(zero, Shown::NotFollowed(_)));
    says(&of("mov edx, 0x8000", 0), "compares nothing with a number");
    says(&of("cmp ecx, 7", 0), "compares nothing with a number");
    says(
        &of("cmp cl, 5", 0),
        "compares a number in the 0x1 bytes at +0x4",
    );
    says(
        &of("test byte ptr [r14+8], 0x20", 0),
        "the field is 0x4 bytes at +0x4",
    );
    says(&of("bt rax, 3", 0), "the field is 0x4 bytes at +0x4");
    says(
        &of("test byte ptr [rdi+4], 0x11", 0),
        "what argument 0 of its function points to + 0x4",
    );
    let shifted = of("test al, 2", 0);
    says(&shifted, "is not followed");
    assert!(matches!(shifted, Shown::NotFollowed(_)));
}

/// The same instructions for another field, and for a narrower one at the same place.
#[test]
fn the_field_decides_which_tests_are_of_it() {
    let user = user();
    let of = |f: &Field, text: &str| {
        let at = user.at("sceTinyUserTests", text, 0);
        user.shown(f, at)
    };
    let other = field(8, 4);
    assert_eq!(
        of(&other, "test byte ptr [r14+8], 0x20"),
        Shown::Number(0x20)
    );
    says(&of(&other, "test cl, 8"), "the field is 0x4 bytes at +0x8");
    let narrow = field(4, 2);
    assert_eq!(of(&narrow, "test cx, cx"), Shown::Number(0x8000));
    says(
        &of(&narrow, "test ecx, 0x100000"),
        "the field is 0x2 bytes at +0x4",
    );
    says(
        &of(&narrow, "cmp ecx, 0x25"),
        "compares a number in the 0x4 bytes at +0x4",
    );
    // A structure of 8 bytes does not reach +8.
    let short = Field {
        size: Some(8),
        ..field(4, 4)
    };
    assert_eq!(of(&short, "test cl, 8"), Shown::Number(8));
    says(
        &of(&short, "test byte ptr [r14+8], 0x20"),
        "not known to be of a structure that one of these functions was given",
    );
}

/// Which bytes the import gave, by where the call and the writes are.
#[test]
fn only_what_the_import_gave_is_the_field() {
    let user = user();
    let f = field(4, 4);
    let of = |name: &str, text: &str| {
        let at = user.at(name, text, 0);
        user.shown(&f, at)
    };
    let frame = |text: &str| of("sceTinyUserFrame", text);
    says(
        &frame("test dword ptr [rsp+4], 0x101"),
        "none was called before",
    );
    assert_eq!(frame("test dword ptr [rsp+4], 0x102"), Shown::Number(0x102));
    says(&frame("test dword ptr [rsp+0x44], 0x104"), "another place");
    let either = frame("test dword ptr [rax+4], 0x108");
    assert!(matches!(either, Shown::NotFollowed(_)), "{either:?}");
    assert_eq!(frame("test dword ptr [rsp+4], 0x110"), Shown::Number(0x110));
    says(
        &frame("test dword ptr [rsp+4], 0x120"),
        "the code wrote them",
    );

    let clears = |text: &str| of("sceTinyUserClears", text);
    assert_eq!(
        clears("test dword ptr [rsp+4], 0x201"),
        Shown::Number(0x201)
    );
    says(
        &clears("test dword ptr [rsp+4], 0x202"),
        "the code wrote them",
    );
    says(
        &of("sceTinyUserGivesOn", "test dword ptr [rsp+4], 0x401"),
        "gave the structure to another import",
    );
    // A call that is not read may write what it is given, and nothing else.
    let indirect = |text: &str| of("sceTinyUserIndirect", text);
    assert_eq!(
        indirect("test dword ptr [rsp+4], 0x1001"),
        Shown::Number(0x1001)
    );
    says(
        &indirect("test dword ptr [rsp+4], 0x1002"),
        "a call that is not followed",
    );
    let recurs = |text: &str| of("sceTinyUserRecurs", text);
    assert_eq!(
        recurs("test dword ptr [rbx+4], 0x1004"),
        Shown::Number(0x1004)
    );
    says(
        &recurs("test dword ptr [rbx+4], 0x1008"),
        "a call that is not followed",
    );
    assert_eq!(
        of("sceTinyUserHandsOut", "test dword ptr [rbx+4], 0x801"),
        Shown::Number(0x801)
    );
    let alone = of("sceTinyUserAlone", "test dword ptr [rdi+4], 0x802");
    says(&alone, "no way was followed");
    assert!(matches!(alone, Shown::NotFollowed(_)));
}

/// The argument of the import that points to the structure, its library and its NID decide what is
/// followed.
#[test]
fn the_import_and_its_argument_decide_what_is_followed() {
    let user = user();
    let at = user.at("sceTinyUserTests", "test cl, 8", 0);
    assert_eq!(user.shown(&field(4, 4), at), Shown::Number(8));
    let library = Field {
        library: "libSceTinyOther".into(),
        ..field(4, 4)
    };
    let argument = Field {
        takers: BTreeSet::from([(atlas_shared::nid(IMPORT), 1)]),
        ..field(4, 4)
    };
    let import = Field {
        takers: BTreeSet::from([(atlas_shared::nid("sceTinyTakesPath"), 0)]),
        ..field(4, 4)
    };
    for other in [library, argument, import] {
        assert!(matches!(user.shown(&other, at), Shown::NotFollowed(_)));
    }
}

/// What an instruction, a call or a jump does to what the import gave: each test beside the one
/// that differs from it in the thing that decides.
#[test]
fn what_may_have_written_the_field_is_no_proof() {
    let user = user();
    let f = field(4, 4);
    let shown = |name: &str, number: u64| {
        let at = user.at(&format!("sceTinyUser{name}"), &format!(", {number:#x}"), 0);
        user.shown(&f, at)
    };
    for (name, numbers) in [
        ("FillsOther", &[0x2002][..]),
        ("GivesOuter", &[0x2004]),
        ("CallsOuter", &[0x2006]),
        ("Stores", &[0x200a]),
        ("TakesTwo", &[0x200d]),
        ("Reuses", &[0x2012]),
        ("Ways", &[0x2014]),
        ("Moves", &[0x2016]),
        ("Thread", &[0x201b]),
        ("Tails", &[0x201c]),
        ("Returned", &[0x201f]),
        ("LeftIn", &[0x2022]),
        ("System", &[0x2024]),
        ("Below", &[0x2027]),
        ("Aligns", &[0x2029, 0x202a]),
        ("Pushes", &[0x2030]),
        ("StoresFirst", &[0x2042]),
        ("LeftNot", &[0x204e]),
    ] {
        for number in numbers {
            assert_eq!(shown(name, *number), Shown::Number(*number), "{name}");
        }
    }
    for (name, numbers, why) in [
        ("Fills", &[0x2001][..], "the code wrote them"),
        ("FillsSome", &[0x204f], "the code wrote them"),
        ("Exchanges", &[0x2003], "the code wrote them"),
        ("GivesOuter", &[0x2005], "to another import"),
        ("CallsOuter", &[0x2007], "the code wrote them"),
        ("JumpsOuter", &[0x2008], "a call that is not followed"),
        ("Table", &[0x2009], "a call that is not followed"),
        ("Stores", &[0x200b], "to another import"),
        ("StoresAndCalls", &[0x200c], "the code wrote them"),
        ("TakesTwo", &[0x200f], "the code wrote them"),
        ("Index", &[0x200e], "the code wrote them"),
        ("Reuses", &[0x2011], "is not followed"),
        ("Ways", &[0x2013, 0x2015], "differs between the ways"),
        ("Moves", &[0x2017], "differs between the ways"),
        ("Bytes", &[0x2018, 0x2019], "is not followed"),
        ("Thread", &[0x201a], "is not followed"),
        ("Tails", &[0x201d], "the code wrote them"),
        ("TailsPart", &[0x201e], "a call that is not followed"),
        ("Returned", &[0x2020], "the code wrote them"),
        ("LeftOver", &[0x2021], "the code wrote them"),
        ("LeftIn", &[0x2023], "to another import"),
        ("System", &[0x2025], "a call that is not followed"),
        ("Global", &[0x2026], "the image's own data"),
        ("Below", &[0x2028], "another import"),
        ("Aligns", &[0x202b], "the code wrote them"),
        ("Pushes", &[0x2031], "the code wrote them"),
        ("Leaves", &[0x2032], "to another import"),
        ("Loosens", &[0x2040], "its address went"),
        ("GivesInside", &[0x2041], "to another import"),
        ("StoresFirst", &[0x2043], "its address went"),
        ("GivesNear", &[0x2044], "the code wrote them"),
        ("LoadsBack", &[0x2045], "the code wrote them"),
        ("LeftTo", &[0x2046], "the code wrote them"),
        ("LetsStore", &[0x2047], "its address went"),
        ("JumpsBack", &[0x204b], "a call that is not followed"),
        ("MovesBack", &[0x204c], "a call that is not followed"),
        ("TailsOff", &[0x204d], "a call that is not followed"),
        ("High", &[0x49], "is not followed"),
        ("Widens", &[0x204a], "differs between the ways"),
        ("Realigns", &[0x2048], "none was called before"),
        ("Aligns", &[0x202c], "is not followed"),
    ] {
        for number in numbers {
            let shown = shown(name, *number);
            assert!(
                matches!(shown, Shown::NotFollowed(_)),
                "{name} {number:#x}: {shown:?}"
            );
            says(&shown, why);
        }
    }
}

/// An `and` or a test that asks nothing of the field's bits, and a test whose flags another
/// instruction changed.
#[test]
fn what_only_masks_or_compares_two_values_is_no_test() {
    let user = user();
    let f = field(4, 4);
    for (name, text) in [
        ("Masks", "and ecx, 0xffffbfff"),
        ("Masks", "and eax, 0xffff00"),
        ("Masks", "and dword ptr [rsp+4], 0x2010"),
        ("Others", "test ecx, edx"),
        ("Others", "test ecx, ecx"),
    ] {
        let at = user.at(&format!("sceTinyUser{name}"), text, 0);
        let shown = user.shown(&f, at);
        assert!(matches!(shown, Shown::Not(_)), "{text}: {shown:?}");
        says(&shown, "compares nothing with a number");
    }
}

/// The sign and the number of a value that was loaded narrower than it is compared: as far as the
/// load extended it, and no further.
#[test]
fn a_value_is_read_as_wide_as_it_was_extended() {
    let user = user();
    let (four, two, one) = (field(4, 4), field(4, 2), field(4, 1));
    let shown = |f: &Field, name: &str, text: &str| {
        let at = user.at(&format!("sceTinyUser{name}"), text, 0);
        user.shown(f, at)
    };
    for (f, name, text, number) in [
        (&four, "Signs", "test ecx, ecx", 0x80),
        (&four, "Signs", "test rdx, rdx", 0x80),
        (&four, "Signs", "test si, si", 0x80),
        (&four, "Signs", "test r8b, r8b", 0x80),
        (&four, "Signs", "test r8d, r8d", 0x8000),
        (&four, "Bytes", "test ah, 0x20", 0x2000),
        (&one, "Compares", "cmp ecx, 0xfffffffe", 0xfe),
        (&one, "Compares", "cmp edx, 0x25", 0x25),
        (&one, "Compares", "cmp byte ptr [rsp+4], 0x28", 0x28),
    ] {
        assert_eq!(shown(f, name, text), Shown::Number(number), "{text}");
    }
    for (f, name, text) in [
        // The upper half of the register is clear, so its sign never is set.
        (&four, "Signs", "test rcx, rcx"),
        (&four, "Signs", "test eax, eax"),
        (&one, "Compares", "cmp rcx, 0xfffffffffffffffe"),
        (&one, "Compares", "cmp ecx, 0xfe"),
        (&one, "Compares", "cmp edx, 0x125"),
        (&two, "Compares", "cmp edx, 0x25"),
        (&one, "Compares", "cmp byte ptr [rsp+5], 0x26"),
    ] {
        let shown = shown(f, name, text);
        assert!(matches!(shown, Shown::Not(_)), "{text}: {shown:?}");
    }
    // Sixteen bits extended leave what is above them as it was; and a byte the code wrote.
    for text in ["test esi, esi", "cmp dword ptr [rsp+4], 0x27"] {
        let name = if text.starts_with('t') {
            "Signs"
        } else {
            "Compares"
        };
        let shown = shown(&four, name, text);
        assert!(matches!(shown, Shown::NotFollowed(_)), "{text}: {shown:?}");
    }
}

/// What a call that is not read hands back may be an address of what it was given, until it is
/// overwritten: a write through it, or its going where it is not followed, is one of the structure's.
#[test]
fn what_a_call_hands_back_may_be_the_structure() {
    let user = user();
    let f = field(4, 4);
    let shown = |name: &str, number: u64| {
        let at = user.at(&format!("sceTinyUser{name}"), &format!(", {number:#x}"), 0);
        user.shown(&f, at)
    };
    for (name, number) in [
        ("BackAgain", 0x3022),
        ("BackThrough", 0x3027),
        ("BackNew", 0x3029),
        ("BackOwn", 0x302d),
        ("BackRecurs", 0x302a),
        ("BackKept", 0x3005),
        ("BackSpilled", 0x3007),
        ("BackUnused", 0x300b),
        ("BackUnused", 0x300c),
        ("BackTested", 0x300d),
        ("BackToNone", 0x300f),
        ("BackOfRead", 0x3011),
        ("BackOfTable", 0x3013),
        ("BackPasses", 0x3018),
        ("BackBefore", 0x3020),
        ("TestsNear", 0x301c),
    ] {
        assert_eq!(shown(name, number), Shown::Number(number), "{name}");
    }
    for (name, number, why) in [
        ("BackStoresThere", 0x3023, "its address went"),
        ("BackTailsPart", 0x302c, "the code wrote them"),
        ("BackOwn", 0x302e, "the code wrote them"),
        ("BackStack", 0x302f, "the code wrote them"),
        ("BackLeft", 0x3030, "the code wrote them"),
        ("BackDeep", 0x3024, "the code wrote them"),
        ("BackMaybe", 0x3025, "the code wrote them"),
        ("BackSystemFourth", 0x3026, "a call that is not followed"),
        ("BackThrough", 0x3028, "the code wrote them"),
        ("BackRecurs", 0x302b, "the code wrote them"),
        ("BackWrites", 0x3001, "the code wrote them"),
        ("BackWritesOn", 0x3002, "the code wrote them"),
        ("BackIndexes", 0x3003, "the code wrote them"),
        ("BackMade", 0x3004, "the code wrote them"),
        ("BackKept", 0x3006, "the code wrote them"),
        ("BackSpilled", 0x3008, "the code wrote them"),
        ("BackGiven", 0x3009, "to another import"),
        ("BackSecond", 0x300a, "to another import"),
        ("BackToRead", 0x300e, "the code wrote them"),
        ("BackSpillsThere", 0x3010, "the code wrote them"),
        ("BackOfRead", 0x3012, "the code wrote them"),
        ("BackOfTable", 0x3014, "the code wrote them"),
        ("BackVector", 0x3015, "its address went"),
        ("BackSystem", 0x3016, "a call that is not followed"),
        ("BackPart", 0x3017, "the code wrote them"),
        ("BackPasses", 0x3019, "the code wrote them"),
        ("BackOneWay", 0x301a, "the code wrote them"),
        ("NearTakes", 0x301b, "the code wrote them"),
        ("StoresBefore", 0x301f, "its address went"),
        ("BackBefore", 0x3021, "the code wrote them"),
        ("TestsNear", 0x301d, "the code wrote them"),
    ] {
        let shown = shown(name, number);
        assert!(
            matches!(shown, Shown::NotFollowed(_)),
            "{name} {number:#x}: {shown:?}"
        );
        says(&shown, why);
    }
}

/// What the tests of these numbers show, those that the field has first, and those that are not
/// followed, with why.
fn numbers(given: &[u64], not: &[(u64, &str)]) {
    let user = user();
    let f = field(4, 4);
    for number in given {
        let shown = user.shown(&f, user.number(*number));
        assert_eq!(shown, Shown::Number(*number), "{number:#x}");
    }
    for (number, why) in not {
        let shown = user.shown(&f, user.number(*number));
        assert!(
            matches!(shown, Shown::NotFollowed(_)),
            "{number:#x}: {shown:?}"
        );
        says(&shown, why);
    }
}

/// A function that has the structure of its argument filled knows of it what its callers in the
/// image do: that its address was stored, or that another argument points there too. Where nothing
/// calls it, or it is given the image's own data, all but its frame may be the structure.
#[test]
fn a_function_that_fills_its_argument_is_read_as_it_is_called() {
    numbers(
        &[
            0x5006, 0x500b, 0x5007, 0x502e, 0x5106, 0x5031, 0x5034, 0x5042, 0x5044, 0x5109,
        ],
        &[
            (0x5001, "its address went"),
            (0x500a, "its address went"),
            (0x500c, "its address went"),
            (0x5002, "another argument"),
            (0x5017, "the code wrote them"),
            (0x5008, "another argument"),
            (0x5009, "the code wrote them"),
            (0x5030, "the code wrote them"),
            (0x5032, "the code wrote them"),
            (0x5033, "the code wrote them"),
            (0x5043, "the code wrote them"),
            (0x5041, "the code wrote them"),
            (0x5107, "the code wrote them"),
            (0x502d, "no way was followed"),
            (0x5101, "another argument"),
            (0x5103, "the code wrote them"),
        ],
    );
}

/// The function that has the structure in its frame may set the whole field to zero where the import did
/// not fill it. Another value of its own could be what the test finds, and so could the zero itself.
#[test]
fn only_a_zero_of_its_own_leaves_the_field_the_imports() {
    numbers(
        &[0x5037, 0x5038, 0x503b, 0x510a],
        &[
            (0x5035, "the code wrote them"),
            (0x5036, "the code wrote them"),
            (0x5039, "the code wrote them"),
            (0x503a, "the code wrote them"),
            (0x503c, "the code wrote them"),
            (0x5048, "the code wrote them"),
            (0x503d, "the code wrote them"),
            (0x503e, "the code wrote them"),
            (0x503f, "the code wrote them"),
            (0x5040, "the code wrote them"),
            (0x5045, "the code wrote them"),
            (0x5046, "the code wrote them"),
            (0x5108, "the code wrote them"),
        ],
    );
    let user = user();
    let compares = |name: &str, text: &str| {
        let at = user.at(&format!("sceTinyUserCompares{name}"), text, 0);
        user.shown(&field(4, 4), at)
    };
    let zero = "cmp dword ptr [rsp+4], 0";
    says(&compares("Zero", zero), "the code wrote them");
    assert_eq!(compares("First", zero), Shown::Number(0));
    let other = compares("Zero", "cmp dword ptr [rsp+4], 0x5047");
    assert_eq!(other, Shown::Number(0x5047));
    // Of a field of one byte.
    let byte = |number: u64| user.shown(&field(4, 1), user.number(number));
    says(&byte(0x52), "the code wrote them");
    assert_eq!(byte(0x53), Shown::Number(0x53));
}

/// The shapes of field_shapes.h, that reviews and attempts to break the rules left. What is accepted
/// of the reviews' rests on the assumptions that names-schema.md lists, or is right.
#[test]
fn what_was_made_to_break_the_following_does_not() {
    let user = user();
    let shown = |number: &u64| user.shown(&field(4, 4), user.number(*number));
    for number in &[
        0x5206, 0x5207, 0x520b, 0x5210, 0x6004, 0x6005, 0x6016, 0x7101, 0x7102, 0x7103, 0x7104,
    ] {
        assert_eq!(shown(number), Shown::Number(*number), "{number:#x}");
    }
    for number in &[
        0x5201, 0x5202, 0x5203, 0x5204, 0x5205, 0x5208, 0x5209, 0x520a, 0x520c, 0x520d, 0x520e,
        0x520f, 0x5211, 0x5212, 0x5301, 0x5302, 0x6006, 0x6008, 0x6009, 0x600a, 0x600b, 0x600c,
        0x600d, 0x600e, 0x600f, 0x6010, 0x6011, 0x6013, 0x6014, 0x6018, 0x6101, 0x6103, 0x6104,
        0x6105, 0x7001, 0x7002, 0x7003, 0x7004, 0x7005, 0x7006, 0x7007, 0x7008, 0x7009, 0x700a,
        0x700b, 0x700c, 0x700d,
    ] {
        let shown = shown(number);
        let refused = matches!(shown, Shown::NotFollowed(_));
        assert!(refused, "{number:#x}: {shown:?}");
    }
}

/// Behind a jump that is not followed lie ways of the function that nobody sees, as the cases of a
/// switch. A jump leaves where the function closed the frame it had opened, the target is a pointer
/// loaded whole and at no index, and every instruction is seen: then it is a call that returns to the
/// caller. The numbers of 0x74xx differ from the others in that.
#[test]
fn a_jump_that_may_stay_in_the_function_ends_what_it_shows() {
    let may = "may lead to any instruction";
    numbers(
        &[0x7401, 0x7402, 0x7403, 0x7404, 0x7405, 0x7406, 0x7407],
        &[
            (0x7201, may),
            (0x7202, may),
            (0x7203, may),
            (0x7301, may),
            (0x7302, "no way was followed"),
            (0x7303, may),
            (0x7304, may),
            (0x7305, may),
            (0x7306, may),
            (0x7307, may),
            (0x7308, may),
            (0x7309, may),
            (0x7310, may),
            (0x7311, may),
            (0x7312, may),
            (0x7313, may),
            (0x7314, may),
            (0x7315, may),
            (0x7316, may),
            (0x7317, may),
            (0x7318, may),
            (0x7319, may),
        ],
    );
}

/// Functions that call each other with another address each time have no end of structures filled.
#[test]
fn too_many_addresses_of_a_filled_structure_are_not_followed() {
    let user = user();
    let grows = Field {
        takers: BTreeSet::from([(atlas_shared::nid("sceTinyTakesPath"), 0)]),
        ..field(4, 4)
    };
    let shown = user.shown(&grows, user.number(0x502f));
    says(&shown, "too many addresses to follow");
}

/// A string instruction that runs downwards, or may, writes where its address does not say.
#[test]
fn a_string_instruction_of_no_known_direction_ends_the_field() {
    numbers(
        &[0x5013],
        &[(0x5012, "the code wrote"), (0x5014, "the code wrote")],
    );
}

/// A function that is called may write the field on one way alone, and an import may be given the
/// structure on one way alone: the field is no more the first import's on any. The function that
/// has the structure in its frame may clear it where it does not call the import.
#[test]
fn a_write_on_one_way_ends_the_field_but_in_its_own_function() {
    numbers(
        &[0x5021, 0x5022, 0x5024, 0x5026],
        &[
            (0x5020, "the code wrote them"),
            (0x5023, "the code wrote them"),
            (0x5028, "the code wrote them"),
            (0x5025, "the code wrote them"),
            (0x502a, "the code wrote them"),
            (0x502b, "a call that is not followed"),
            (0x502c, "a call that is not followed"),
            (0x5003, "to another import"),
            (0x5027, "to another import"),
            (0x5104, "the code wrote them"),
        ],
    );
}

/// An address in a register that the import is proved not to take is given to nobody. A ceiling
/// counts for its own function and library alone, and not where the function may be variadic.
#[test]
fn an_import_is_given_what_its_ceiling_lets_it_take() {
    let user = user();
    let f = field(4, 4);
    let at = user.at("sceTinyUserPair", ", 0x301e", 0);
    let held = |library: &str, doc: &serde_json::Value| {
        let mut ceilings = Ceilings::default();
        ceilings.add(library, doc, "11.00");
        user.held_to(&f, at, ceilings)
    };
    let one = core("sceTinyTakesPath", 1, false);
    assert_eq!(held("libSceTiny", &one), Shown::Number(0x301e));
    let two = core("sceTinyTakesPath", 2, false);
    let other = core("sceTinyStateSet", 1, false);
    let variadic = core("sceTinyTakesPath", 1, true);
    for (library, doc) in [
        ("libSceTiny", &two),
        ("libSceTiny", &other),
        ("libSceTiny", &variadic),
        ("libSceTinyOther", &one),
    ] {
        says(&held(library, doc), "to another import");
    }
    says(&user.shown(&f, at), "to another import");
}

/// The `core` file of a library whose function `name` takes `most` registers at most.
fn core(name: &str, most: u64, variadic: bool) -> serde_json::Value {
    let (method, assumes) = (ceiling::METHOD, ceiling::ASSUMES);
    let family = atlas_format::layout::Family::Library;
    serde_json::json!({
        "digest": atlas_measure::digests::kind_digest(family, "core"),
        "image": {"firmware": "11.00"},
        "methods": {method: "how", assumes: "that"},
        "functions": {atlas_shared::nid(name): {
            "variadic": {"value": variadic},
            "arity": {"ceiling": {"value": most, "method": method, "assumes": assumes,
                                  "callers": ["libSceCaller.sprx:fn_10:0x20"]}},
        }},
    })
}

/// The ceilings are those of the project's measurements of the platform and the firmware, and of
/// files that this orbatlas makes.
#[test]
fn the_ceilings_are_read_from_the_projects_measurements() {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let base = atlas_format::layout::root(&dir.join("measured"), "ps4");
    let write = |base: &std::path::Path, doc: &serde_json::Value| {
        let library = atlas_format::layout::library_dir(base, "libSceTiny");
        std::fs::create_dir_all(&library).unwrap();
        let path = atlas_format::layout::file(&library, "core");
        std::fs::write(path, doc.to_string()).unwrap();
    };
    let of = |platform: &str, firmware: &str, root: Option<&std::path::Path>| {
        let owner = serde_json::json!({"image": {"platform": platform, "firmware": firmware}});
        let code = crate::code::Code::open(&dir.join("store"), &owner);
        let nid = atlas_shared::nid("sceTinyTakesPath");
        code.ceilings(&owner, root).of(Some("libSceTiny"), &nid)
    };
    let root: &std::path::Path = &dir;
    let mut doc = core("sceTinyTakesPath", 1, false);
    write(&base, &doc);
    assert_eq!(of("ps4", "11.00", Some(root)), Some(1));
    assert_eq!(of("ps5", "11.00", Some(root)), None);
    assert_eq!(of("ps4", "9.00", Some(root)), None);
    assert_eq!(of("ps4", "11.00", None), None);
    let mut older = core("sceTinyTakesPath", 3, false);
    older["image"]["firmware"] = "9.00".into();
    write(&base.join("firmware/9.00"), &older);
    assert_eq!(of("ps4", "9.00", Some(root)), Some(3));
    assert_eq!(of("ps4", "11.00", Some(root)), Some(1));
    doc["digest"] = "0".into();
    write(&base, &doc);
    assert_eq!(of("ps4", "11.00", Some(root)), None);
}
