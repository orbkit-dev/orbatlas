//! ATL-66.8 (decision-20): the words of a library on two platforms side by side: how each
//! function compares, how many there are of each, what each platform measures of one in short.

use atlas_api::{Compared, FactOnBoth, PlatformComparison};

use crate::theme::Ink;
use crate::words::{fact_words, held_platform, platform_words};

/// The context pick's choice of another platform to compare with.
pub const SIDE_BY_SIDE: &str = "a library's functions side by side";

/// `PS4 11.00 beside PS5 7.00`.
pub fn beside(c: &PlatformComparison) -> String {
    format!(
        "{} beside {}",
        held_platform(&c.platform, c.firmware.as_deref()),
        held_platform(&c.other, c.other_firmware.as_deref())
    )
}

/// What the comparison is, under its title.
pub fn beside_body(c: &PlatformComparison) -> String {
    let (here, there) = (platform_words(&c.platform), platform_words(&c.other));
    format!(
        "Each function of {} on both platforms, by what the code measures on each. Your names \
         here are {here}'s; {there}'s entry of a function on both is taken into {here}'s in one \
         step.",
        c.library
    )
}

/// The context line's part while another platform is compared: `beside PS5`.
pub fn beside_platform(other: &str) -> String {
    format!("beside {}", platform_words(other))
}

/// How many functions are on both, on this platform only and on the other only:
/// `12 on both · 3 PS4 only · 1 PS5 only`.
pub fn platform_counts(c: &PlatformComparison) -> String {
    let n = |k: &[Compared]| {
        c.functions
            .iter()
            .filter(|f| k.contains(&f.compared))
            .count()
    };
    format!(
        "{} on both · {} {} only · {} {} only",
        n(&[Compared::Same, Compared::Differs]),
        n(&[Compared::Absent]),
        platform_words(&c.platform),
        n(&[Compared::Only]),
        platform_words(&c.other)
    )
}

/// How a function compares on the two platforms, in its ink: the same on both, measured otherwise
/// (naming the first fact that differs), or on one of them only.
pub fn platform_compared(
    compared: Compared,
    facts: &[FactOnBoth],
    here: &str,
    there: &str,
) -> (String, Ink) {
    match compared {
        Compared::Same => ("the same on both".into(), Ink::Green),
        Compared::Differs => {
            let differs: Vec<&FactOnBoth> = facts.iter().filter(|f| f.differs).collect();
            let first = differs
                .first()
                .map(|f| fact_words(&f.fact))
                .unwrap_or_default();
            let more = match differs.len() {
                0 | 1 => String::new(),
                n => format!(" and {} more", n - 1),
            };
            (format!("differs: {first}{more}"), Ink::Amber)
        }
        Compared::Absent => (format!("{} only", platform_words(here)), Ink::Red),
        Compared::Only => (format!("{} only", platform_words(there)), Ink::Blue),
    }
}

/// What one platform measures of a function, in short: its argument count and its return,
/// `2 arguments, a 32-bit return`; where it measures neither, that.
pub fn measures_in_short(facts: &[FactOnBoth], there: bool) -> String {
    let value = |key: &str| -> Option<u64> {
        let f = facts.iter().find(|f| f.fact == key)?;
        let v = if there { &f.there } else { &f.here };
        v.as_deref()?.parse().ok()
    };
    let count = |n: u64, one: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {one}s")
        }
    };
    let mut parts = Vec::new();
    match (value("arity floor"), value("arity ceiling")) {
        (Some(f), Some(c)) if f == c => parts.push(count(f, "argument")),
        (Some(f), Some(c)) => parts.push(format!("{f} to {c} arguments")),
        (Some(f), None) => parts.push(format!("at least {}", count(f, "argument"))),
        (None, Some(c)) => parts.push(format!("at most {}", count(c, "argument"))),
        (None, None) => {}
    }
    if let Some(n) = value("float arity floor").filter(|n| *n > 0) {
        parts.push(format!("at least {n} float"));
    }
    let returns = facts.iter().find(|f| f.fact == "returns").and_then(|f| {
        let v = if there { &f.there } else { &f.here };
        let bits = return_bits(v.as_deref()?);
        bits.first().map(|b| format!("a {b}-bit return"))
    });
    parts.extend(returns);
    if parts.is_empty() {
        "no argument count measured".into()
    } else {
        parts.join(", ")
    }
}

/// A row's facts on each platform it is on: `PS4 2 arguments · PS5 1 argument`.
pub fn row_facts(compared: Compared, facts: &[FactOnBoth], here: &str, there: &str) -> String {
    let side = |p: &str, t: bool| format!("{} {}", platform_words(p), measures_in_short(facts, t));
    match compared {
        Compared::Same | Compared::Differs => {
            format!("{} · {}", side(here, false), side(there, true))
        }
        Compared::Absent => side(here, false),
        Compared::Only => side(there, true),
    }
}

/// The return widths a `returns` fact holds, as measured/ writes it (`[[32,null]]`).
fn return_bits(v: &str) -> Vec<String> {
    v.split('[')
        .filter_map(|p| {
            let bits: String = p.chars().take_while(char::is_ascii_digit).collect();
            (!bits.is_empty()).then_some(bits)
        })
        .collect()
}

/// The value of `fact` on one platform as the side by side says it: a return's width, yes or
/// no, else as measured; or that it is not measured there.
pub fn fact_value(fact: &str, v: &Option<String>) -> String {
    let Some(v) = v else {
        return "not measured".into();
    };
    match (fact, v.as_str()) {
        (_, "true") => "yes".into(),
        (_, "false") => "no".into(),
        ("returns", v) => {
            let bits = return_bits(v);
            if bits.is_empty() {
                "nothing".into()
            } else {
                bits.iter()
                    .map(|b| format!("{b} bits"))
                    .collect::<Vec<_>>()
                    .join(" or ")
            }
        }
        (_, v) => v.to_string(),
    }
}

/// The heading of the facts that differ, and of those that agree.
pub const MEASURED_OTHERWISE: &str = "What the code measures otherwise";
pub const MEASURED_ALIKE: &str = "What both measure alike";
/// The heading of the facts of a function on one platform only.
pub fn measured_on(platform: &str) -> String {
    format!("What {} measures", platform_words(platform))
}
/// A function on one platform only has no C to compare.
pub fn no_c_on(platform: &str) -> String {
    format!(
        "Not exported on {}: no C to compare.",
        platform_words(platform)
    )
}
/// The heading of the other platform's entry, where one is offered.
pub fn entry_on(platform: &str) -> String {
    format!("{}'s entry", platform_words(platform))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(fact: &str, here: Option<&str>, there: Option<&str>) -> FactOnBoth {
        FactOnBoth {
            fact: fact.into(),
            here: here.map(Into::into),
            there: there.map(Into::into),
            differs: matches!((here, there), (Some(a), Some(b)) if a != b),
        }
    }

    #[test]
    fn a_function_s_facts_are_said_in_short_on_each_platform() {
        let facts = [
            fact("arity floor", Some("2"), Some("1")),
            fact("arity ceiling", Some("2"), Some("1")),
            fact("returns", Some("[[32,null]]"), Some("[[32,null]]")),
        ];
        assert_eq!(
            row_facts(Compared::Differs, &facts, "ps4", "ps5"),
            "PS4 2 arguments, a 32-bit return · PS5 1 argument, a 32-bit return"
        );
        assert_eq!(
            platform_compared(Compared::Differs, &facts, "ps4", "ps5"),
            (
                "differs: the least argument count and 1 more".to_string(),
                Ink::Amber
            )
        );
        // Control: a function on one platform alone says that platform's facts only, and one
        // measured in neither way says so.
        assert_eq!(
            row_facts(Compared::Only, &facts, "ps4", "ps5"),
            "PS5 1 argument, a 32-bit return"
        );
        assert_eq!(measures_in_short(&[], false), "no argument count measured");
        assert_eq!(
            fact_value("returns", &Some("[[32,null]]".into())),
            "32 bits"
        );
        assert_eq!(fact_value("variadic", &Some("false".into())), "no");
        // Control: a fact one platform did not measure says so, any other value as measured.
        assert_eq!(fact_value("returns", &None), "not measured");
        assert_eq!(fact_value("arity floor", &Some("2".into())), "2");
    }
}
