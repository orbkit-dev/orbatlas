//! Which parameters a function passes on unchanged to a system call (atl-107.92), over passes.c:
//! each function beside one that differs in the thing that decides it.
use super::*;
use crate::reading::Evidence;
use std::sync::Arc;

struct Passes {
    image: Arc<Image>,
    evidence: Evidence,
    _dir: atlas_testkit::temp::TempDir,
}

fn passes() -> Passes {
    let dir = atlas_testkit::temp::TempDir::new().unwrap();
    let built = atlas_testkit::sce::build_passes(&dir).unwrap();
    let elf = atlas_image::sce::unwrap_self(std::fs::read(built).unwrap()).unwrap();
    let image = Arc::new(Image::read(elf.clone()).unwrap());
    Passes {
        evidence: Evidence::read(&elf, &image).unwrap(),
        image,
        _dir: dir,
    }
}

impl Passes {
    fn ask(&self, name: &str, argument: u8) -> Result<(), String> {
        let start = self.image.export_address(&atlas_shared::nid(name)).unwrap();
        passes_on(&self.image, &self.evidence.functions, start, argument)
    }

    /// The registers of the first four that `name` passes on.
    fn passed(&self, name: &str) -> Vec<u8> {
        (0..4).filter(|n| self.ask(name, *n).is_ok()).collect()
    }

    fn why(&self, name: &str, argument: u8) -> String {
        self.ask(name, argument).unwrap_err()
    }
}

#[test]
fn a_parameter_is_passed_on_where_every_way_gives_it_unread_to_a_system_call() {
    let p = passes();
    for (name, passed) in [
        ("scePassesThree", &[0, 1, 2][..]),
        ("scePassesTwo", &[0, 1, 3]),
        ("scePassesChanges", &[0, 3]),
        ("scePassesSometimes", &[]),
        ("scePassesBothWays", &[0, 1, 3]),
        ("scePassesLate", &[]),
        ("scePassesElsewhere", &[]),
        ("scePassesImports", &[]),
        ("scePassesItself", &[0, 1, 2, 3]),
        ("scePassesNotTheFourth", &[0, 1, 2]),
        ("scePassesFourthLost", &[1, 2]),
        ("scePassesReadsAfter", &[1, 2, 3]),
        ("scePassesReuses", &[0, 1, 2, 3]),
        ("scePassesResult", &[0, 1, 2, 3]),
        ("scePassesReadsLeft", &[1, 2, 3]),
        ("scePassesPartAfter", &[1, 2, 3]),
        ("scePassesJumps", &[]),
        ("scePassesPart", &[3]),
        ("scePassesJumpsToReader", &[1, 2, 3]),
        ("scePassesCallsReader", &[1, 2, 3]),
        ("scePassesCallsFar", &[1, 2, 3]),
        ("scePassesJumpsToNothing", &[0, 1, 2, 3]),
        ("scePassesCallsNothing", &[0, 1, 2, 3]),
        ("scePassesCallsImport", &[3]),
        ("scePassesCallsLater", &[0, 1, 2, 3]),
        ("scePassesCallsTwice", &[0, 1, 2, 3]),
        ("scePassesToErrno", &[0, 1, 2, 3]),
        ("scePassesToOther", &[0, 1, 2, 3]),
        ("scePassesJumpsToErrno", &[0, 1, 2, 3]),
        ("scePassesCallsErrno", &[0, 1, 2, 3]),
        ("scePassesJumpsToHalfStub", &[1, 2, 3]),
        ("scePassesCallsHalfStub", &[1, 2, 3]),
        ("scePassesThenHalfStub", &[1, 2, 3]),
        ("scePassesThenStub", &[0, 1, 2, 3]),
        ("scePassesErrnoReads", &[1, 2, 3]),
        ("scePassesErrnoHook", &[]),
        ("scePassesErrnoTable", &[]),
        ("scePassesReadsCopy", &[0, 1, 2]),
        ("scePassesReadsCopyFirst", &[0, 1, 2]),
        ("scePassesGivesCopy", &[0, 1, 2]),
        ("scePassesCopyInside", &[0, 1, 2]),
        ("scePassesReusesCopy", &[0, 1, 2, 3]),
        ("scePassesInterrupts", &[]),
        ("scePassesFourthUsed", &[0, 1, 2]),
        ("scePassesFourthOnly", &[0, 1, 2, 3]),
        ("scePassesHook", &[3]),
        ("scePassesConditional", &[1, 2, 3]),
        ("scePassesCallsRegister", &[3]),
        ("scePassesCallsSystem", &[0, 1, 2, 3]),
        ("scePassesDeep", &[1, 2, 3]),
        ("scePassesMiddle", &[0, 1, 2, 3]),
        ("scePassesAgain", &[0, 1, 2]),
        ("scePassesPushes", &[1, 2, 3]),
        ("scePassesHalf", &[1, 2, 3]),
        ("scePassesStores", &[1, 2, 3]),
        ("scePassesThroughFirst", &[]),
        ("scePassesLogs", &[1, 2, 3]),
        ("scePassesCounts", &[0, 1, 2, 3]),
        ("scePassesSwitch", &[]),
        ("scePassesSwitchFirst", &[]),
        ("scePassesScratch", &[]),
        ("scePassesScratchHook", &[0, 3]),
        ("scePassesClosed", &[0, 1, 2, 3]),
        ("scePassesClosedSome", &[]),
        ("scePassesOpen", &[]),
        ("scePassesBare", &[]),
        ("scePassesNamed", &[0, 1, 2, 3]),
        ("scePassesRaw", &[0, 1, 2, 3]),
        ("scePassesRawReads", &[1, 2, 3]),
        ("scePassesRawDeep", &[1, 2, 3]),
        ("scePassesRawCalls", &[0, 1, 2, 3]),
        ("scePassesRawCallsReader", &[1, 2, 3]),
        ("scePassesRawConditional", &[1, 2, 3]),
        ("scePassesRawStub", &[0, 1, 2, 3]),
        ("scePassesRawCallsStub", &[0, 1, 2, 3]),
        ("scePassesRawElsewhere", &[]),
        ("scePassesRawRuns", &[1, 2, 3]),
        ("scePassesRawRunsToNothing", &[0, 1, 2, 3]),
        ("scePassesRawBad", &[]),
        ("scePassesRawRunsPushed", &[]),
        ("scePassesInsideFallsOff", &[]),
        ("scePassesRawBadAfter", &[0, 1, 2, 3]),
        ("scePassesRawData", &[]),
        ("scePassesRawImport", &[]),
        ("scePassesRawUnknown", &[]),
        ("scePassesInside", &[]),
        ("scePassesInsideReads", &[1, 2, 3]),
        ("scePassesRawSome", &[0, 1, 2, 3]),
        ("scePassesRawMany", &[]),
        ("scePassesReturnsElsewhere", &[]),
        ("scePassesReturnsHome", &[0, 1, 2, 3]),
        ("scePassesReturnWritten", &[]),
        ("scePassesReturnsFar", &[]),
        ("scePassesJumpsPushed", &[]),
        ("scePassesStubPushed", &[]),
    ] {
        assert_eq!(p.passed(name), passed, "{name}");
    }
}

#[test]
fn what_is_not_passed_on_says_why() {
    let p = passes();
    for (name, argument, why) in [
        ("scePassesThree", 3, "reads rcx"),
        ("scePassesChanges", 1, "changes rsi"),
        ("scePassesChanges", 2, "reads rdx"),
        ("scePassesSometimes", 0, "a way ends at "),
        ("scePassesLate", 0, "is of no system call stub"),
        ("scePassesElsewhere", 0, "a way leaves the function for "),
        ("scePassesNotTheFourth", 3, "is not given rcx"),
        ("scePassesReadsAfter", 0, "reads rdi"),
        ("scePassesReadsLeft", 0, "reads rdi"),
        ("scePassesJumps", 0, "is not followed"),
        ("scePassesJumpsToReader", 0, "reads rdi"),
        ("scePassesCallsReader", 0, "reads rdi"),
        ("scePassesCallsFar", 0, "reads rdi"),
        ("scePassesCallsImport", 0, "still holds the parameter"),
        ("scePassesJumpsToHalfStub", 0, "reads rdi"),
        ("scePassesCallsHalfStub", 0, "reads rdi"),
        ("scePassesThenHalfStub", 0, "reads rdi"),
        ("scePassesErrnoReads", 0, "reads rdi"),
        ("scePassesErrnoHook", 0, "still holds the parameter"),
        ("scePassesErrnoTable", 0, "still holds the parameter"),
        ("scePassesReadsCopy", 3, "reads r10"),
        ("scePassesReadsCopyFirst", 3, "reads r10"),
        ("scePassesGivesCopy", 3, "reads r10"),
        ("scePassesCopyInside", 3, "reads r10"),
        ("scePassesInterrupts", 0, "a way ends at "),
        ("scePassesFourthUsed", 3, "reads r10"),
        ("scePassesHook", 0, "still holds the parameter"),
        ("scePassesSwitch", 3, "may lead to any instruction"),
        ("scePassesScratch", 3, "may lead to any instruction"),
        ("scePassesClosedSome", 3, "may lead to any instruction"),
        ("scePassesOpen", 3, "may lead to any instruction"),
        ("scePassesBare", 3, "may lead to any instruction"),
        ("scePassesThroughFirst", 3, "may lead to any instruction"),
        ("scePassesRawReads", 0, "reads rdi"),
        ("scePassesRawDeep", 0, "reads rdi"),
        ("scePassesRawElsewhere", 0, "which is no system call stub"),
        ("scePassesRawBad", 0, "is not followed there"),
        (
            "scePassesRawRunsPushed",
            0,
            "something else than the return address",
        ),
        ("scePassesInsideFallsOff", 0, "is not followed there"),
        ("scePassesRawData", 0, "is in no code of the image"),
        ("scePassesRawImport", 0, "is not followed"),
        ("scePassesInside", 0, "begins no instruction of it"),
        (
            "scePassesRawMany",
            0,
            "in no list of functions would be read",
        ),
        ("scePassesReturnsElsewhere", 0, "may go elsewhere"),
        ("scePassesReturnWritten", 0, "may go elsewhere"),
        ("scePassesReturnsFar", 0, "may go elsewhere"),
        (
            "scePassesJumpsPushed",
            0,
            "something else than the return address",
        ),
    ] {
        let said = p.why(name, argument);
        assert!(said.contains(why), "{name} {argument}: {said}");
    }
}

#[test]
fn a_function_whose_end_is_not_known_passes_nothing_on() {
    let p = passes();
    let nid = atlas_shared::nid("scePassesThree");
    let start = p.image.export_address(&nid).unwrap();
    assert!(passes_on(&p.image, &p.evidence.functions, start, 0).is_ok());
    let others = p.evidence.functions.iter().copied();
    let others: Vec<_> = others.filter(|f| f.0 != start).collect();
    let said = passes_on(&p.image, &others, start, 0).unwrap_err();
    assert!(said.contains("is not known"), "{said}");
    // Cut before the call.
    let said = passes_on(&p.image, &[(start, start + 5)], start, 0).unwrap_err();
    assert!(said.contains("a way leaves the function"), "{said}");
}

/// A target that the list does not have is read all the same, and the same is said of it.
#[test]
fn what_the_list_does_not_have_is_read_from_its_address_on() {
    let p = passes();
    for (name, passes) in [("scePassesToErrno", true), ("scePassesErrnoReads", false)] {
        let start = p.image.export_address(&atlas_shared::nid(name)).unwrap();
        let all = &p.evidence.functions;
        assert_eq!(passes_on(&p.image, all, start, 0).is_ok(), passes);
        let end = all.iter().find(|f| f.0 == start).unwrap().1;
        let alone = passes_on(&p.image, &[(start, end)], start, 0);
        assert_eq!(alone.is_ok(), passes, "{name}: {alone:?}");
    }
    // The fixture's own have no entry.
    let raw = p
        .image
        .export_address(&atlas_shared::nid("scePassesRawStub"));
    let jump = p.image.decode(raw.unwrap(), 1).unwrap()[0].near_branch_target();
    assert!(p.evidence.functions.iter().all(|f| f.0 != jump));
}

#[test]
fn the_types_before_a_parameter_say_its_register() {
    let names = serde_json::json!({
        "structures": [{"structure": "ScePassesPair", "size": 16, "fields": []}],
        "constants": [{"set": "ScePassesMode", "kind": "enum", "base": "int32_t", "values": []}],
    });
    let names = names.as_object().unwrap();
    let sizes = atlas_choices::names::structure_sizes(names, &serde_json::Value::Null);
    let of = |types: &[&str]| -> Vec<Option<u8>> {
        let param = |ty: &&str| match *ty {
            "" => serde_json::json!({"name": "untyped"}),
            ty => serde_json::json!({"type": ty}),
        };
        let params: Vec<_> = types.iter().map(param).collect();
        let register = |index| register_of(Some(&params), index, &sizes);
        (0..types.len()).map(register).collect()
    };
    assert_eq!(
        of(&["float", "int32_t", "", "double *"]),
        [None, Some(0), Some(1), Some(2)]
    );
    // A structure by value may take two, or none.
    assert_eq!(
        of(&["int32_t", "ScePassesPair", "int32_t"]),
        [Some(0), None, None]
    );
    assert_eq!(of(&["ScePassesUnknown", "int32_t"]), [None, None]);
    assert_eq!(of(&["ScePassesMode", "int32_t"]), [Some(0), Some(1)]);
    let none = |index| register_of(None, index, &sizes);
    assert_eq!((none(5), none(6)), (Some(5), None));
}
