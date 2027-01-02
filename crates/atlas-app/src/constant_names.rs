// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25 amended 2027-01-01 in the app: names of a set's values taken from constants in the
//! system's own files. `check` holds each to the store ([`faults`]), a model's edit is held at once
//! ([`taken`]), and a model finds a constant by [`search`].
//!
//! ⚠ Nothing of the constants is written anywhere but the one that a value's source names.

use std::collections::BTreeMap;

use atlas_choices::cil::{Constant, Integer};
use atlas_choices::names::{self, constant_value, Fault, SonyConstant};
use atlas_choices::sony_constants::{self, Search};
use serde_json::{Map, Value};

use crate::error_names::{is_firmware, Tables, Unheld, NO_FIRMWARE};
use crate::{Refusal, Session};

/// `check`'s refusal of a constant that the store does not have as the source says.
pub const NOT_IN_IMAGE: &str = "constant-not-in-image";
/// `check`'s refusal of a constant of another platform than the file's.
pub const OTHER_PLATFORM: &str = "constant-other-platform";
/// `check`'s refusal of a constant of a firmware that the file is not measured at: another
/// firmware may have another number there.
pub const OTHER_FIRMWARE: &str = "constant-other-firmware";
/// What `check` says, pending, of a name where it reads no store, or the store holds no file of
/// that firmware: neither passed nor refused.
pub const NOT_VERIFIED: &str = "constant-name-not-verified";

/// `source` held to the store on `platform`, at one of `firmwares` (any, where there is none): the
/// file, the type, the field and the number there.
pub fn held(
    source: &SonyConstant,
    tables: &Tables,
    platform: &str,
    firmwares: &[&str],
) -> Result<(), Unheld> {
    let s = source;
    let here = format!("{} {}", s.platform, s.firmware);
    if !is_firmware(&s.firmware) {
        return Err(Unheld::Refused(
            NO_FIRMWARE,
            format!(
                "{:?} is no firmware's name: the source names one, as 11.00, and no path",
                s.firmware
            ),
        ));
    }
    if s.platform != platform {
        return Err(Unheld::Refused(
            OTHER_PLATFORM,
            format!(
                "{} {} is a constant of {}, and this file is {platform}'s: take the one in a file \
                 of {platform}",
                s.of, s.field, s.platform
            ),
        ));
    }
    if !firmwares.is_empty() && !firmwares.contains(&s.firmware.as_str()) {
        return Err(Unheld::Refused(
            OTHER_FIRMWARE,
            format!(
                "{} {} is a constant of {here}, and this file is of {platform} {}: take the one in \
                 a file of that firmware",
                s.of,
                s.field,
                firmwares.join(" and ")
            ),
        ));
    }
    let table = tables.constants(&s.platform, &s.firmware);
    let Some(table) = table.filter(|t| !t.is_empty()) else {
        return Err(Unheld::NotVerified(if tables.has_store() {
            format!("the store holds no file with constants of {here}")
        } else {
            "no store is read (--store, ORBATLAS_STORE or the configuration's store), and the name \
             of a constant is held to the store's files"
                .to_string()
        }));
    };
    let refused = |why: String| Err(Unheld::Refused(NOT_IN_IMAGE, why));
    let there: Vec<_> = table.of_field(&s.image, &s.of, &s.field).collect();
    if there.is_empty() {
        return refused(format!(
            "{} of {here} has no constant {} of a type {}",
            s.image, s.field, s.of
        ));
    }
    if there.iter().any(|c| table.is_error(c)) {
        return Err(Unheld::Refused(names::ERROR_CODE, s.names_an_error()));
    }
    let same = |c: &&Constant| (c.value, c.integer) == (s.value, s.integer);
    if !there.iter().any(same) {
        let say =
            |value, integer: Integer| format!("{} ({})", constant_value(value), integer.name());
        let numbers: Vec<_> = there.iter().map(|c| say(c.value, c.integer)).collect();
        return refused(format!(
            "{} {} is {} in {} of {here}, and the source says {}",
            s.of,
            s.field,
            numbers.join(" or "),
            s.image,
            say(s.value, s.integer)
        ));
    }
    Ok(())
}

/// Every name of `doc` that a constant gives, held to the store at the firmwares that the file is
/// measured at: what is refused, and what is not
/// verified, every one of them where no store is read.
pub fn faults(
    doc: &Map<String, Value>,
    tables: &Tables,
    platform: &str,
    firmwares: &[&str],
) -> (Vec<Fault>, Vec<Fault>) {
    let (mut faults, mut unverified) = (Vec::new(), Vec::new());
    for c in names::named_constants(doc) {
        let (list, code, message) = match held(&c.source, tables, platform, firmwares) {
            Ok(()) => continue,
            Err(Unheld::Refused(code, why)) => (&mut faults, code, why),
            Err(Unheld::NotVerified(why)) => (
                &mut unverified,
                NOT_VERIFIED,
                format!("{}: not verified: {why}", c.name),
            ),
        };
        list.push(Fault {
            arguments: None,
            at: c.at,
            code,
            message,
        });
    }
    (faults, unverified)
}

/// How many names of `doc` each model took from a constant of the system. `check` says them.
pub fn taken_by_models(doc: &Map<String, Value>) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    let taken = names::named_constants(doc);
    for model in taken.into_iter().filter_map(|c| c.source.model) {
        *out.entry(model).or_default() += 1;
    }
    out
}

/// The source that `name`, given to `number`, is taken by, as names/ records it. What a model takes
/// is read from the store now, and never left to a later check.
pub(crate) fn taken(
    session: &Session,
    source: &Map<String, Value>,
    (name, number): (&str, i64),
    noted: bool,
) -> Result<Value, Refusal> {
    let Some(source) = SonyConstant::of_source(&Value::Object(source.clone())) else {
        return Err(Refusal(format!(
            "the source of a name is a constant in a file of the system, of the kind {}, with its \
             number there as 0xFF and its integer as uint32_t. What shows the number is the value's own source",
            names::SONY_CONSTANT
        )));
    };
    if let Some((_, why)) = source.faults(name, number, noted).into_iter().next() {
        return Err(Refusal(why));
    }
    let at = session.selection();
    match held(
        &source,
        session.error_tables(),
        &at.platform,
        &[&at.firmware],
    ) {
        Ok(()) => {}
        Err(Unheld::Refused(_, why)) => return Err(Refusal(why)),
        Err(Unheld::NotVerified(why)) if source.model.is_some() => {
            return Err(Refusal(format!(
                "a model takes the name of a constant only where the store shows it: {why}"
            )))
        }
        Err(Unheld::NotVerified(_)) => {}
    }
    Ok(source.source())
}

/// The constants that `ask` finds at the platform and firmware of the session.
pub fn search(
    session: &Session,
    ask: &atlas_api::ConstantSearch,
) -> Result<atlas_api::SonyConstants, Refusal> {
    let search = Search {
        words: sony_constants::words_of(&ask.words),
        value: ask.value,
    };
    if search.is_of_left_out_words() {
        return Err(Refusal(format!(
            "{:?} finds too much: give a word of {} letters or digits at least that is not sce, \
             which every name has",
            ask.words,
            sony_constants::SHORTEST
        )));
    }
    if search.words.is_empty() && ask.value.is_none() {
        return Err(Refusal(
            "give words that the type or the field has, or the number".into(),
        ));
    }
    let at = session.selection();
    let table = session.error_tables().constants(&at.platform, &at.firmware);
    let Some(table) = table.filter(|t| !t.is_empty()) else {
        return Err(Refusal(format!(
            "the store holds no file with constants of {} {}, or no store is read",
            at.platform, at.firmware
        )));
    };
    let found = table.find(&search);
    let of = |(image, c): &(&str, &Constant)| atlas_api::SonyConstant {
        c_name: !names::spelled_by_us(&c.name),
        source: atlas_api::Source::SonyConstant {
            image: image.to_string(),
            platform: at.platform.clone(),
            firmware: at.firmware.clone(),
            of: c.path(),
            field: c.name.clone(),
            value: constant_value(c.value),
            integer: c.integer.name().into(),
            model: None,
        },
    };
    Ok(atlas_api::SonyConstants {
        constants: found.constants.iter().map(of).collect(),
        total: found.total,
        left_out: search.left_out(),
    })
}
