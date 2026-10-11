//! ATL-55.11, board `Firmware`: tiny's answers with a second firmware planted (tiny is measured
//! at 11.00 only, as the owner's store is): 9.00 in the library's versions, the library compared
//! with it (a function the same, one whose facts differ, one not at 9.00, one at 9.00 only, an
//! invented NID) and the C of the function that differs compared line by line. Synthetic, as
//! every input of the tests is.

use atlas_api::{
    Choice, CodeComparison, Compared, ComparedFunction, ComparedLine, FactDiffers,
    FirmwareComparison, FunctionId,
};
use atlas_fake::Fake;

/// The firmware planted, and the NID only it exports (invented).
pub const OTHER: &str = "9.00";
pub const ONLY_NID: &str = "AAAAAAAAAAA";

/// A function of tiny's by the name its C or its list shows.
pub fn named(name: &str) -> FunctionId {
    let fake = Fake::tiny();
    let r = fake.recording();
    r.c.iter()
        .find(|c| c.name == name)
        .map(|c| c.function.clone())
        .or_else(|| {
            r.functions
                .iter()
                .find(|(_, n)| n == name)
                .map(|(f, _)| f.clone())
        })
        .unwrap_or_else(|| panic!("tiny has no function {name}"))
}

/// tiny with 9.00 planted beside 11.00.
pub fn two_firmwares() -> Fake {
    let mut r = Fake::tiny().recording().clone();
    for v in &mut r.versions {
        if !v.firmwares.iter().any(|c| c.id == OTHER) {
            v.firmwares.push(Choice {
                id: OTHER.into(),
                text: OTHER.into(),
            });
        }
    }
    let f = |name: &str, compared: Compared, facts: Vec<FactDiffers>| ComparedFunction {
        function: named(name),
        name: name.into(),
        named: true,
        compared,
        facts,
    };
    let differs = named("sceTinyPassesSecond");
    let compared = FirmwareComparison {
        library: differs.library.clone(),
        firmware: "11.00".into(),
        other: OTHER.into(),
        functions: vec![
            f("sceTinyTakesPath", Compared::Same, Vec::new()),
            f(
                "sceTinyPassesSecond",
                Compared::Differs,
                vec![FactDiffers {
                    fact: "arity floor".into(),
                    here: Some("2".into()),
                    there: Some("1".into()),
                }],
            ),
            f("sceTinyTakesMode", Compared::Absent, Vec::new()),
            ComparedFunction {
                function: FunctionId {
                    library: differs.library.clone(),
                    function: ONLY_NID.into(),
                },
                name: ONLY_NID.into(),
                named: false,
                compared: Compared::Only,
                facts: Vec::new(),
            },
        ],
    };
    r.firmware_comparisons
        .retain(|((l, fw), _)| !(*l == differs.library && fw == OTHER));
    r.firmware_comparisons
        .push(((differs.library.clone(), OTHER.into()), Ok(compared)));
    let line = |here: Option<&str>, there: Option<&str>, differs: bool| ComparedLine {
        here: here.map(str::to_string),
        there: there.map(str::to_string),
        differs,
    };
    let code = CodeComparison {
        function: differs.clone(),
        firmware: "11.00".into(),
        other: OTHER.into(),
        lines: vec![
            line(
                Some("int4 sceTinyPassesSecond(int4 param_1,char *param_2)"),
                Some("int4 sceTinyPassesSecond(int4 param_1)"),
                true,
            ),
            line(Some("{"), Some("{"), false),
            line(Some("  int32_t iVar1;"), Some("  int32_t iVar1;"), false),
            line(Some("  iVar1 = sceTinyTakesPath(param_2);"), None, true),
            line(
                Some("  return iVar1 + param_1;"),
                Some("  return param_1;"),
                true,
            ),
            line(Some("}"), Some("}"), false),
        ],
    };
    r.code_comparisons
        .retain(|((f, fw), _)| !(*f == differs && fw == OTHER));
    r.code_comparisons.push(((differs, OTHER.into()), Ok(code)));
    Fake::new(r)
}
