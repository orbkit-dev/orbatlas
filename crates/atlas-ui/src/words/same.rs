//! ATL-100.7 (decision-31 points 3 and 7): the words of a function shown as the same code as a
//! known one, in the facts line over the C, the facts under it and a call's card; and of an
//! export's code on the other platform, in the take across platforms. A match is shown, never a
//! name: nothing here proposes one.

use atlas_api::{CodeThere, SameAs, SameCode, SameDifference, SameLevel, SameTarget};

/// The facts' label of a match, as the facts list labels each kind of fact.
pub const SAME_CODE: &str = "the same code as";

/// The call card's box of matches, its heading.
pub const SAME_CODE_HEADING: &str = "the same code as";

/// What every match says on hover: it is evidence, not a name (decision-31 point 3).
pub const NOT_A_NAME: &str =
    "The same code is evidence for a name, never a name: you name the function.";

/// A level in short: what the code view and the card say.
pub fn same_level(l: SameLevel) -> &'static str {
    match l {
        SameLevel::Identical => "identical",
        SameLevel::SameReferences => "same references",
        SameLevel::SameInstructions => "same instructions",
    }
}

/// A level said whole, on hover.
pub fn same_level_hover(l: SameLevel) -> &'static str {
    match l {
        SameLevel::Identical => {
            "Identical: the same instructions, and each call, string and export they reach the \
             same."
        }
        SameLevel::SameReferences => {
            "The same instructions and the same calls of known functions; the data they reach, or \
             a function nothing exports, is not shown the same."
        }
        SameLevel::SameInstructions => {
            "The same instructions; some call of a known function reaches another one."
        }
    }
}

/// The export, by its name where one is known, else its NID.
fn export_name(s: &SameAs) -> String {
    s.name
        .clone()
        .or_else(|| s.nids.first().cloned())
        .unwrap_or_else(|| format!("{:#x}", s.address))
}

/// Where it is: the library measured from its image, else the image.
fn place(s: &SameAs) -> &str {
    s.library.as_deref().unwrap_or(&s.image)
}

/// One match: `sceTinyDeviceInit (libSceTinyCopy.sprx)`.
pub fn same_as(s: &SameAs) -> String {
    format!("{} ({})", export_name(s), place(s))
}

/// The facts line's words: `the same code as sceTinyDeviceInit (libSceTinyCopy.sprx), same
/// references`, `and 2 more` where it has more.
pub fn same_code_line(c: &SameCode) -> Option<String> {
    let first = c.same.first()?;
    let mut words = format!(
        "{SAME_CODE} {}, {}",
        same_as(first),
        same_level(first.level)
    );
    if c.same.len() > 1 {
        words.push_str(&format!(" and {} more", c.same.len() - 1));
    }
    Some(words)
}

/// What the class says past its matches: that its exports are under several names (ambiguous,
/// never chosen between), and how many other functions have the same instructions.
pub fn same_code_rest(c: &SameCode) -> Vec<String> {
    let mut out = Vec::new();
    if c.nid_sets > 1 {
        out.push(format!(
            "Exported under {} different names: which one it is, is not settled.",
            c.nid_sets
        ));
    }
    match c.more {
        0 => {}
        1 => out.push("1 more function has the same instructions.".into()),
        n => out.push(format!("{n} more functions have the same instructions.")),
    }
    out
}

/// What a reference names, in words.
pub fn same_target(t: &SameTarget) -> String {
    match t {
        SameTarget::Import { nid, library, name } => {
            let n = name.as_deref().unwrap_or(nid);
            match library {
                Some(l) => format!("{n} of {l}"),
                None => n.to_string(),
            }
        }
        SameTarget::Export {
            nids,
            address,
            name,
        } => match name.as_deref().or(nids.first().map(String::as_str)) {
            Some(n) => n.to_string(),
            None => format!("the export at {address:#x}"),
        },
        SameTarget::Function { address } => format!("the function at {address:#x}"),
        SameTarget::String { address } => format!("the string at {address:#x}"),
        SameTarget::Data { address } => format!("data at {address:#x}"),
    }
}

/// One reference that differs: `at +0x10: data at 0x10048 here, data at 0x10048 there`.
pub fn same_difference(d: &SameDifference) -> String {
    format!(
        "at +{:#x}: {} here, {} there",
        d.offset,
        same_target(&d.here),
        same_target(&d.there)
    )
}

/// The texts taken as the same strings, for a person to see that they are strings: at most
/// [`TEXTS_SHOWN`], each cut at [`TEXT_SHOWN`] characters. Nothing where there is none.
fn same_texts(c: &CodeThere) -> String {
    if c.texts.is_empty() {
        return String::new();
    }
    let mut shown: Vec<String> = Vec::new();
    for t in &c.texts {
        let cut: String = t.text.chars().take(TEXT_SHOWN).collect();
        let more = if cut.len() < t.text.len() { "…" } else { "" };
        let said = format!("\"{cut}{more}\"");
        if !shown.contains(&said) {
            shown.push(said);
        }
    }
    let rest = shown.len().saturating_sub(TEXTS_SHOWN);
    shown.truncate(TEXTS_SHOWN);
    let rest = match rest {
        0 => String::new(),
        n => format!(" and {n} more"),
    };
    format!("; read as the same text: {}{rest}", shown.join(", "))
}

const TEXTS_SHOWN: usize = 3;
const TEXT_SHOWN: usize = 40;

/// The take's line of the code on the other platform (decision-31 point 7): `the same code there,
/// identical`; `the same code there, same references: 2 places differ`; `other code there`. After
/// a level, the texts taken as the same ([`same_texts`]).
pub fn code_there(c: &CodeThere) -> String {
    let said = match c.level {
        None => return "other code there".into(),
        Some(SameLevel::Identical) => "the same code there, identical".into(),
        Some(l) => {
            let places = match c.differs.len() {
                1 => "1 place differs".to_string(),
                n => format!("{n} places differ"),
            };
            format!("the same code there, {}: {places}", same_level(l))
        }
    };
    said + &same_texts(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(level: SameLevel, name: Option<&str>, library: Option<&str>) -> SameAs {
        SameAs {
            name: name.map(str::to_string),
            nids: vec!["AAAAAAAAAAA".into()],
            library: library.map(str::to_string),
            image: "libSceInvented.sprx".into(),
            address: 0x600,
            level,
            differs: Vec::new(),
            opens: None,
        }
    }

    /// A match by its name and its library, with its level; the controls: one with no name is
    /// said by its NID, one whose image no library reads by its image, and none says nothing.
    #[test]
    fn a_match_is_said_by_its_export_and_where_it_is() {
        let c = SameCode {
            same: vec![
                same(
                    SameLevel::Identical,
                    Some("sceInvented"),
                    Some("libSceInvented"),
                ),
                same(SameLevel::SameReferences, None, None),
            ],
            more: 0,
            nid_sets: 1,
        };
        assert_eq!(
            Some("the same code as sceInvented (libSceInvented), identical and 1 more".into()),
            same_code_line(&c)
        );
        assert_eq!("AAAAAAAAAAA (libSceInvented.sprx)", same_as(&c.same[1]));
        let none = SameCode {
            same: Vec::new(),
            more: 3,
            nid_sets: 1,
        };
        assert_eq!(None, same_code_line(&none));
    }

    /// Several NID sets are an ambiguous match, said so; the control, one, says nothing of it.
    #[test]
    fn an_ambiguous_match_is_said_so() {
        let mut c = SameCode {
            same: vec![same(SameLevel::Identical, None, None)],
            more: 2,
            nid_sets: 2,
        };
        let rest = same_code_rest(&c);
        assert!(rest[0].contains("2 different names"), "{rest:?}");
        assert!(rest[1].contains("2 more functions"), "{rest:?}");
        c.nid_sets = 1;
        c.more = 0;
        assert!(same_code_rest(&c).is_empty());
    }

    /// Each level has its words, and below identical the take says how many places differ; the
    /// control: identical says none, other instructions no level.
    #[test]
    fn the_code_there_says_its_level() {
        let d = SameDifference {
            offset: 0x10,
            here: SameTarget::Data { address: 0x10048 },
            there: SameTarget::Data { address: 0x10048 },
        };
        assert_eq!(
            "at +0x10: data at 0x10048 here, data at 0x10048 there",
            same_difference(&d)
        );
        let c = |level, differs: Vec<SameDifference>| {
            code_there(&CodeThere {
                level,
                differs,
                texts: Vec::new(),
            })
        };
        assert_eq!(
            "the same code there, same references: 1 place differs",
            c(Some(SameLevel::SameReferences), vec![d.clone()])
        );
        assert_eq!(
            "the same code there, identical",
            c(Some(SameLevel::Identical), vec![])
        );
        assert_eq!("other code there", c(None, vec![]));
        // A text taken as the same is shown, once, cut, and the rest counted.
        let said = |texts: &[&str]| {
            let texts = texts.iter().map(|t| atlas_api::SameText {
                offset: 0,
                here: 0x4a0,
                there: 0x4b0,
                text: t.to_string(),
            });
            code_there(&CodeThere {
                level: Some(SameLevel::Identical),
                differs: vec![],
                texts: texts.collect(),
            })
        };
        assert_eq!(
            "the same code there, identical; read as the same text: \"open\"",
            said(&["open", "open"])
        );
        let long = "x".repeat(41);
        assert_eq!(
            format!(
                "the same code there, identical; read as the same text: \"{}…\", \"b\", \"c\" and 1 \
                 more",
                "x".repeat(40)
            ),
            said(&[&long, "b", "c", "d"])
        );
        for l in [
            SameLevel::Identical,
            SameLevel::SameReferences,
            SameLevel::SameInstructions,
        ] {
            assert!(!same_level(l).contains('-'), "{}", same_level(l));
        }
    }
}
