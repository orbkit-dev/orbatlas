// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25 amended 2027-01-01: the name of a value of a set taken from a constant in one of
//! the system's own files. The value carries a second source, of the kind [`SONY_CONSTANT`], which
//! backs the name alone: the file, its platform and firmware, the type, the field, the number there
//! and the type of the integer. The value's number keeps a source of its own in native code.
//!
//! What the file alone can check is here. That the store holds the constant is atlas-app's
//! `check`, which reads the store.

use super::*;
use crate::cil::Integer;
use crate::error_codes::has_the_form_of_an_error;

/// The kind of source that names a value of a set by a constant in a file of the system.
pub const SONY_CONSTANT: &str = "sony-constant";
/// The refusal of a name whose number there is another than the value, with no note that says why
/// it is the same constant.
pub const NUMBER_DIFFERS: &str = "constant-number-differs";
/// The refusal of a constant of another vendor's type.
pub const NOT_SONYS: &str = "constant-not-sonys";
/// The refusal of a constant that is an error code.
pub const ERROR_CODE: &str = "constant-error-code";
/// The refusal of a name that spells Sony's own name otherwise.
pub const NAME_DIFFERS: &str = "constant-name-differs";

/// How a name of Sony's for C begins. Another field's name is no such name, and the header's is then
/// our spelling.
const C_NAME: &str = "SCE_";

/// A constant in a file of the system, as a `sony-constant` source records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SonyConstant {
    /// The assembly, as the store files it below the firmware's directory.
    pub image: String,
    pub platform: String,
    pub firmware: String,
    /// The type with its namespace and the types around it, `Sce.Tiny.Outer/Inner`.
    pub of: String,
    pub field: String,
    /// The number there, by its bits.
    pub value: u64,
    /// The type of the integer there, which says what number the bits are.
    pub integer: Integer,
    /// The id of the model that took the name; `None` where a person did.
    pub model: Option<String>,
}

/// A constant's bits as names/ writes them: `0xFF`.
pub fn constant_value(value: u64) -> String {
    format!("{value:#X}").replacen("0X", "0x", 1)
}

fn bits(text: &str) -> Option<u64> {
    let hex = text.strip_prefix("0x")?;
    let digits = !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit());
    u64::from_str_radix(hex, 16).ok().filter(|_| digits)
}

/// Whether a constant of the type `ty` and the field `field` is Sony's: the outermost namespace is
/// `Sce`, or the field has one of Sony's own names.
pub fn is_sonys(ty: &str, field: &str) -> bool {
    ty.starts_with("Sce.") || field.starts_with(C_NAME)
}

/// Whether the name that the header has for `field` is spelled by us: Sony's has no name for C.
pub fn spelled_by_us(field: &str) -> bool {
    !field.starts_with(C_NAME)
}

impl SonyConstant {
    /// The source names/ writes, backing the `name` of a value.
    pub fn source(&self) -> Value {
        let mut source = serde_json::json!({
            "for": ["name"],
            "kind": SONY_CONSTANT,
            "image": self.image,
            "platform": self.platform,
            "firmware": self.firmware,
            "type": self.of,
            "field": self.field,
            "value": constant_value(self.value),
            "integer": self.integer.name(),
        });
        if let Some(model) = &self.model {
            source["model"] = model.as_str().into();
        }
        source
    }

    /// The source as names/ records it, where it is a well-formed `sony-constant`.
    pub fn of_source(s: &Value) -> Option<SonyConstant> {
        if s["kind"] != SONY_CONSTANT {
            return None;
        }
        let text = |k: &str| s[k].as_str().map(str::to_string);
        let integer = s["integer"].as_str().and_then(Integer::of_name)?;
        let value = s["value"].as_str().and_then(bits);
        Some(SonyConstant {
            image: text("image")?,
            platform: text("platform")?,
            firmware: text("firmware")?,
            of: text("type")?,
            field: text("field")?,
            value: value.filter(|v| integer.holds(*v))?,
            integer,
            model: text("model"),
        })
    }

    /// Whether the number there is `number`, as the integer's type reads it ([`Integer::is`]).
    pub fn is(&self, number: i64) -> bool {
        self.integer.is(self.value, number)
    }

    /// The number there in words: `0xFF`, and `-1 (0xFF as int8_t)` where it is negative.
    pub fn number(&self) -> String {
        let bits = constant_value(self.value);
        match self.integer.read(self.value) {
            n if n < 0 => format!("{n} ({bits} as {})", self.integer.name()),
            _ => bits,
        }
    }

    /// What the header and the review say of the number there, where it is not `number`.
    pub fn other_number(&self, number: i64) -> Option<String> {
        (!self.is(number)).then(|| format!("Sony's number there: {}", self.number()))
    }

    /// What of `name`, given to `number` with or without a note, the source itself refuses.
    pub fn faults(&self, name: &str, number: i64, noted: bool) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        if !is_sonys(&self.of, &self.field) {
            out.push((
                NOT_SONYS,
                format!(
                    "{} {} is no constant of Sony's: the type's first namespace is Sce, or the \
                     field's name begins with SCE_",
                    self.of, self.field
                ),
            ));
        }
        if has_the_form_of_an_error(&self.field, self.value, self.integer) {
            out.push((ERROR_CODE, self.names_an_error()));
        }
        if !spelled_by_us(&self.field) && name != self.field {
            out.push((
                NAME_DIFFERS,
                format!(
                    "Sony's name is {}, and a name of Sony's is taken as it is",
                    self.field
                ),
            ));
        }
        if !self.is(number) && !noted {
            out.push((NUMBER_DIFFERS, self.differs(number)));
        }
        out
    }

    /// Why an error code gives no value its name.
    pub fn names_an_error(&self) -> String {
        format!(
            "{} {} is an error code, which names an error of a function and no value of a set",
            self.of, self.field
        )
    }

    /// Why a number that is not `number` needs a note.
    pub fn differs(&self, number: i64) -> String {
        format!(
            "{} {} is {} there, and the value is {}: give the value a note that says why it is the \
             same constant, or take another name",
            self.of,
            self.field,
            self.number(),
            crate::constant_sets::value_words(number)
        )
    }
}

/// Where the name of `value`, a value of a set, comes from, as a review says it: a constant of the
/// system's files, with both numbers where they are not one, or the model that chose it. `None` for
/// a name that a person chose.
pub fn name_from(value: &Value) -> Option<String> {
    let sources = || value["sources"].as_array().into_iter().flatten();
    let (Some(number), Some(_)) = (value["value"].as_i64(), value["name"].as_str()) else {
        return None;
    };
    let Some(s) = sources().find_map(SonyConstant::of_source) else {
        let model = sources().any(|s| s["kind"] == "model-reading");
        return model.then(|| "chosen by the model".to_string());
    };
    let ours = if spelled_by_us(&s.field) {
        ", spelling ours"
    } else {
        ""
    };
    let other = s.other_number(number).map_or_else(String::new, |other| {
        format!(
            "; {other}, here {}",
            crate::constant_sets::value_words(number)
        )
    });
    Some(format!(
        "Sony's constant {} of {}{ours}{other}",
        s.field, s.of
    ))
}

/// Whether `source` backs the name of a value of a set, by what it cites.
pub fn is_name_source(source: &Value) -> bool {
    source["kind"] == SONY_CONSTANT
}

/// A value of a set named by a constant in a file of the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedConstant {
    /// The source's own place, `constants[0].values[1].sources[1]`.
    pub at: String,
    pub value: i64,
    pub name: String,
    /// Whether the value has a note.
    pub noted: bool,
    pub source: SonyConstant,
}

/// Every value of `names`' sets that a constant in a file of the system names, in the file's order.
pub fn named_constants(names: &Map<String, Value>) -> Vec<NamedConstant> {
    let list = |v: &Value, key: &str| v[key].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (i, set) in items(names, "constants").iter().enumerate() {
        for (j, v) in list(set, "values").iter().enumerate() {
            let (Some(value), Some(name)) = (v["value"].as_i64(), v["name"].as_str()) else {
                continue;
            };
            for (k, s) in list(v, "sources").iter().enumerate() {
                out.extend(SonyConstant::of_source(s).map(|source| NamedConstant {
                    at: format!("constants[{i}].values[{j}].sources[{k}]"),
                    value,
                    name: name.to_string(),
                    noted: noted(v),
                    source,
                }));
            }
        }
    }
    out
}

fn noted(value: &Value) -> bool {
    value["note"].as_str().is_some_and(|n| !n.trim().is_empty())
}

/// What the sources of one value of a set do not hold, as the file alone shows it: a name has one
/// source in a file of the system at most, well formed and of Sony's, and it backs nothing else.
/// That the number has a source of its own is the caller's.
pub(crate) fn name_source_faults(value: &Map<String, Value>) -> Vec<(&'static str, String)> {
    let entry = Value::Object(value.clone());
    let sources = entry["sources"].as_array().into_iter().flatten();
    let mut out = Vec::new();
    let mut count = 0;
    for s in sources.filter(|s| is_name_source(s)) {
        count += 1;
        if count > 1 {
            out.push((
                "bad-source",
                format!("a name has one {SONY_CONSTANT} source, and this one has more"),
            ));
        }
        if s["for"] != serde_json::json!(["name"]) {
            out.push((
                "bad-source",
                format!(
                    "a {SONY_CONSTANT} source backs the name of a value alone: \"for\": [\"name\"]"
                ),
            ));
        }
        let platforms = atlas_shared::platforms::PLATFORMS;
        if s["platform"]
            .as_str()
            .is_some_and(|p| !platforms.contains(&p))
        {
            out.push((
                "bad-source",
                format!(
                    "a {SONY_CONSTANT} source's platform is one of {}",
                    platforms.join(", ")
                ),
            ));
        }
        if s["value"].as_str().is_some_and(|v| bits(v).is_none()) {
            out.push((
                "bad-source",
                format!("a {SONY_CONSTANT} source's value is the number there, 0x and hex digits"),
            ));
        }
        if let Some(name) = s["integer"].as_str() {
            let integer = Integer::of_name(name);
            let value = s["value"].as_str().and_then(bits);
            let why = match integer {
                None => Some("is the type of the number there, as int8_t or uint32_t"),
                Some(i) if value.is_some_and(|v| !i.holds(v)) => Some("has no room for its value"),
                Some(_) => None,
            };
            out.extend(why.map(|why| {
                let what = format!("a {SONY_CONSTANT} source's integer {name:?}: it {why}");
                ("bad-source", what)
            }));
        }
        let (Some(source), Some(number), Some(name)) = (
            SonyConstant::of_source(s),
            entry["value"].as_i64(),
            entry["name"].as_str(),
        ) else {
            continue;
        };
        out.extend(source.faults(name, number, noted(&entry)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A review says where a name comes from: Sony's own, our spelling of one, another number
    /// there, or the model's choice. The controls: a person's name, and an entry of no set.
    #[test]
    fn a_review_says_where_a_name_comes_from() {
        let value = |sources: Value| serde_json::json!({"value": 1, "name": "SCE_TINY_ONE", "sources": sources});
        let constant = |field: &str, number: u64| {
            SonyConstant {
                image: "system/common/lib/Sce.Tiny.dll.sprx".into(),
                platform: "ps4".into(),
                firmware: "11.00".into(),
                of: "Sce.Tiny.Modes".into(),
                field: field.into(),
                value: number,
                integer: Integer::of_name("uint32_t").unwrap(),
                model: Some("synthetic/model".into()),
            }
            .source()
        };
        let signed = |number: u64| {
            let mut source = constant("One", number);
            source["integer"] = "int8_t".into();
            source
        };
        let read = |kind: &str| serde_json::json!({"for": ["value"], "kind": kind});
        let from = |sources: Vec<Value>| name_from(&value(sources.into()));
        let model = || read("model-reading");
        for (sources, said) in [
            (
                vec![model(), constant("SCE_TINY_ONE", 1)],
                Some("Sony's constant SCE_TINY_ONE of Sce.Tiny.Modes"),
            ),
            (
                vec![model(), constant("One", 1)],
                Some("Sony's constant One of Sce.Tiny.Modes, spelling ours"),
            ),
            (
                vec![read("reading"), constant("One", 0x10)],
                Some(
                    "Sony's constant One of Sce.Tiny.Modes, spelling ours; Sony's number there: \
                     0x10, here 1",
                ),
            ),
            (
                vec![model(), signed(0xff)],
                Some(
                    "Sony's constant One of Sce.Tiny.Modes, spelling ours; Sony's number there: \
                     -1 (0xFF as int8_t), here 1",
                ),
            ),
            (vec![model()], Some("chosen by the model")),
            (vec![read("reading")], None),
        ] {
            assert_eq!(from(sources).as_deref(), said);
        }
        let mut error = value(vec![model()].into());
        error.as_object_mut().unwrap().remove("value");
        assert_eq!(name_from(&error), None);
    }
}
