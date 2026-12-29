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

/// The editor's refusal for an address with no layout evidence.
pub(crate) fn no_proposal(address: u64) -> Refusal {
    Refusal(format!(
        "no measured access touches {address:#x} (ABI-152): nothing to lay a structure over"
    ))
}

/// Why nothing is said of an image's data where no globals scan of it is recorded. A scan that
/// found no access is recorded as one (`atlas_generate::generate::image_for`) and refuses nothing.
fn not_scanned(measured: &Value) -> String {
    format!(
        "no globals scan of {} is recorded in measured/ for {}, so what its code accesses is not \
         known: measure it (ABI-152)",
        measured["image"]["name"].as_str().unwrap_or("this image"),
        measured["library"].as_str().unwrap_or("?")
    )
}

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
    /// The person's structure over it, where there is one: the structure the instance there is of.
    pub structure: Option<String>,
    /// The instance there (ATL-40): its own name, its first byte and how many structures it holds.
    pub instance: Option<Instance>,
    /// The structures of the image's annotations/, each a type a global may be an instance of
    /// (ATL-40): its name, its size and how many fields it has.
    pub structures: Vec<(String, u64, usize)>,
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
    /// Instructions accessing the loaded value, read at runtime (ATL-92), not measured/.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pointer: Vec<crate::pointer_access::Access>,
}

/// An instance of a structure a person laid over the data (ATL-40).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Instance {
    pub name: String,
    pub at: u64,
    pub count: u64,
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
    /// What the library's header declares of it (decision-19): its `extern` line, or why it stays
    /// out. `None` for an import, which its own library's header declares.
    pub header: Option<Result<String, String>>,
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
            header: None,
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
    /// The same measured global accesses Module state reads, over an explicit bounded range.
    /// Unlike `accesses_in`, keep entries with no recorded containing function.
    pub fn data_xrefs(
        &self,
        measured: &Value,
        ask: &atlas_api::DataXrefsAsk,
    ) -> Result<atlas_api::DataXrefs, atlas_api::Refusal> {
        let end = ask.end()?;
        let globals = &measured["globals"];
        if !globals.is_object() {
            return Err(atlas_api::Refusal::NotFound {
                why: format!(
                    "{} records no global-access measurement in this image",
                    ask.library
                ),
            });
        }
        let mut notes: Vec<String> = ["method", "assumes"]
            .into_iter()
            .filter_map(|key| globals[key].as_str().map(str::to_string))
            .collect();
        for undecoded in globals["not_established"]["undecoded"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            notes.push(format!("Scan could not decode {undecoded}"));
        }
        let mut accesses = Vec::new();
        let mut missing_width = 0;
        let mut missing_function = 0;
        for (address, entry) in accesses_touching(globals, ask.address, end) {
            let Some(at) = entry["at"].as_str().and_then(parse_address) else {
                return Err(atlas_api::Refusal::NotFound {
                    why: format!(
                        "global access at {address:#x} has no recorded instruction address"
                    ),
                });
            };
            let function = entry["function"]
                .as_str()
                .and_then(parse_address)
                .map(|start| atlas_api::DataXrefFunction {
                    function: self.function_start_identity(
                        measured,
                        &ask.library,
                        start,
                        ask.image.is_some(),
                    ),
                    start,
                    name: self.function_start_name(measured, start),
                });
            let kind = atlas_api::TouchKind::of_measured(
                entry["access"].as_str().unwrap_or("not recorded"),
            );
            let width = entry["width"].as_u64();
            if width.is_none() && kind != atlas_api::TouchKind::Address {
                missing_width += 1;
            }
            if function.is_none() {
                missing_function += 1;
            }
            accesses.push(atlas_api::DataXref {
                function,
                access: atlas_api::Touch {
                    at,
                    address,
                    width,
                    kind,
                    role: None,
                },
            });
        }
        accesses.sort_by_key(|row| (row.access.at, row.access.address));
        let total = accesses.len();
        accesses.truncate(ask.limit);
        if missing_width > 0 {
            notes.push(format!("{missing_width} accesses have no recorded width; overlap uses their recorded data address only"));
        }
        if missing_function > 0 {
            notes.push(format!(
                "{missing_function} accesses have no containing function recorded"
            ));
        }
        if total > ask.limit {
            notes.push(format!(
                "Showing {} of {total} measured accesses (limit {})",
                accesses.len(),
                ask.limit
            ));
        }
        Ok(atlas_api::DataXrefs {
            library: ask.library.clone(),
            platform: self.selection().platform.clone(),
            firmware: measured["image"]["firmware"]
                .as_str()
                .unwrap_or_default()
                .into(),
            image: measured["image"]["name"]
                .as_str()
                .unwrap_or_default()
                .into(),
            start: ask.address,
            end,
            total,
            accesses,
            notes,
        })
    }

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
        let handed = atlas_format::handed_out::handed_out(measured);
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
                    structure: laid.iter().find(|g| g.at == start).map(|g| g.name.clone()),
                    api: handed.iter().any(|h| h.range == (start, end)),
                })
            })
            .collect()
    }

    /// Where a pointer into `[start, end)` is handed out: a function returns it (ps4-abi ABI-136.9,
    /// [`atlas_format::handed_out`]): an address in the range is taken (`lea`) at an instruction
    /// that is the return-writer of the function it lies in. `Some` with the function's name where
    /// one does; `None` where none is seen.
    pub fn range_hands_out(&self, measured: &Value, start: u64, end: u64) -> Option<String> {
        atlas_format::handed_out::handed_out(measured)
            .into_iter()
            .find(|h| h.range == (start, end))
            .map(|h| self.function_start_name(measured, h.function))
    }

    /// Where moving `[start, end)` to Structures stands (decision-18): the layout measured of what
    /// the function that hands it out returns, the structure of the image laid where its pointer
    /// points, and the API structure names/ binds to that layout already. `None` where nothing hands
    /// it out, or the measurement has no such layout (measured before decision-18).
    pub fn returned_of(&self, start: u64, end: u64) -> Option<atlas_api::Returned> {
        let measured = self.measured();
        let library = self.library().to_string();
        let h = atlas_format::handed_out::handed_out(measured)
            .into_iter()
            .find(|h| {
                h.range == (start, end)
                    && measured["structures"][atlas_format::handed_out::ret_key(&library, &h.nid)]
                        .is_object()
            })?;
        let layout = atlas_format::handed_out::ret_key(&library, &h.nid);
        let unnamed = self.function_entry(&h.nid).is_none() && !self.lib.known.contains_key(&h.nid);
        let structure = self
            .laid_for_move(h.address)
            .and_then(|s| s["name"].as_str().map(str::to_string));
        let moved = self
            .structure_entry(&layout)
            .and_then(|i| self.list("structures")[i]["structure"].as_str())
            .map(str::to_string);
        Some(atlas_api::Returned {
            layout,
            function: atlas_api::FunctionId::base(library, h.nid),
            address: h.address,
            structure,
            moved,
            unnamed,
        })
    }

    /// The structure of the image laid at `address`, one instance of it, as annotations/ writes
    /// it (decision-18), where the image shown is the library's own measurement.
    fn laid_for_move(&self, address: u64) -> Option<Value> {
        let shown = self.shown_measured().ok()?;
        if shown["image"]["sha256"] != self.measured()["image"]["sha256"] {
            return None;
        }
        self.shown_file()?.structure_laid_at(address)
    }

    /// What moving the structure of the image the layout `key` points into takes (decision-18): the
    /// function, the structure's name and the source it was laid with, the address and the lea
    /// that hands it out. Refused, with why, where `key` is no measured return layout, nothing is
    /// laid there, or names/ binds the layout already.
    pub fn moving(&self, key: &str) -> Result<Moving, String> {
        let record = &self.measured()["structures"][key];
        let model = atlas_format::measured::read::<atlas_format::measured::Structure>(record)
            .filter(|s| s.from.ret)
            .ok_or_else(|| format!("{key} is no measured layout of what a function returns"))?;
        let handed = model
            .handed_out
            .as_ref()
            .ok_or_else(|| format!("{key} says nowhere its pointer points"))?;
        let address = parse_address(&handed.address)
            .ok_or_else(|| format!("{key}: {} is no address", handed.address))?;
        if let Some(i) = self.structure_entry(key) {
            return Err(format!(
                "it is in Structures already, as {}",
                self.list("structures")[i]["structure"]
                    .as_str()
                    .unwrap_or("?")
            ));
        }
        let laid = self.laid_for_move(address).ok_or_else(|| {
            format!(
                "no structure of the image is laid at {address:#x}, where the pointer points: \
                 name it as one structure first"
            )
        })?;
        let name = laid["name"].as_str().unwrap_or("").to_string();
        let source = sources_for(&laid, "structure")
            .ok_or_else(|| format!("{name} was laid with no source for its name"))?;
        let nid = model.from.function_nid.clone();
        // Its return type is written on its entry, which hangs on its name: the name its NID hashes
        // from, where one is known and names/ has none yet.
        let function_name = match self.function_entry(&nid) {
            Some(_) => None,
            None => Some(
                self.lib
                    .known
                    .get(&nid)
                    .map(|k| k.name.clone())
                    .ok_or_else(|| {
                        format!("name {nid} first: its return type is written on its entry")
                    })?,
            ),
        };
        Ok(Moving {
            nid,
            function_name,
            name,
            source,
            address,
            at: handed.at.clone(),
        })
    }

    /// The names and types the structure of the image a return layout `key` points into gives
    /// its field at `offset` (decision-18), each with the source it was given with: what a move to
    /// Structures proposes for the field. Empty for an argument's layout, or where nothing is laid.
    pub fn reading_proposals(
        &self,
        key: &str,
        offset: u64,
    ) -> Vec<(String, Option<String>, Value)> {
        let record = &self.measured()["structures"][key];
        let Some(address) = record["handed_out"]["address"]
            .as_str()
            .and_then(parse_address)
            .filter(|_| record["from"]["ret"] == true)
        else {
            return Vec::new();
        };
        let Some(laid) = self.laid_for_move(address) else {
            return Vec::new();
        };
        laid["fields"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|f| f["offset"].as_u64() == Some(offset))
            .filter_map(|f| {
                let name = f["name"].as_str()?.to_string();
                let source = sources_for(f, "name")?;
                let ty = f["type"]
                    .as_str()
                    .filter(|_| sources_for(f, "type").is_some())
                    .map(str::to_string);
                Some((name, ty, source))
            })
            .collect()
    }

    /// The structure name proposed for the return layout `key` (decision-18): the name of the
    /// structure of the image laid where its pointer points, with its source.
    pub fn reading_structure_proposal(&self, key: &str) -> Option<(String, Value)> {
        let record = &self.measured()["structures"][key];
        let address = record["handed_out"]["address"]
            .as_str()
            .and_then(parse_address)
            .filter(|_| record["from"]["ret"] == true)?;
        let laid = self.laid_for_move(address)?;
        Some((
            laid["name"].as_str()?.to_string(),
            sources_for(&laid, "structure")?,
        ))
    }
}

/// What moving an image structure to Structures takes (decision-18), [`Session::moving`].
#[derive(Debug, Clone, PartialEq)]
pub struct Moving {
    pub nid: String,
    /// The name the function is given first, where names/ has none: the one its NID hashes from.
    pub function_name: Option<String>,
    pub name: String,
    /// The source the structure's name was laid with, as annotations/ writes it.
    pub source: Value,
    pub address: u64,
    /// The lea that hands the pointer out.
    pub at: String,
}

/// The first of `entry`'s sources that backs `part`, as a source of only that part.
fn sources_for(entry: &Value, part: &str) -> Option<Value> {
    let mut s = entry["sources"]
        .as_array()?
        .iter()
        .find(|s| {
            s["for"]
                .as_array()
                .is_some_and(|f| f.iter().any(|p| p == part))
        })?
        .clone();
    s["for"] = serde_json::json!([part]);
    Some(s)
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
            .map(|(library, nid)| {
                if library == self.library() {
                    return crate::findings::function_name(self, nid);
                }
                self.with_library(library, |lib| {
                    let firmware = &self.selection().firmware;
                    let complete = std::iter::once(&lib.measured)
                        .chain(lib.older.iter().map(|(_, m)| m))
                        .find(|m| m["image"]["firmware"] == *firmware)?;
                    let arm = self
                        .selection()
                        .arm
                        .filter(|a| {
                            atlas_generate::versions::arms(&complete["functions"][nid]).contains(a)
                        })
                        .unwrap_or_else(|| {
                            atlas_choices::scopes::declared_arm(Some(complete), Some(nid))
                        });
                    let (names, _) =
                        atlas_choices::scopes::resolve(&lib.names, firmware, &|_, _| arm);
                    atlas_choices::entries::Names::functions_of(&names)
                        .into_iter()
                        .find(|e| e.nid() == nid)
                        .map(|e| e.function)
                        .or_else(|| lib.known.get(nid).map(|k| k.name.clone()))
                })
                .flatten()
                .unwrap_or_else(|| nid.to_string())
            });
        export
            .or_else(|| self.label_of(measured, start))
            .unwrap_or_else(|| format!("fn_{start:x}"))
    }

    /// The function `start` of the image `measured` was measured from, by its identity: the
    /// export's NID, else `fn_<start>` (ATL-55.9).
    pub fn function_start_id(&self, measured: &Value, start: u64) -> String {
        let key = format!("{start:#x}");
        measured["globals"]["functions"][&key][0]
            .as_str()
            .and_then(|e| e.split_once(':'))
            .map(|(_, nid)| nid.to_string())
            .unwrap_or_else(|| format!("fn_{start:x}"))
    }

    /// A scan's recorded export owner and image, shared by data xrefs and Module state.
    /// Changing libraries must not reinterpret this address in the owner's base image.
    pub(crate) fn function_start_identity(
        &self,
        measured: &Value,
        library: &str,
        start: u64,
        explicit_image: bool,
    ) -> atlas_api::FunctionId {
        let key = format!("{start:#x}");
        let owner = measured["globals"]["functions"][&key][0]
            .as_str()
            .and_then(|e| e.split_once(':'))
            .map_or(library, |(owner, _)| owner);
        let mut id = atlas_api::FunctionId::base(owner, self.function_start_id(measured, start));
        if explicit_image || owner != library {
            id.image = measured["image"]["name"].as_str().map(str::to_string);
        }
        id
    }

    /// ATL-59.10: every function of `library` (the image shown) whose code touches the global at
    /// `address`, each access with what it does, from measured/'s globals scan: the bytes of the
    /// variable a person laid there, else those the widest access beginning at the address
    /// covers, else the address alone. Each function is listed once, in the order of its first
    /// access; an access kind measured/ does not name is kept unclassified.
    pub fn touches(
        &self,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::Touches, atlas_api::Refusal> {
        let not = |why: String| atlas_api::Refusal::NotFound { why };
        let measured = self.shown_measured().map_err(not)?;
        let globals = &measured["globals"];
        if !globals.is_object() {
            return Err(not(not_scanned(measured)));
        }
        let laid = self
            .shown_file()
            .and_then(|f| f.annotations().ok())
            .and_then(|a| a.global_at(address).cloned());
        let (start, end, extent) = match laid {
            Some(g) => (
                g.at,
                g.at + g.size.max(1),
                atlas_api::Extent::Laid { name: g.name },
            ),
            None => {
                let widest = accesses_touching(globals, address, address + 1)
                    .iter()
                    .filter(|(a, _)| *a == address)
                    .filter_map(|(_, x)| x["width"].as_u64())
                    .max()
                    .unwrap_or(1);
                (address, address + widest, atlas_api::Extent::Accessed)
            }
        };
        let mut found = self.accesses_in(measured, start, end);
        found.sort_by_key(|a| a.at);
        let mut functions: Vec<atlas_api::Toucher> = Vec::new();
        let mut starts: Vec<u64> = Vec::new();
        for a in &found {
            let touch = atlas_api::Touch {
                at: a.at,
                address: a.address,
                width: a.width,
                kind: atlas_api::TouchKind::of_measured(&a.access),
                role: a.role.clone(),
            };
            match starts.iter().position(|s| *s == a.function) {
                Some(k) => functions[k].touches.push(touch),
                None => {
                    starts.push(a.function);
                    functions.push(atlas_api::Toucher {
                        function: self
                            .function_start_identity(measured, library, a.function, false),
                        name: a.name.clone(),
                        touches: vec![touch],
                    });
                }
            }
        }
        // `0x1234 at 0x1240`: the function the scan stopped decoding, and where.
        let undecoded = globals["not_established"]["undecoded"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| {
                let f = u.as_str()?.split_whitespace().next()?;
                Some(self.function_start_identity(measured, library, parse_address(f)?, false))
            })
            .collect();
        Ok(atlas_api::Touches {
            address,
            start,
            end,
            extent,
            functions,
            image: measured["image"]["name"].as_str().unwrap_or("").to_string(),
            undecoded,
            undecoded_unknown: globals["not_established"]
                .get("undecoded")
                .is_some_and(Value::is_null),
        })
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
        self.global_proposal_if_accessed(address)?
            .ok_or_else(|| no_proposal(address))
    }

    /// No proposal only when neither a measured access nor an annotation covers the address.
    /// Missing measurements and unreadable annotations remain failures.
    pub(crate) fn global_proposal_if_accessed(
        &self,
        address: u64,
    ) -> Result<Option<Proposal>, Refusal> {
        let measured = self.shown_measured().map_err(Refusal)?;
        let globals = &measured["globals"];
        if !globals.is_object() {
            return refuse(not_scanned(measured));
        }
        let read = self
            .shown_file()
            .map(|f| {
                let read = f.annotations()?;
                // The decompiler's tolerant reader drops malformed globals, including instances
                // of deleted/malformed structures. Such a drop cannot prove absence: without a
                // resolved size (or address) we cannot even exclude this address from its range.
                let entries = match f.doc.get("globals") {
                    None => 0,
                    Some(Value::Array(entries)) => entries.len(),
                    Some(_) => return Err("global annotations must be a list".into()),
                };
                // Dropped fields can shrink an inferred structure's extent too.
                let fields_resolve = f.doc.get("structures").and_then(Value::as_array)
                    .into_iter().flatten().all(|entry| match entry.get("fields") {
                        None => true,
                        Some(Value::Array(fields)) => read.structures.iter()
                            .find(|s| Some(s.name.as_str()) == entry["name"].as_str())
                            .is_some_and(|s| s.fields.len() == fields.len()),
                        Some(_) => false,
                    });
                if entries != read.globals.len() || read.globals.iter().any(|g| g.size == 0)
                    || !fields_resolve {
                    return Err(format!(
                        "{}: unresolved global annotation: repair its name, address, size or structure",
                        f.path.as_path().display()
                    ));
                }
                Ok(read)
            })
            .transpose()
            .map_err(Refusal)?;
        let laid = read.as_ref().and_then(|a| a.global_at(address).cloned());
        let rests = laid
            .as_ref()
            .and_then(|g| self.shown_file()?.count_rests_on(g.at))
            .map_or_else(String::new, |why| format!(": {why}"));
        let structures = read
            .map(|a| {
                a.structures
                    .into_iter()
                    .map(|s| (s.name, s.size, s.fields.len()))
                    .collect()
            })
            .unwrap_or_default();
        let own = accesses_touching(globals, address, address + 1);
        if own.is_empty() && laid.is_none() {
            return Ok(None);
        }
        let (start, end, from) = match (&laid, candidate(globals, address)) {
            (Some(g), _) => (
                g.at,
                g.at + g.size,
                if g.scalar {
                    format!("the variable {} a person laid there", g.name)
                } else {
                    format!(
                        "{}, {} of the structure {} a person laid there{rests}",
                        g.name,
                        if g.count > 1 {
                            format!("an array of {}", g.count)
                        } else {
                            "an instance".into()
                        },
                        g.structure
                    )
                },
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
        // In an array, the offset is into the element the address lies in (ATL-40).
        let inside = laid
            .as_ref()
            .and_then(|g| g.place(address))
            .map_or(address - start, |(_, o)| o);
        let (offset, width) = match (&field, width) {
            (Some(f), _) => (f.offset, f.size),
            (None, Some(w)) => (inside, w),
            (None, None) => (inside, 1),
        };
        Ok(Some(Proposal {
            address,
            start,
            size: end - start,
            from,
            structure: laid
                .as_ref()
                .filter(|g| !g.scalar)
                .map(|g| g.structure.clone()),
            instance: laid.as_ref().filter(|g| !g.scalar).map(|g| Instance {
                name: g.name.clone(),
                at: g.at,
                count: g.count,
            }),
            structures,
            offset,
            width,
            field_type: field.as_ref().and_then(|f| f.ty.clone()),
            field: field.map(|f| f.name),
            accesses,
            candidate: candidate(globals, address),
            scalar: laid
                .filter(|g| g.scalar && g.at == address)
                .map(|g| (g.name, g.ty)),
            object: None,
            names: Vec::new(),
            pointer: Vec::new(),
        }))
    }

    /// What selecting a data object exported or imported at `address` proposes (ATL-16): its
    /// width, the measured range around an export as [`Self::global_proposal`] gives it where the
    /// measurement records an access, and for an import, the accesses to the words its relocations
    /// fill, which is where the code reads it from.
    pub fn object_proposal(
        &self,
        address: u64,
        mut object: ObjectInfo,
    ) -> Result<Proposal, Refusal> {
        if !object.imported {
            object.header = Some(self.object_header(&object.nid));
        }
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
            instance: None,
            structures: Vec::new(),
            offset: 0,
            width,
            field: None,
            field_type: None,
            accesses,
            candidate: None,
            scalar: None,
            object: Some(object),
            names: Vec::new(),
            pointer: Vec::new(),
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
        self.shown_annotations()?.set_structure(name, Some(size))
    }

    /// A source a person typed for the image structure `name`.
    pub fn type_image_structure_source(&mut self, name: &str, text: &str) -> Result<(), Refusal> {
        let source = names::parse_source(&["structure"], text).map_err(Refusal)?;
        self.shown_annotations()?.source_structure(name, source)
    }

    /// A source a person typed for the scalar's name, or the instance's name and type (and its
    /// structure's name, where nothing backs it yet: ATL-40).
    pub fn type_global_source(&mut self, at: u64, text: &str) -> Result<(), Refusal> {
        let scalar = self
            .shown_file()
            .and_then(|f| f.global_is_scalar(at))
            .unwrap_or(false);
        let parts: &[&str] = if scalar { &["name"] } else { &["name", "type"] };
        let source = names::parse_source(parts, text).map_err(Refusal)?;
        self.shown_annotations()?.source_global(at, source)
    }

    /// The instance at `at` of the image shown (ATL-40): its own name, its structure's, its count.
    pub fn instance(&self, at: u64) -> Option<(String, String, u64)> {
        self.shown_file()?.instance(at)
    }

    /// An instance at `at` of the structure `structure` of the image shown, `count` of them, named
    /// `name` (ATL-40); an empty name removes it. Held to check's rules, the structure's fields to
    /// this instance's measured accesses among them, as it is placed. Whether it stands now.
    pub fn set_global_instance(
        &mut self,
        at: u64,
        structure: &str,
        name: &str,
        count: u64,
    ) -> Result<bool, Refusal> {
        self.shown_annotations()?
            .set_global_instance(at, structure, name, count)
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

    /// The instances of a structure of the image shown's annotations/ proposed at `address`
    /// (ATL-40): for each structure some global is already an instance of, a range holding
    /// `address` at one of its fields' offsets, which nothing a person laid overlaps, and whose
    /// every measured access begins at a field of it, whole inside that field, at an offset and
    /// of a width an access to an instance of it has, from a function that accesses that instance
    /// too; at least two of its fields so accessed. Further such ranges right after it make it an
    /// array. Each with the fact it rests on, taken as an instance named after its structure and
    /// address, sourced by a reading at its first access.
    pub fn instance_proposals(
        &self,
        measured: &Value,
        address: u64,
        pointers: &[crate::pointer_access::Access],
        image: &str,
    ) -> Vec<crate::workbench::global_names::NameProposal> {
        use crate::workbench::global_names::{snake, NameProposal, Takes};
        let Some(Ok(a)) = self.annotations_for(measured) else {
            return Vec::new();
        };
        if a.global_at(address).is_some() {
            return Vec::new();
        }
        // An access as an element sees it: the function, the offset into the element, the width.
        type Seen = (u64, u64, Option<u64>);
        let element_accesses = |start: u64, size: u64| -> Option<Vec<(Seen, Access)>> {
            let mut out = Vec::new();
            for x in self.accesses_in(measured, start, start + size) {
                let last = x.address + x.width.unwrap_or(0);
                if x.address < start || last > start + size {
                    return None;
                }
                out.push(((x.function, x.address - start, x.width), x));
            }
            Some(out)
        };
        let mut out = Vec::new();
        for s in &a.structures {
            let instances: Vec<_> = a
                .globals
                .iter()
                .filter(|g| !g.scalar && g.structure == s.name)
                .collect();
            if instances.is_empty() || s.fields.is_empty() {
                continue;
            }
            // What the instances there are see: each access, element by element.
            let mut known: Vec<(Seen, String)> = Vec::new();
            for g in &instances {
                for k in 0..g.count {
                    let start = g.at + k * s.size;
                    for (seen, _) in element_accesses(start, s.size).unwrap_or_default() {
                        known.push((seen, g.name.clone()));
                    }
                }
            }
            let fits = |start: u64| -> Option<(Vec<Access>, Vec<String>)> {
                if pointers
                    .iter()
                    .any(|p| start < p.global.saturating_add(8) && p.global < start + s.size)
                {
                    return None;
                }
                if a.globals
                    .iter()
                    .any(|g| start < g.at + g.size && g.at < start + s.size)
                {
                    return None;
                }
                let here = element_accesses(start, s.size)?;
                let mut offsets = std::collections::BTreeSet::new();
                let mut whose = std::collections::BTreeSet::new();
                for ((function, offset, width), _) in &here {
                    let field = s.fields.iter().find(|f| f.offset == *offset)?;
                    if width.is_some_and(|w| offset + w > field.offset + field.size) {
                        return None;
                    }
                    let (_, of) = known
                        .iter()
                        .find(|((kf, ko, kw), _)| kf == function && ko == offset && kw == width)?;
                    offsets.insert(*offset);
                    whose.insert(of.clone());
                }
                (offsets.len() >= 2).then(|| {
                    (
                        here.into_iter().map(|(_, x)| x).collect(),
                        whose.into_iter().collect(),
                    )
                })
            };
            for field in &s.fields {
                let Some(start) = address.checked_sub(field.offset) else {
                    continue;
                };
                let Some((accesses, whose)) = fits(start) else {
                    continue;
                };
                let mut count = 1;
                while fits(start + count * s.size).is_some() {
                    count += 1;
                }
                let mut functions: Vec<String> = Vec::new();
                for x in &accesses {
                    if !functions.contains(&x.name) {
                        functions.push(x.name.clone());
                    }
                }
                let shown: Vec<String> = accesses
                    .iter()
                    .map(|x| {
                        format!(
                            "+{:#x} {}",
                            x.offset,
                            x.width.map_or("address".into(), |w| format!("{w} B"))
                        )
                    })
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                let array = if count > 1 {
                    format!(
                        "; the {} ranges of {} bytes after it fit it too: an array of {count}",
                        count - 1,
                        s.size
                    )
                } else {
                    String::new()
                };
                out.push(NameProposal {
                    name: format!("{}_{start:x}", snake(&s.name)),
                    fact: format!(
                        "an instance of {}? accessed at {} by {}, as {} is by the same: every access \
                         begins at a field of {} and stays inside it{array}",
                        s.name,
                        shown.join(", "),
                        functions.join(", "),
                        whose.join(" and "),
                        s.name,
                    ),
                    image: image.to_string(),
                    at: accesses.iter().map(|x| x.at).min().unwrap_or(start),
                    takes: Takes::Instance {
                        at: start,
                        structure: s.name.clone(),
                        count,
                    },
                });
                break;
            }
        }
        out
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

impl Session {
    /// What the library's header declares of the object `nid` it exports (decision-19), by the
    /// generator's own code: its `extern` line, or why it stays out.
    pub fn object_header(&self, nid: &str) -> Result<String, String> {
        let names = self.names();
        let found = names
            .get("objects")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
            .find(|(_, e)| e["nid"].as_str() == Some(nid) && e.get("library").is_none());
        let Some((i, entry)) = found else {
            return Err("no name in names/ yet: a header declares an object by its name".into());
        };
        let path = format!("names/{}.yaml", self.library());
        let sizes = atlas_choices::names::structure_sizes(names, self.measured());
        atlas_generate::generate::object_line(entry, self.measured(), &sizes, &path, i)
    }
}

#[cfg(test)]
mod proposal_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unresolved_globals_refuse_absence_with_repaired_controls() {
        use atlas_choices::annotations as core;

        let dir = atlas_testkit::temp::TempDir::new().unwrap();
        for platform in ["ps4", "ps5"] {
            let measured = json!({
                "library": "libSynthetic",
                "image": {"platform": platform, "firmware": "1.00",
                    "source_path": "/libSynthetic.sprx", "sha256": "0".repeat(64)},
                "functions": {}, "globals": {}
            });
            let mut session = Session::from_parts(
                crate::NamesPath::new(dir.join("names/libSynthetic.yaml")).unwrap(),
                measured,
                None,
            )
            .unwrap()
            .with_annotations(&dir.join("annotations"))
            .unwrap();
            let mut good = session.shown_annotations().unwrap().doc.clone();
            good.insert(
                "globals".into(),
                json!([{
                    "name": "g_synthetic", "at": "0x1234", "type": "struct Synthetic"
                }]),
            );
            good.insert("structures".into(), json!([{
                "id": format!("str_{}", "1".repeat(64)), "name": "Synthetic", "size": 8, "fields": []
            }]));
            let mut cases = Vec::new();
            // Every fallible component in resolve(): identity, structure lookup, count,
            // multiplication and scalar size. These documents can all pass the file reader.
            for (key, values) in [
                ("name", vec![None, Some(json!(7))]),
                ("at", vec![None, Some(json!(7)), Some(json!("invalid"))]),
                ("type", vec![Some(json!(7)), Some(json!("Deleted"))]),
                (
                    "count",
                    vec![
                        Some(json!(0)),
                        Some(json!(-1)),
                        Some(json!("2")),
                        Some(json!(u64::MAX)),
                    ],
                ),
                ("structure", vec![Some(json!("Synthetic"))]),
                (
                    "size",
                    vec![Some(json!(0)), Some(json!(-1)), Some(json!("8"))],
                ),
            ] {
                for value in values {
                    let mut broken = good.clone();
                    let entry = broken["globals"][0].as_object_mut().unwrap();
                    match value {
                        Some(value) => {
                            entry.insert(key.into(), value);
                        }
                        None => {
                            entry.remove(key);
                        }
                    }
                    cases.push((format!("global {key}: {entry:?}"), broken));
                }
            }
            for key in ["name", "size"] {
                for value in [None, Some(json!(0)), Some(json!("invalid"))] {
                    let mut broken = good.clone();
                    let entry = broken["structures"][0].as_object_mut().unwrap();
                    match value {
                        Some(value) => {
                            entry.insert(key.into(), value);
                        }
                        None => {
                            entry.remove(key);
                        }
                    }
                    cases.push((format!("structure {key}: {entry:?}"), broken));
                }
            }
            // Missing IDs fail in read; present, non-string IDs reach the tolerant reader.
            for id in [json!(null), json!(7)] {
                let mut broken = good.clone();
                broken["structures"][0]["id"] = id;
                cases.push(("non-string structure id".into(), broken));
            }
            let mut deleted = good.clone();
            deleted.insert("structures".into(), json!([]));
            cases.push(("deleted structure".into(), deleted));
            let mut no_size = good.clone();
            no_size["globals"][0]
                .as_object_mut()
                .unwrap()
                .remove("type");
            cases.push(("scalar without size".into(), no_size));
            for (key, values) in [
                ("offset", vec![None, Some(json!("0")), Some(json!(-1))]),
                ("size", vec![None, Some(json!("8")), Some(json!(0))]),
                ("name", vec![None, Some(json!(7))]),
            ] {
                for value in values {
                    let mut broken = good.clone();
                    let entry = &mut broken["structures"][0];
                    entry.as_object_mut().unwrap().remove("size");
                    // Keep the first field valid: losing only the second shortens the
                    // inferred extent to four bytes rather than making it zero.
                    entry["fields"] = json!([
                        {"offset": 0, "size": 4, "name": "prefix"},
                        {"offset": 4, "size": 4, "name": "value"}
                    ]);
                    let field = entry["fields"][1].as_object_mut().unwrap();
                    match value {
                        Some(value) => {
                            field.insert(key.into(), value);
                        }
                        None => {
                            field.remove(key);
                        }
                    }
                    cases.push((format!("field {key}: {field:?}"), broken));
                }
            }
            let mut fields_not_a_list = good.clone();
            fields_not_a_list["structures"][0]["fields"] = json!(null);
            cases.push(("malformed fields section".into(), fields_not_a_list));
            for globals in [json!(null), json!([null])] {
                let mut broken = good.clone();
                broken.insert("globals".into(), globals);
                cases.push(("malformed globals section/entry".into(), broken));
            }
            for (case, broken) in cases {
                // Exercise what can actually arrive through read, including migration.
                let text = broken
                    .iter()
                    .map(|(key, value)| format!("{key}: {value}\n"))
                    .collect::<String>();
                session.shown_annotations().unwrap().doc = core::read(&text).unwrap().into();
                for address in [0x1234, 0x1237] {
                    let why = session.global_proposal_if_accessed(address).unwrap_err();
                    assert!(
                        why.0.contains("global annotation"),
                        "{platform} {case}: {why:?}"
                    );
                    assert_eq!(session.global_proposal(address).unwrap_err().0, why.0);
                }
                // Repair the same document. No measured access is needed for a laid global,
                // including a lookup inside it rather than only at its first byte.
                session.shown_annotations().unwrap().doc = good.clone();
                for address in [0x1234, 0x1237] {
                    let proposal = session
                        .global_proposal_if_accessed(address)
                        .unwrap()
                        .unwrap();
                    assert_eq!(proposal.structure.as_deref(), Some("Synthetic"));
                    assert_eq!(proposal.start, 0x1234);
                    assert_eq!(proposal.size, 8);
                    assert_eq!(session.global_proposal(address).unwrap(), proposal);
                }
                session.shown_annotations().unwrap().doc.remove("globals");
                assert!(session
                    .global_proposal_if_accessed(0x1234)
                    .unwrap()
                    .is_none());
            }
        }
    }

    #[test]
    fn absent_proposal_preserves_annotation_failures_with_repaired_control() {
        let dir = atlas_testkit::temp::TempDir::new().unwrap();
        for platform in ["ps4", "ps5"] {
            let measured = json!({
                "library": "libSynthetic",
                "image": {"platform": platform, "firmware": "1.00",
                    "source_path": "/libSynthetic.sprx", "sha256": "0".repeat(64)},
                "functions": {}, "globals": {}
            });
            let mut session = Session::from_parts(
                crate::NamesPath::new(dir.join("names/libSynthetic.yaml")).unwrap(),
                measured,
                None,
            )
            .unwrap()
            .with_annotations(&dir.join("annotations"))
            .unwrap();
            assert!(session
                .global_proposal_if_accessed(0x1234)
                .unwrap()
                .is_none());
            assert!(session
                .global_proposal(0x1234)
                .unwrap_err()
                .0
                .contains("no measured access touches"));
            // A broken binding is a failure even at an address without access or annotation.
            session
                .shown_annotations()
                .unwrap()
                .doc
                .get_mut("image")
                .unwrap()["sha256"] = json!("1".repeat(64));
            let why = session.global_proposal_if_accessed(0x1234).unwrap_err();
            assert!(why.0.contains("is not this image's"), "{why:?}");
            assert_eq!(session.global_proposal(0x1234).unwrap_err().0, why.0);
            session
                .shown_annotations()
                .unwrap()
                .doc
                .get_mut("image")
                .unwrap()["sha256"] = json!("0".repeat(64));
            assert!(session
                .global_proposal_if_accessed(0x1234)
                .unwrap()
                .is_none());
        }
    }
}
