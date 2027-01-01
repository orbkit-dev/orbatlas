// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How many argument registers an import takes at most (atl-107.87): the measured ceiling of its
//! record in the `core` file of the library that provides it, on the same platform and firmware.
//! What a register past it holds at the call is left over there, and handed to nobody.
//!
//! A ceiling counts only where it is a proof. The one basis there is ([`METHOD`], [`ASSUMES`]) is
//! a proof: a caller compiled against the prototype was seen to leave a register as an earlier call
//! left it, so the function has no such argument. One caller is enough for that, and what no caller
//! was seen to do gives no ceiling. Two that are not measured are named one by one beside it:
//! [`STACK_CHK_FAIL`] and [`STANDARD`]. Everything it does not show is refused ([`bound`]), and then the
//! import may take every register.

use std::collections::BTreeMap;
use std::path::Path;

use atlas_format::layout::{self, Family};
use atlas_format::measured::{read, Bounds, Ceiling, Syscall, Variadic};
use atlas_format::reach::ARGUMENTS;
use serde_json::{Map, Value};

/// The ids ([`layout::method_id`]) of the method and the assumption of the ceilings that count, as
/// the ingest writes them (its `M_CEILING` and `A_CEILING`): a ceiling made in another way, or by
/// that one changed, counts only once it was looked at and its ids are here.
pub const METHOD: &str = "2c65fc1ea967";
pub const ASSUMES: &str = "0045b3288347";

/// The NID of `__stack_chk_fail`, which takes no register as an import whatever its callers show: the
/// lower of its measured ceiling and the ABI's. It is `void __stack_chk_fail(void)` by the platform's
/// ABI, which the compiler calls and no person, giving it nothing, and it does not return. A caller
/// sweep cannot lower its ceiling that far, because the compiler need not clear a register before the
/// call. Beside it and the functions of [`STANDARD`], no import's ceiling is anything but measured.
pub const STACK_CHK_FAIL: &str = "Ou3iL1abvng";

/// The functions of the C standard whose prototype says how many registers they take, by name, with
/// that number: the lower of it and the measured ceiling. ⚠ It is assumed, not measured, that the
/// import of this name is the standard's function (owner, 2026-12-31, and for wcsncpy 2027-01-01).
/// Each is here because a reading needed it, one by one; a name is no rule for the ones like it.
pub const STANDARD: &[(&str, u8)] = &[("strncpy", 3), ("wcsncpy", 3)];

/// Where the `syscall` instruction of a system call's stub is, from the stub's start.
const STUB_SYSCALL: u64 = 10;

/// The ceilings that count, by the providing library and the NID.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ceilings(BTreeMap<String, BTreeMap<String, u8>>);

impl Ceilings {
    /// Those of every library measured in `root`, a platform's root, at `firmware`. An error where a
    /// library's `core` file is not one this orbatlas makes.
    pub fn read(root: &Path, firmware: &str) -> Result<Ceilings, String> {
        let digest = crate::digests::kind_digest(Family::Library, "core");
        let mut out = Ceilings::default();
        for library in layout::libraries(root) {
            let path = layout::file(&layout::library_dir(root, &library), "core");
            let at = |e: String| format!("{}: {e}", path.display());
            let text = std::fs::read_to_string(&path).map_err(|e| at(e.to_string()))?;
            let doc: Value = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
            if doc["digest"].as_str() != Some(digest.as_str()) {
                return Err(at(
                    "not what this orbatlas measures, and the ceilings of its functions are \
                     read here: measure --all"
                        .into(),
                ));
            }
            out.add(&library, &doc, firmware);
        }
        Ok(out)
    }

    /// Those of `library` in `doc`, its `core` file or its whole document, where it is measured at
    /// `firmware`.
    pub fn add(&mut self, library: &str, doc: &Value, firmware: &str) {
        let Some(functions) = doc["functions"].as_object() else {
            return;
        };
        if doc["image"]["firmware"].as_str() != Some(firmware) {
            return;
        }
        let methods = doc["methods"].as_object();
        let found: BTreeMap<String, u8> = functions
            .keys()
            .filter_map(|nid| Some((nid.clone(), bound(functions, nid, methods)?)))
            .collect();
        self.0.insert(library.to_string(), found);
    }

    /// The ceiling of the import `nid` of `library`: 0 for [`STACK_CHK_FAIL`], no more than the
    /// prototype's for one of [`STANDARD`], and else none where nothing measured bounds it.
    pub fn of(&self, library: Option<&str>, nid: &str) -> Option<u8> {
        let library = library?;
        if nid == STACK_CHK_FAIL {
            return Some(0);
        }
        let measured = self.0.get(library).and_then(|l| l.get(nid)).copied();
        let mut standard = STANDARD.iter();
        let standard = standard.find(|(name, _)| atlas_shared::nid(name) == nid);
        let standard = standard.map(|(_, takes)| *takes);
        measured.into_iter().chain(standard).min()
    }
}

/// The ceiling of the function `nid` of `functions`, a library's records, where it is proved: of the
/// one basis, below the registers there are, and from its own callers (one taken over from a wrapper
/// or its callee, `via`, says how that one is called). None where the record says otherwise: a floor
/// above it, a contradiction, another image's function, one that works in two ways by its caller's
/// SDK; and none for a function that may be variadic, whose callers set as many registers as they
/// pass. That is read from a prologue, which a system call's stub does not have, so a stub's counts
/// only where the kernel is known to read no more. A function that passes its registers on is held to
/// both rules at its callee as well, where the library's records have the callee: ⚠ of one that no
/// export is they have nothing, and whether it is variadic is not known. Such a ceiling counts. `methods` is a file's table of its methods, by id.
fn bound(
    functions: &Map<String, Value>,
    nid: &str,
    methods: Option<&Map<String, Value>>,
) -> Option<u8> {
    let record = &functions[nid];
    let bounds: Bounds = read(&record["arity"])?;
    let ceiling: Ceiling = bounds.ceiling?;
    let value = u8::try_from(ceiling.value).ok()?;
    let is = |text: &Option<String>, id: &str| {
        text.as_ref().is_some_and(|t| match methods {
            Some(table) => t == id && table.contains_key(id),
            None => layout::method_id(t) == id,
        })
    };
    let proved = value < ARGUMENTS
        && !ceiling.callers.is_empty()
        && ceiling.via.is_none()
        && is(&ceiling.basis.method, METHOD)
        && is(&ceiling.basis.assumes, ASSUMES);
    let floor = bounds.floor.map_or(0, |f| f.value);
    let gated = record["sdk_gates"]["differs"]
        .as_array()
        .is_some_and(|d| !d.is_empty())
        || !record["sdk_arms"].is_null();
    let contradicts = ["ceiling", "errno_wrapper", "forwarder"].iter().any(|key| {
        record["not_established"][*key]
            .as_str()
            .is_some_and(|t| t.contains("contradiction"))
    });
    if !proved || floor > ceiling.value || gated || contradicts || !record["only_in"].is_null() {
        return None;
    }
    // Whether a record says the function is not variadic.
    let fixed = |record: &Value| read::<Variadic>(&record["variadic"]).is_some_and(|v| !v.value);
    let mut starts = vec![record["address"].as_str()];
    let mut callees = Vec::new();
    for passes_on in ["errno_wrapper", "forwarder"] {
        let callee = &record[passes_on];
        starts.push(callee["callee"].as_str());
        callees.extend(callee["callee_nid"].as_str().and_then(|n| functions.get(n)));
    }
    let starts: Vec<u64> = starts
        .into_iter()
        .flatten()
        .filter_map(atlas_format::conventions::address)
        .collect();
    let syscalls: Vec<Syscall> = match &record["syscalls"] {
        Value::Null => Vec::new(),
        list => read(list)?,
    };
    let stubs_read_no_more = syscalls
        .iter()
        .filter(|s| {
            let at = s.at.as_deref().and_then(atlas_format::conventions::address);
            starts.iter().any(|a| at == Some(a + STUB_SYSCALL))
        })
        .all(|s| s.kernel_arity.flatten().is_some_and(|n| n <= ceiling.value));
    (fixed(record) && callees.into_iter().all(fixed) && stubs_read_no_more).then_some(value)
}
