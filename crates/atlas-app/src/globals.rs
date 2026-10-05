// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Global state (ps4-abi ABI-152, ABI-153): what the measurement of the image shown says of an address of
//! its data — the candidate range it lies in and who accesses it — and a person's structure laid
//! over it in annotations/ (ps4-abi decision-38), edited here and held at every edit to check's rules.

use atlas_choices::annotations::accesses_touching;
use atlas_choices::names::{self, parse_address};
use serde::Serialize;
use serde_json::Value;

use crate::{refuse, Refusal, Session};

/// One measured access to an address of a range, as a person reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Access {
    /// The address it begins at, and its offset from the range's first byte.
    pub address: u64,
    pub offset: u64,
    /// In bytes; `None` for an address taken.
    pub width: Option<u64>,
    /// `read`, `write`, `read-write` or `address`.
    pub access: String,
    /// The start of the function it lies in, that function's name, and the instruction.
    pub function: u64,
    pub name: String,
    pub at: u64,
    /// What the compiler made it, where it did: [`atlas_decomp::compiler::STACK_PROTECTOR`], a
    /// read of the guard by its function's stack protector (ATL-24). The code's to say, so
    /// `None` here and set where the code is read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// What selecting an address of the data proposes (ps4-abi ABI-153): the range a structure over it would
/// cover — the person's structure where one covers it, else the measured candidate range it lies
/// in, else the address alone — and the field its accesses begin there, each access listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposal {
    pub address: u64,
    pub start: u64,
    pub size: u64,
    /// Where the range comes from, in words.
    pub from: String,
    /// The person's structure over it, where there is one.
    pub structure: Option<String>,
    /// The field at the address: its offset, the widest access that begins there, and what the
    /// person named it, where they did.
    pub offset: u64,
    pub width: u64,
    pub field: Option<String>,
    pub field_type: Option<String>,
    pub accesses: Vec<Access>,
    /// The measured candidate range that holds the address (ps4-abi ABI-152), inferred from the
    /// accesses around it, where one does.
    pub candidate: Option<(u64, u64)>,
    /// The plain variable a person laid at the address in annotations/: its name and its type.
    pub scalar: Option<(String, Option<String>)>,
    /// The data object exported or imported there (ATL-16), which is named in names/ by its NID.
    pub object: Option<ObjectInfo>,
    /// The names what the code does with it proposes (ATL-29), each with its fact; filled where
    /// the code is read ([`crate::workbench::Workbench::global_names`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<crate::workbench::global_names::NameProposal>,
}

/// A data object an image exports or imports (ATL-16), as a person names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObjectInfo {
    pub nid: String,
    /// An import, not an export of the image shown, and the library it comes from where the
    /// image names one.
    pub imported: bool,
    pub imported_from: Option<String>,
    /// In bytes, where the export's table says.
    pub size: Option<u64>,
    /// Its name as the C prints it, and its type, where a person gave one.
    pub name: String,
    pub ty: Option<String>,
    /// Whether the name is a person's, from names/, and where it comes from, in words.
    pub person: bool,
    pub from: String,
    /// The address a reading of it cites: the export's, or the first data word an import's
    /// relocation fills.
    pub reading_at: u64,
}

impl ObjectInfo {
    /// What [`atlas_decomp::objects::Object`] says of an object, for a person.
    pub fn of(o: &atlas_decomp::objects::Object) -> ObjectInfo {
        ObjectInfo {
            nid: o.nid.clone(),
            imported: o.imported,
            imported_from: o.imported_from.clone(),
            size: o.size,
            name: o.name.clone(),
            ty: o.ty.clone(),
            person: matches!(o.from, atlas_decomp::objects::NameFrom::Names(_)),
            from: o.said().words(),
            reading_at: o.words.first().copied().unwrap_or(o.address),
        }
    }
}

/// One candidate range of module state (ps4-abi ABI-152), as the MODULE STATE list shows it: the range,
/// how many addresses and functions it holds, whether a person laid a structure over it, and
/// whether it is API — a pointer into it that a function returns, so it reaches a caller
/// (ps4-abi ABI-136.9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RangeRow {
    pub start: u64,
    pub end: u64,
    pub addresses: usize,
    pub functions: usize,
    /// The structure or scalar a person laid at its first byte, where there is one.
    pub structure: Option<String>,
    /// It is handed out: a function returns a pointer into it (ps4-abi ABI-136.9).
    pub api: bool,
}

impl Session {
    /// Every measured candidate range of the image shown's module state (ps4-abi ABI-152), in address
    /// order, each marked whether it is API and whether a person laid a structure over it. Empty
    /// where the image records no global state.
    pub fn module_ranges(&self) -> Vec<RangeRow> {
        let Ok(measured) = self.shown_measured() else {
            return Vec::new();
        };
        let globals = &measured["globals"];
        let laid = self
            .shown_file()
            .and_then(|f| f.annotations().ok())
            .map(|a| a.globals)
            .unwrap_or_default();
        globals["candidates"]["ranges"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| {
                let start = parse_address(r["start"].as_str()?)?;
                let end = parse_address(r["end"].as_str()?)?;
                Some(RangeRow {
                    start,
                    end,
                    addresses: r["addresses"].as_u64().unwrap_or(0) as usize,
                    functions: r["functions"].as_array().map_or(0, Vec::len),
                    structure: laid
                        .iter()
                        .find(|g| g.at == start)
                        .map(|g| g.structure.clone()),
                    api: self.range_hands_out(measured, start, end).is_some(),
                })
            })
            .collect()
    }

    /// Where a pointer into `[start, end)` is handed out: a function returns it (ps4-abi ABI-136.9). An
    /// address in the range is taken (`lea`) at an instruction that is the return-writer of the
    /// function it lies in, so the callee returns a pointer into the module's own data. `Some` with
    /// the function's name where one does; `None` where none is seen.
    pub fn range_hands_out(&self, measured: &Value, start: u64, end: u64) -> Option<String> {
        let globals = &measured["globals"];
        for (_, access) in accesses_touching(globals, start, end) {
            if access["access"].as_str() != Some("address") {
                continue;
            }
            let (Some(function), Some(at)) = (
                access["function"].as_str().and_then(parse_address),
                access["at"].as_str().and_then(parse_address),
            ) else {
                continue;
            };
            let key = format!("{function:#x}");
            for export in globals["functions"][&key].as_array().into_iter().flatten() {
                let Some(nid) = export.as_str().and_then(|e| e.split_once(':')) else {
                    continue;
                };
                let returns = &measured["functions"][nid.1]["returns"];
                let returned = returns.as_array().into_iter().flatten().any(|r| {
                    r["by"].as_str() == Some("instruction")
                        && r["at"].as_str().and_then(parse_address) == Some(at)
                });
                if returned {
                    return Some(self.function_start_name(measured, function));
                }
            }
        }
        None
    }
}

/// A candidate range of `globals` (ps4-abi ABI-152) that holds `address`.
fn candidate(globals: &Value, address: u64) -> Option<(u64, u64)> {
    globals["candidates"]["ranges"]
        .as_array()?
        .iter()
        .filter_map(|r| {
            Some((
                parse_address(r["start"].as_str()?)?,
                parse_address(r["end"].as_str()?)?,
            ))
        })
        .find(|(s, e)| *s <= address && address < *e)
}

impl Session {
    /// The name of the function that starts at `start` in the image `measured` was measured from:
    /// an export's by names/, else ps4libdoc's, else a person's label, else `fn_<address>`.
    pub fn function_start_name(&self, measured: &Value, start: u64) -> String {
        let key = format!("{start:#x}");
        let export = measured["globals"]["functions"][&key][0]
            .as_str()
            .and_then(|e| e.split_once(':'))
            .map(|(_, nid)| crate::findings::function_name(self, nid));
        export
            .or_else(|| self.labels_of(measured).get(&start).cloned())
            .unwrap_or_else(|| format!("fn_{start:x}"))
    }

    /// Every measured access touching `[start, end)` of the image `measured` was measured from.
    pub fn accesses_in(&self, measured: &Value, start: u64, end: u64) -> Vec<Access> {
        accesses_touching(&measured["globals"], start, end)
            .into_iter()
            .filter_map(|(address, a)| {
                let function = a["function"].as_str().and_then(parse_address)?;
                Some(Access {
                    address,
                    offset: address.saturating_sub(start),
                    width: a["width"].as_u64(),
                    access: a["access"].as_str().unwrap_or("").to_string(),
                    function,
                    name: self.function_start_name(measured, function),
                    at: a["at"].as_str().and_then(parse_address)?,
                    role: None,
                })
            })
            .collect()
    }

    /// What selecting `address` of the image shown's data proposes: see [`Proposal`]. Refused
    /// where the measurement records no access to it (ps4-abi ABI-152).
    pub fn global_proposal(&self, address: u64) -> Result<Proposal, Refusal> {
        let measured = self.shown_measured().map_err(Refusal)?;
        let globals = &measured["globals"];
        if !globals.is_object() {
            return refuse(format!(
                "measured/{}.json records no global state: regenerate it (ABI-152)",
                measured["library"].as_str().unwrap_or("?")
            ));
        }
        let laid = self
            .shown_file()
            .and_then(|f| f.annotations().ok())
            .and_then(|a| a.global_at(address).cloned());
        let own = accesses_touching(globals, address, address + 1);
        if own.is_empty() && laid.is_none() {
            return refuse(format!(
                "no measured access touches {address:#x} (ABI-152): nothing to lay a structure \
                 over"
            ));
        }
        let (start, end, from) = match (&laid, candidate(globals, address)) {
            (Some(g), _) => (
                g.at,
                g.at + g.size,
                format!("the structure {} a person laid there", g.structure),
            ),
            (None, Some((s, e))) => (
                s,
                e,
                format!(
                    "the candidate range [{s:#x}, {e:#x}) of measured/ (ABI-152): a proposal, \
                     never a structure"
                ),
            ),
            (None, None) => {
                let widest = own
                    .iter()
                    .filter(|(a, _)| *a == address)
                    .filter_map(|(_, x)| x["width"].as_u64())
                    .max()
                    .unwrap_or(1);
                (
                    address,
                    address + widest,
                    "the address alone: no candidate range holds it".to_string(),
                )
            }
        };
        let accesses = self.accesses_in(measured, start, end);
        // The field an access begins at `address` would name: the widest such access, where one
        // begins there (ps4-abi decision-21); else the field the person laid over it.
        let width = accesses
            .iter()
            .filter(|a| a.address == address)
            .filter_map(|a| a.width)
            .max();
        let field = laid.as_ref().and_then(|g| g.field_at(address).cloned());
        let (offset, width) = match (&field, width) {
            (Some(f), _) => (f.offset, f.size),
            (None, Some(w)) => (address - start, w),
            (None, None) => (address - start, 1),
        };
        Ok(Proposal {
            address,
            start,
            size: end - start,
            from,
            structure: laid
                .as_ref()
                .filter(|g| !g.scalar)
                .map(|g| g.structure.clone()),
            offset,
            width,
            field_type: field.as_ref().and_then(|f| f.ty.clone()),
            field: field.map(|f| f.name),
            accesses,
            candidate: candidate(globals, address),
            scalar: laid
                .filter(|g| g.scalar && g.at == address)
                .map(|g| (g.structure, g.ty)),
            object: None,
            names: Vec::new(),
        })
    }

    /// What selecting a data object exported or imported at `address` proposes (ATL-16): its
    /// width, the measured range around an export as [`Self::global_proposal`] gives it where the
    /// measurement records an access, and for an import, the accesses to the words its relocations
    /// fill, which is where the code reads it from.
    pub fn object_proposal(&self, address: u64, object: ObjectInfo) -> Result<Proposal, Refusal> {
        let width = object.size.unwrap_or(8);
        if !object.imported {
            if let Ok(mut p) = self.global_proposal(address) {
                p.width = object.size.unwrap_or(p.width);
                p.object = Some(object);
                return Ok(p);
            }
        }
        let measured = self.shown_measured().map_err(Refusal)?;
        let accesses = if object.imported {
            self.accesses_in(measured, object.reading_at, object.reading_at + 8)
        } else {
            self.accesses_in(measured, address, address + width)
        };
        let from = match (object.imported, &object.imported_from) {
            (true, Some(l)) => {
                format!("an import from {l}: it lies in that library, not in this image")
            }
            (true, None) => "an import: it lies in another library, not in this image".into(),
            (false, _) => "the object alone: no measured access touches it".to_string(),
        };
        Ok(Proposal {
            address,
            start: address,
            size: width,
            from,
            structure: None,
            offset: 0,
            width,
            field: None,
            field_type: None,
            accesses,
            candidate: None,
            scalar: None,
            object: Some(object),
            names: Vec::new(),
        })
    }

    /// A person's name and type (`None`: no type) for the data object `nid` (ATL-16): exported
    /// by the image shown where `library` is `None`, else imported from `library`, each backed by
    /// `source`. Written to this library's names/, keyed by its NID, and held to check's rules as
    /// it is typed, as one edit. An empty name removes it. Whether one stands now.
    pub fn set_object(
        &mut self,
        nid: &str,
        library: Option<&str>,
        name: &str,
        ty: Option<&str>,
        source: Value,
    ) -> Result<bool, Refusal> {
        self.checked(|s| {
            let names = &mut s.lib.names;
            let stands = names::set_object(names, nid, library, "name", name, source.clone())
                .map_err(Refusal)?;
            if stands {
                names::set_object(names, nid, library, "type", ty.unwrap_or(""), source)
                    .map_err(Refusal)?;
            }
            s.lib.touch();
            Ok(stands)
        })
    }

    /// The structure a person laid at `at` of the image shown: its name and its size.
    pub fn global(&self, at: u64) -> Option<(String, u64)> {
        self.shown_file()?.global(at)
    }

    /// The structure over `[at, at + size)` of the image shown named `name`, or renamed and its
    /// range set; an empty name removes it. Held to check's rules, the measured accesses of its
    /// range among them (ps4-abi ABI-152), as it is typed. Whether it stands now.
    pub fn set_global(&mut self, at: u64, size: u64, name: &str) -> Result<bool, Refusal> {
        self.shown_annotations()?.set_global(at, size, name)
    }

    /// A plain scalar global over `[at, at + size)` named `name`, its type `ty` where given
    /// (ps4-abi ABI-136.9): one value, no fields. An empty name removes it. Whether one stands now.
    pub fn set_global_scalar(
        &mut self,
        at: u64,
        size: u64,
        name: &str,
        ty: Option<&str>,
    ) -> Result<bool, Refusal> {
        self.shown_annotations()?
            .set_global_scalar(at, size, name, ty)
    }

    /// The scalar a person laid at `at` of the image shown: its name and its type.
    pub fn global_scalar(&self, at: u64) -> Option<(String, Option<String>)> {
        self.shown_file()?.global_scalar(at)
    }

    /// The scalar at `at` (`size` bytes): its name or its type (`part`) set to `text`, the other
    /// kept (ps4-abi ABI-136.9). A type is given to a named scalar; an empty name removes it, an empty
    /// type the type. Whether a scalar stands now.
    pub fn set_global_scalar_part(
        &mut self,
        at: u64,
        size: u64,
        part: crate::Part,
        text: &str,
    ) -> Result<bool, Refusal> {
        let now = self.global_scalar(at);
        match part {
            crate::Part::Name => {
                let ty = now.and_then(|(_, t)| t);
                self.set_global_scalar(at, size, text, ty.as_deref())
            }
            crate::Part::Type => {
                let Some((name, _)) = now else {
                    return refuse("a type is given to a named scalar: name it first");
                };
                let ty = Some(text.trim()).filter(|t| !t.is_empty());
                self.set_global_scalar(at, size, &name, ty)
            }
            crate::Part::Offset => refuse("a scalar is one value at its address: it has no offset"),
        }
    }

    /// A source a person typed for the scalar's name or type.
    pub fn type_global_scalar_source(
        &mut self,
        at: u64,
        part: crate::Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let part = if part == crate::Part::Type {
            "type"
        } else {
            "name"
        };
        let source = names::parse_source(&[part], text).map_err(Refusal)?;
        self.shown_annotations()?.source_global(at, source)
    }

    /// A structure of the image shown, `size` bytes, a type a local may take (ps4-abi ABI-166).
    pub fn set_image_structure(&mut self, name: &str, size: u64) -> Result<(), Refusal> {
        self.shown_annotations()?.set_structure(name, size)
    }

    /// A source a person typed for the image structure `name`.
    pub fn type_image_structure_source(&mut self, name: &str, text: &str) -> Result<(), Refusal> {
        let source = names::parse_source(&["structure"], text).map_err(Refusal)?;
        self.shown_annotations()?.source_structure(name, source)
    }

    /// A source a person typed for the structure's or scalar's name.
    pub fn type_global_source(&mut self, at: u64, text: &str) -> Result<(), Refusal> {
        let scalar = self
            .shown_file()
            .and_then(|f| f.global_is_scalar(at))
            .unwrap_or(false);
        let for_ = if scalar { "name" } else { "structure" };
        let source = names::parse_source(&[for_], text).map_err(Refusal)?;
        self.shown_annotations()?.source_global(at, source)
    }

    /// The name and the type of the field at `offset` of the structure at `at`.
    pub fn global_field(&self, at: u64, offset: u64) -> Option<(String, Option<String>)> {
        self.shown_file()?.global_field(at, offset)
    }

    /// The field at `offset` (`size` bytes) of the structure at `at`, its `part` (`Part::Name`
    /// or `Part::Type`) set to `text`. Held to check's rules as it is typed: a field begins where
    /// an access began, and no access crosses it (ps4-abi decision-21). Whether it stands now.
    pub fn set_global_field(
        &mut self,
        at: u64,
        offset: u64,
        size: u64,
        part: crate::Part,
        text: &str,
    ) -> Result<bool, Refusal> {
        let part = match part {
            crate::Part::Name => "name",
            crate::Part::Type => "type",
            crate::Part::Offset => {
                return refuse("a field is keyed by its offset, which an access gives")
            }
        };
        self.shown_annotations()?
            .set_global_field(at, offset, size, part, text)
    }

    /// A source a person typed for the field's `part`.
    pub fn type_global_field_source(
        &mut self,
        at: u64,
        offset: u64,
        part: crate::Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let part = if part == crate::Part::Type {
            "type"
        } else {
            "name"
        };
        let source = names::parse_source(&[part], text).map_err(Refusal)?;
        self.shown_annotations()?
            .source_global_field(at, offset, source)
    }

    /// The source a global's prompt offers: a reading of the image at the first instruction that
    /// accesses `address`, else at the address.
    pub fn global_reading(&self, address: u64) -> String {
        let first = self.shown_measured().ok().and_then(|m| {
            accesses_touching(&m["globals"], address, address + 1)
                .into_iter()
                .filter_map(|(_, a)| a["at"].as_str().and_then(parse_address))
                .min()
        });
        self.label_reading(first.unwrap_or(address))
    }
}
