// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! decision-25 in the app: Sony's error codes by their names, read from the person's store once
//! per platform and firmware ([`Tables`], atlas-choices' one reader), for the three things that
//! use them: the C (atlas-decomp's reading aid, ATL-90), the errors and return type steps'
//! proposals ([`proposals`]: a name for each code a function is measured to return or its errors
//! list holds), and `check`'s hold of a name names/ records to the store ([`faults`]).
//!
//! ⚠ Nothing of a table is written anywhere: a proposal is written only when the person takes it,
//! one code's name with its source.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_choices::error_codes::ErrorCodes;
use atlas_choices::names::{self, Fault, SonyName};
use serde_json::{Map, Value};

use crate::Session;

/// `check`'s refusal of a name the store's table at the source's platform and firmware gives
/// otherwise, or from another enum or assembly than the source says.
pub const NOT_SONYS: &str = "error-name-not-sonys";
/// `check`'s refusal of a value the table does not name at all.
pub const NOT_IN_IMAGE: &str = "error-code-not-in-image";
/// `check`'s refusal of a name read from another platform's image than the file's (decision-25
/// #6: each platform's header names a code by its own image).
pub const OTHER_PLATFORM: &str = "error-name-other-platform";
/// What `check` says, pending, of a name where it reads no store, or the store holds no
/// assembly of that firmware: not verified, neither passed nor refused.
pub const NOT_VERIFIED: &str = "error-name-not-verified";

/// The tables of one store, each read once.
#[derive(Debug, Default)]
pub struct Tables {
    store: Option<PathBuf>,
    read: RefCell<BTreeMap<(String, String), Arc<ErrorCodes>>>,
}

impl Tables {
    /// The tables of the store at `store`; none where there is no store.
    pub fn of(store: Option<&Path>) -> Tables {
        Tables {
            store: store.map(Path::to_path_buf),
            read: RefCell::new(BTreeMap::new()),
        }
    }

    /// The table of `platform` at `firmware`, read from the store's assemblies the first time
    /// ([`ErrorCodes::read`]); empty where the store holds none, `None` where there is no store.
    pub fn get(&self, platform: &str, firmware: &str) -> Option<Arc<ErrorCodes>> {
        let store = self.store.as_ref()?;
        Some(
            self.read
                .borrow_mut()
                .entry((platform.to_string(), firmware.to_string()))
                .or_insert_with(|| {
                    let dir = atlas_measure::module_cache::firmware_dir(store, platform, firmware);
                    Arc::new(ErrorCodes::read(&dir))
                })
                .clone(),
        )
    }
}

/// The 32-bit pattern of a value a way out leaves, `bits` wide: a 4-byte value, or one sign- or
/// zero-extended to 8.
fn word(signed: i64, bits: u8) -> Option<u32> {
    match bits {
        32 => Some(signed as u32),
        64 => u32::try_from(signed)
            .ok()
            .or_else(|| i32::try_from(signed).ok().map(|w| w as u32)),
        _ => None,
    }
}

/// decision-25: a name for each error code the function at `nid` is measured to return
/// ([`crate::result_values`]: a way out leaving a constant the table names) and each code its
/// errors list holds that the table names, as the store's table of the session's platform and
/// firmware reads it; in the order of the codes. `others`: each other platform the project holds
/// and its firmware, whose image's name of the value is said where it differs. Empty where there
/// is no store or no table.
pub fn proposals(
    session: &Session,
    function: &atlas_api::FunctionId,
    others: &[(String, String)],
) -> Vec<atlas_api::ErrorNameProposal> {
    let nid = function.function.as_str();
    let at = session.selection();
    let table = session
        .error_tables()
        .get(&at.platform, &at.firmware)
        .unwrap_or_default();
    let chosen = chosen(session);
    let values = crate::result_values::of(session, nid);
    // The codes returned, each with where the code sets it.
    let mut returned: BTreeMap<u32, Vec<u64>> = BTreeMap::new();
    for e in values.returned.iter().flat_map(|r| &r.exits) {
        let (Some(signed), Some(bits)) = (e.signed, e.bits) else {
            continue;
        };
        let Some(value) =
            word(signed, bits).filter(|v| table.get(*v).is_some() || chosen.contains_key(v))
        else {
            continue;
        };
        let set = returned.entry(value).or_default();
        if let Some(a) = e.set_at.as_deref().and_then(crate::result_values::hex) {
            if !set.contains(&a) {
                set.push(a);
            }
        }
    }
    let entry = session
        .function_entry(nid)
        .map(|i| session.list("functions")[i].clone());
    let listed: BTreeMap<u32, Option<String>> = entry
        .as_ref()
        .and_then(|e| e["errors"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let value = e["code"].as_str().and_then(names::error_value)?;
            Some((value, e["name"].as_str().map(str::to_string)))
        })
        .collect();
    let mut codes: Vec<u32> = returned.keys().copied().collect();
    codes.extend(
        listed
            .keys()
            .filter(|v| table.get(**v).is_some() || chosen.contains_key(*v)),
    );
    codes.sort_unstable();
    codes.dedup();
    let mut out = Vec::new();
    for value in codes {
        let code = names::error_code(value);
        let (name, from, source) = if let Some(named) = table.get(value) {
            let sony = SonyName {
                image: named.image.clone(),
                platform: at.platform.clone(),
                firmware: at.firmware.clone(),
                value,
                of: named.of.clone(),
            };
            (named.name.clone(), named.from.clone(), source_of(&sony))
        } else if let Some((name, source)) = chosen.get(&value) {
            (
                name.clone(),
                "a reading of the C".to_string(),
                source.clone(),
            )
        } else {
            continue;
        };
        let places = returned.get(&value).cloned().unwrap_or_default();
        // A code the list does not hold is tied to the function by a reading of where it is
        // returned.
        let tie = (!listed.contains_key(&value))
            .then(|| places.first())
            .flatten()
            .map(|a| atlas_api::Source::Reading {
                corpus: None,
                image: values.module.clone(),
                at: format!("{a:#x}"),
            });
        let elsewhere = others
            .iter()
            .filter(|(p, _)| *p != at.platform)
            .filter_map(|(p, fw)| {
                let there = session.error_tables().get(p, fw)?;
                let other = &there.get(value)?.name;
                (*other != name).then(|| (p.clone(), fw.clone(), other.clone()))
            })
            .collect();
        out.push(atlas_api::ErrorNameProposal {
            code: code.clone(),
            name: name.clone(),
            from,
            returned: places
                .iter()
                .map(|a| atlas_api::Where::Code {
                    module: values.module.clone(),
                    address: *a,
                })
                .collect(),
            listed: listed.contains_key(&value),
            held: listed.get(&value).cloned().flatten(),
            elsewhere,
            edit: atlas_api::Edit::ErrorName {
                function: function.clone(),
                code,
                name,
                source,
                returned: tie,
            },
        });
    }
    out
}

/// A name in Sony's image as atlas-api's source.
pub fn source_of(s: &SonyName) -> atlas_api::Source {
    atlas_api::Source::SonyName {
        image: s.image.clone(),
        platform: s.platform.clone(),
        firmware: s.firmware.clone(),
        value: names::error_code(s.value),
        of: s.of.clone(),
    }
}

/// decision-25: every error name of `doc` (a names file of `platform`) held to the store's
/// table of its source's platform and firmware: what it refuses ([`NOT_SONYS`],
/// [`NOT_IN_IMAGE`], [`OTHER_PLATFORM`]) and what is not verified ([`NOT_VERIFIED`]), every one
/// of them where no store is read: never passed unsaid, never refused for want of a store.
/// Reading-backed names are held to every measured firmware's table on this platform.
pub fn faults(
    doc: &Map<String, Value>,
    tables: &Tables,
    platform: &str,
    firmwares: &[&str],
) -> (Vec<Fault>, Vec<Fault>) {
    let (mut faults, mut unverified) = (Vec::new(), Vec::new());
    for e in names::named_errors(doc) {
        if e.sources.is_empty() {
            for firmware in firmwares
                .iter()
                .copied()
                .chain(firmwares.is_empty().then_some(""))
            {
                match tables.get(platform, firmware) {
                    Some(table) if !table.is_empty() => {
                        if let Some(sony) = table.get(e.value) {
                            faults.push(Fault {
                                arguments: None,
                                at: e.at.clone(),
                                code: NOT_SONYS,
                                message: format!(
                                    "{} is named {} in Sony's image of {platform} {firmware}; \
                                     take that name and its sony-name source",
                                    names::error_code(e.value),
                                    sony.name
                                ),
                            });
                        }
                    }
                    _ => unverified.push(Fault {
                        arguments: None,
                        at: e.at.clone(),
                        code: NOT_VERIFIED,
                        message:
                            "Sony's table is unavailable: the absence of this code is not verified"
                                .to_string(),
                    }),
                }
            }
        }
        for (at, s) in &e.sources {
            let code = names::error_code(e.value);
            if s.platform != platform {
                faults.push(Fault {
                    arguments: None,
                    at: at.clone(),
                    code: OTHER_PLATFORM,
                    message: format!(
                        "{} is named from {}'s image, and this file is {platform}'s: each \
                         platform's header names a code by its own image (decision-25)",
                        e.name, s.platform
                    ),
                });
                continue;
            }
            let table = tables.get(&s.platform, &s.firmware);
            let Some(table) = table.filter(|t| !t.is_empty()) else {
                unverified.push(Fault {
                    arguments: None,
                    at: at.clone(),
                    code: NOT_VERIFIED,
                    message: format!(
                        "{code} {}: not verified: {}",
                        e.name,
                        if tables.store.is_none() {
                            "no store is read (--store, ORBATLAS_STORE or the configuration's \
                             store), and a name in Sony's image is held to the store's assemblies"
                                .to_string()
                        } else {
                            format!(
                                "the store holds no assembly naming error codes of {} {}",
                                s.platform, s.firmware
                            )
                        }
                    ),
                });
                continue;
            };
            let Some(named) = table.get(e.value) else {
                faults.push(Fault {
                    arguments: None,
                    at: at.clone(),
                    code: NOT_IN_IMAGE,
                    message: format!(
                        "no enum of Sony's image of {} {} names {code}",
                        s.platform, s.firmware
                    ),
                });
                continue;
            };
            if named.name != e.name || named.of != s.of || named.image != s.image {
                faults.push(Fault {
                    arguments: None,
                    at: at.clone(),
                    code: NOT_SONYS,
                    message: format!(
                        "Sony's image of {} {} names {code} {} ({}), and the entry {} ({} in {})",
                        s.platform, s.firmware, named.name, named.from, e.name, s.of, s.image
                    ),
                });
            }
        }
    }
    (faults, unverified)
}

/// The library's reading-backed error names, with their original provenance.
pub fn chosen(session: &Session) -> BTreeMap<u32, (String, atlas_api::Source)> {
    let mut out = BTreeMap::new();
    for entry in session.list("functions") {
        for e in entry["errors"].as_array().into_iter().flatten() {
            let (Some(value), Some(name)) = (
                e["code"].as_str().and_then(names::error_value),
                e["name"].as_str(),
            ) else {
                continue;
            };
            for source in e["sources"].as_array().into_iter().flatten() {
                if source["kind"] == "reading"
                    && source["for"]
                        .as_array()
                        .is_some_and(|p| p.iter().any(|p| p == "name"))
                {
                    if let (Some(image), Some(at)) =
                        (source["image"].as_str(), source["at"].as_str())
                    {
                        out.insert(
                            value,
                            (
                                name.to_string(),
                                atlas_api::Source::Reading {
                                    corpus: source["corpus"].as_str().map(str::to_string),
                                    image: image.to_string(),
                                    at: at.to_string(),
                                },
                            ),
                        );
                    }
                }
            }
        }
    }
    out
}
