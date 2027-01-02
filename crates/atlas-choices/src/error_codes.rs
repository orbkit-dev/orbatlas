// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Sony's error codes by their names, read from the person's own store at run time (ATL-90): every
//! enum named `ErrorCode` of every CIL assembly of a firmware's shell libraries ([`LIBRARY_DIRS`],
//! each `*.dll.sprx` an ELF with an assembly embedded, read by [`crate::cil`]), each member an SCE
//! error code ([`is_code`]). One name per value, by a fixed precedence ([`FIRST`], then the
//! assemblies in their paths' order and each one's members in its own); a value other enums name
//! otherwise keeps those names as `also`. The C shows a constant that is one by its name
//! (atlas-decomp's `c`), display only; the errors and return type steps propose the name of each
//! code a function returns, and `check` holds a name names/ records to it (decision-25).
//!
//! ⚠ The table lives only in the person's store and in memory: nothing of it is written to a
//! repository, a recording or an output, but the one name a person takes for a code a function
//! returns, with its source (decision-25). A store with no assembly gives an empty table, and the
//! C is as it was. [`ErrorCodes::read`] reads only below the firmware directory it is given.

use std::collections::BTreeMap;
use std::path::Path;

use crate::cil::{self, Constant, Integer};

/// Where a firmware's shell assemblies lie, under its directory of the store: PS4's and PS5's.
pub const LIBRARY_DIRS: &[&str] = &["system/common/lib", "system_ex/common_ex/lib"];

/// The enums whose names come first, in this order: the shell's own table, then the system
/// library's. Every other enum named `ErrorCode` follows, by its assembly's path, then its own
/// order.
pub const FIRST: &[&str] = &[
    "Sce.Vsh.Common.ErrorCode",
    "Sce.PlayStation.Orbis.Sys.ErrorCode",
];

/// The name of the enums read.
pub const ENUM: &str = "ErrorCode";

/// Whether a member is an SCE error code: a value with the top bit set, a name of `SCE_`. A
/// wrapper's own enum counting from 0, and another vendor's, are not.
pub fn is_code(value: u32, name: &str) -> bool {
    value & 0x8000_0000 != 0 && name.starts_with("SCE_")
}

/// Whether a constant `name` of the bits `value` has the form of an SCE error code, whatever its type
/// is called: a name of `SCE_` with `_ERROR`, and the top bit of 32 set, also where a wider integer
/// holds the word. The top bit alone is no sign of one: a flag or a colour has it too.
pub fn has_the_form_of_an_error(name: &str, value: u64, integer: Integer) -> bool {
    let word = match integer.bytes {
        4 => Some(value as u32),
        8 => i32::try_from(value as i64)
            .map(|n| n as u32)
            .or_else(|_| u32::try_from(value))
            .ok(),
        _ => None,
    };
    word.is_some_and(|w| is_code(w, name)) && name.contains("_ERROR")
}

/// One code's name and where it was read; the other names other enums give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    /// The enum and the assembly, `Sce.Vsh.Common.ErrorCode in system/common/lib/Sce.Vsh.dll.sprx`.
    pub from: String,
    /// The enum alone, `Sce.Vsh.Common.ErrorCode`, and the assembly alone, by its path under the
    /// firmware's directory: what a name's source in names/ records (decision-25).
    /// Empty for a reading-backed name supplied by the app (ATL-58); `from` then cites that
    /// reading, and `image` is empty because no assembly backs the name.
    pub of: String,
    pub image: String,
    /// Every other name of the value, each with where it was read first, in precedence order.
    pub also: Vec<(String, String)>,
}

/// The codes of one firmware's store, by value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrorCodes {
    pub codes: BTreeMap<u32, Named>,
    /// The assemblies read, by their path under the firmware's directory, and how many codes each
    /// gave.
    pub read: Vec<(String, usize)>,
}

impl ErrorCodes {
    /// The name of `value`, where it is a code.
    pub fn get(&self, value: u32) -> Option<&Named> {
        self.codes.get(&value)
    }

    pub fn is_empty(&self) -> bool {
        self.codes.is_empty()
    }

    /// The table of `assemblies`, each its path as shown and its constants, in the paths' order.
    pub fn of(assemblies: &[(String, Vec<Constant>)]) -> ErrorCodes {
        // (rank, assembly, member) orders every name of a value.
        type Order = (usize, usize, usize);
        // A name, and where it was read: the enum and the assembly.
        type Read = (Order, String, (String, String));
        let mut all: BTreeMap<u32, Vec<Read>> = BTreeMap::new();
        let mut read = Vec::new();
        for (a, (path, constants)) in assemblies.iter().enumerate() {
            let mut n = 0;
            for (m, c) in constants.iter().enumerate() {
                let Some(value) = code_of(c) else {
                    continue;
                };
                let ty = c.full_type();
                let rank = FIRST.iter().position(|f| *f == ty).unwrap_or(FIRST.len());
                all.entry(value).or_default().push((
                    (rank, a, m),
                    c.name.clone(),
                    (ty, path.clone()),
                ));
                n += 1;
            }
            read.push((path.clone(), n));
        }
        let codes = all
            .into_iter()
            .map(|(value, mut names)| {
                names.sort();
                let mut names = names.into_iter().map(|(_, n, f)| (n, f));
                let (name, (of, image)) = names.next().expect("a value has a name");
                let mut also: Vec<(String, String)> = Vec::new();
                for (n, (ty, path)) in names {
                    if n != name && !also.iter().any(|(a, _)| *a == n) {
                        also.push((n, format!("{ty} in {path}")));
                    }
                }
                let from = format!("{of} in {image}");
                (
                    value,
                    Named {
                        name,
                        from,
                        of,
                        image,
                        also,
                    },
                )
            })
            .collect();
        ErrorCodes { codes, read }
    }

    /// The table of the firmware whose modules lie in `firmware` (`<store>/<platform>/firmware/<fw>`):
    /// every `*.dll.sprx` of [`LIBRARY_DIRS`] there, in their paths' order. An assembly that holds no
    /// metadata this reader reads gives nothing; a firmware with none, an empty table.
    pub fn read(firmware: &Path) -> ErrorCodes {
        ErrorCodes::of(&assemblies(firmware))
    }
}

/// The code that `c` names, where it is a member of an enum named [`ENUM`] and a code.
pub fn code_of(c: &Constant) -> Option<u32> {
    let value = c.word().filter(|_| c.type_name == ENUM)?;
    is_code(value, &c.name).then_some(value)
}

/// Every assembly of [`LIBRARY_DIRS`] below `firmware`, by its path there, with its constants: none
/// where it holds no metadata that is read.
pub fn assemblies(firmware: &Path) -> Vec<(String, Vec<Constant>)> {
    let mut paths = Vec::new();
    for dir in LIBRARY_DIRS {
        let Ok(entries) = std::fs::read_dir(firmware.join(dir)) else {
            continue;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.ends_with(".dll.sprx") {
                paths.push(format!("{dir}/{name}"));
            }
        }
    }
    paths.sort();
    paths
        .into_iter()
        .filter_map(|p| {
            let bytes = std::fs::read(firmware.join(&p)).ok()?;
            Some((p, cil::constants(&bytes).unwrap_or_default()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn constant(namespace: &str, type_name: &str, name: &str, value: u32) -> Constant {
        Constant {
            namespace: namespace.into(),
            type_name: type_name.into(),
            outer: String::new(),
            name: name.into(),
            value: value.into(),
            integer: Integer::of_name("uint32_t").unwrap(),
        }
    }

    /// ATL-90: a value two enums name differently reads by the shell's own table's name, the
    /// other kept as `also`, whatever order the assemblies come in; a value only a later enum
    /// names reads by it. The controls: a member that is no SCE code (a value of the top bit
    /// clear, a name not of `SCE_`) and an enum of another name give nothing.
    #[test]
    fn one_name_per_value_by_the_fixed_precedence() {
        let other = (
            "a/Sce.Tiny.Other.dll.sprx".to_string(),
            vec![
                constant(
                    "Sce.Tiny.Other",
                    "ErrorCode",
                    "SCE_TINY_OTHER_ONE",
                    0x80ff_0001,
                ),
                constant(
                    "Sce.Tiny.Other",
                    "ErrorCode",
                    "SCE_TINY_ONLY_HERE",
                    0x80ff_0003,
                ),
                constant("Sce.Tiny.Other", "ErrorCode", "SCE_TINY_SMALL", 1),
                constant("Tiny.Wrapper", "ErrorCode", "WRAPPER_FAILED", 0x80ff_0004),
                constant("Sce.Tiny.Other", "Status", "SCE_TINY_STATUS", 0x80ff_0005),
            ],
        );
        let shell = (
            "b/Sce.Vsh.dll.sprx".to_string(),
            vec![constant(
                "Sce.Vsh.Common",
                "ErrorCode",
                "SCE_TINY_ERROR_ONE",
                0x80ff_0001,
            )],
        );
        let t = ErrorCodes::of(&[other.clone(), shell.clone()]);
        let one = t.get(0x80ff_0001).expect("named");
        assert_eq!("SCE_TINY_ERROR_ONE", one.name);
        assert_eq!("Sce.Vsh.Common.ErrorCode in b/Sce.Vsh.dll.sprx", one.from);
        assert_eq!(
            vec![(
                "SCE_TINY_OTHER_ONE".to_string(),
                "Sce.Tiny.Other.ErrorCode in a/Sce.Tiny.Other.dll.sprx".to_string()
            )],
            one.also
        );
        assert_eq!(
            "SCE_TINY_ONLY_HERE",
            t.get(0x80ff_0003).expect("named").name
        );
        for v in [1, 0x80ff_0004, 0x80ff_0005] {
            assert_eq!(None, t.get(v), "{v:#x}");
        }
        // The control on the order: the assemblies the other way round name the value the same.
        assert_eq!(t.codes, ErrorCodes::of(&[shell, other.clone()]).codes);
        // Of two enums neither first, the earlier assembly's name.
        let later = (
            "c/Sce.Tiny.Later.dll.sprx".to_string(),
            vec![constant(
                "Sce.Tiny.Later",
                "ErrorCode",
                "SCE_TINY_LATER_ONE",
                0x80ff_0001,
            )],
        );
        let t = ErrorCodes::of(&[other, later]);
        assert_eq!(
            "SCE_TINY_OTHER_ONE",
            t.get(0x80ff_0001).expect("named").name
        );
    }
}
