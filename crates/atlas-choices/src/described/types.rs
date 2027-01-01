// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Types: a names/ spelling as decomp's C parser reads it, and the typedefs it keeps.

use super::*;

/// decomp's core type names (sleigh_arch.cc), which a parameter may not be named.
pub const CORE: &[&str] = &[
    "void",
    "bool",
    "uint1",
    "uint2",
    "uint4",
    "uint8",
    "int1",
    "int2",
    "int4",
    "int8",
    "float4",
    "float8",
    "float10",
    "float16",
    "xunknown1",
    "xunknown2",
    "xunknown4",
    "xunknown8",
    "code",
    "char",
    "wchar2",
    "wchar4",
];

/// C spellings on this LP64 target, and decomp's name for each. POSIX widths follow
/// the pinned FreeBSD `sys/sys/_types.h`, rather than the build host's typedefs.
pub const SCALARS: &[(&str, &str)] = &[
    ("void", "void"),
    ("bool", "bool"),
    ("_Bool", "bool"),
    ("char", "char"),
    ("signed char", "int1"),
    ("int8_t", "int1"),
    ("unsigned char", "uint1"),
    ("uint8_t", "uint1"),
    ("u_char", "uint1"),
    ("short", "int2"),
    ("short int", "int2"),
    ("int16_t", "int2"),
    ("unsigned short", "uint2"),
    ("uint16_t", "uint2"),
    ("u_short", "uint2"),
    ("char16_t", "wchar2"),
    ("wchar_t", "wchar4"),
    ("int", "int4"),
    ("signed", "int4"),
    ("signed int", "int4"),
    ("int32_t", "int4"),
    ("pid_t", "int4"),
    ("unsigned", "uint4"),
    ("unsigned int", "uint4"),
    ("uint32_t", "uint4"),
    ("mode_t", "uint2"),
    ("u_int", "uint4"),
    ("long", "int8"),
    ("long int", "int8"),
    ("long long", "int8"),
    ("int64_t", "int8"),
    ("ssize_t", "int8"),
    ("off_t", "int8"),
    ("intptr_t", "int8"),
    ("ptrdiff_t", "int8"),
    ("unsigned long", "uint8"),
    ("unsigned long long", "uint8"),
    ("uint64_t", "uint8"),
    ("size_t", "uint8"),
    ("uintptr_t", "uint8"),
    ("u_long", "uint8"),
    ("float", "float4"),
    ("double", "float8"),
];

/// A C scalar's target size, from the same mapping sent to decomp.
pub(crate) fn scalar_size(spelling: &str) -> Option<u64> {
    let (_, name) = SCALARS.iter().find(|(c, _)| *c == spelling)?;
    match core(name)?.shape {
        Shape::Core { size } => size,
        _ => None,
    }
}

/// Why `spelling` is no type for the white space or control character it holds (atl-107.75): a space
/// is the only one a type has. The one rule for the checks of names/ and annotations/, the reader of
/// function pointers and the decompiler's mapping: a type goes as it is written into a header, a
/// manual page's one line and what the decompiler is told, a line a command.
pub fn spacing_fault(spelling: &str) -> Option<&'static str> {
    spelling
        .chars()
        .any(|c| c != ' ' && (c.is_whitespace() || c.is_control()))
        .then_some(
            "a tab, a line break or another control character has no place in a type: write a space",
        )
}

/// [`spacing_fault`] of `spelling` as an error that shows the text, the character escaped.
pub fn spaced(spelling: &str) -> Result<(), String> {
    match spacing_fault(spelling) {
        None => Ok(()),
        Some(why) => Err(format!("{spelling:?}: {why}")),
    }
}

/// A spelling decomp takes as it is, or with a substitution to list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    pub text: String,
    /// The form decomp takes in its place, `struct stat * → void *`.
    pub substituted: Option<String>,
    /// The type decomp is told nothing of, where the form is not the one the spelling is known
    /// by: the spelling itself, or a type inside its signature.
    pub unknown: Option<String>,
}

/// The one form decomp takes a function pointer in, libc's and a person's alike: a pointer to its
/// `code`, as deep as the spelling says. decomp keeps no signature behind it.
pub fn code_pointer(f: &FunctionPointer) -> String {
    format!("code {}", "*".repeat(f.depth))
}

pub fn words(spelling: &str) -> String {
    spelling
        .replace('*', " * ")
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "__restrict"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// C's fixed-width, size and POSIX typedefs, told under their own names, each a typedef
/// of its core type ([`kept_typedefs`], ps4-abi ABI-166): the C reads `size_t len`, not `uint8 len`.
pub const KEPT: &[&str] = &[
    "int8_t",
    "uint8_t",
    "int16_t",
    "uint16_t",
    "int32_t",
    "uint32_t",
    "int64_t",
    "uint64_t",
    "size_t",
    "ssize_t",
    "intptr_t",
    "uintptr_t",
    "ptrdiff_t",
    "pid_t",
    "off_t",
    "mode_t",
];

/// The commands that give decomp each [`KEPT`] typedef, sent before any type names one.
pub fn kept_typedefs() -> Vec<String> {
    KEPT.iter()
        .filter_map(|n| {
            let core = SCALARS.iter().find(|(c, _)| c == n)?.1;
            Some(format!("parse line typedef {core} {n};"))
        })
        .collect()
}

/// A [`KEPT`] typedef's core type in decomp: its size.
pub fn kept_core(name: &str) -> Option<&'static str> {
    KEPT.contains(&name)
        .then(|| SCALARS.iter().find(|(c, _)| *c == name).map(|(_, d)| *d))
        .flatten()
}

/// `spelling` in decomp's type system, `structs` being the structures already sent; the error says
/// why it has none (see the module's comment). A [`KEPT`] typedef keeps its name (ps4-abi ABI-166); an array
/// is the pointer it decays to, as a parameter's is ([`local_type`] keeps inline storage).
pub fn decomp_type(spelling: &str, structs: &BTreeSet<String>) -> Result<Mapped, String> {
    decomp_type_as(spelling, structs, true)
}

/// As [`decomp_type`], with `keep` false the mapping before ps4-abi ABI-166: every typedef its core type.
pub fn decomp_type_as(
    spelling: &str,
    structs: &BTreeSet<String>,
    keep: bool,
) -> Result<Mapped, String> {
    spaced(spelling)?;
    let original = spelling.trim();
    let substitute = |text: String| Mapped {
        substituted: Some(format!("{original} → {text}")),
        unknown: Some(original.to_string()),
        text,
    };
    if has_signature(original) {
        let Ok(f) = FunctionPointer::read(original) else {
            return Ok(substitute("void *".into()));
        };
        return Ok(Mapped {
            unknown: f
                .types
                .iter()
                .find(|t| !decomp_type_as(t, structs, keep).is_ok_and(|m| m.unknown.is_none()))
                .cloned(),
            ..substitute(code_pointer(&f))
        });
    }
    // An array parameter is the pointer it decays to.
    if let Some(open) = original.find('[') {
        if array_of_incomplete(original, structs) {
            return Ok(substitute("void *".into()));
        }
        let base = decomp_type_as(&format!("{} *", &original[..open]), structs, keep)?;
        return Ok(Mapped {
            substituted: Some(format!("{original} → {}", base.text)),
            ..base
        });
    }
    let text = words(original);
    let stars = text.matches('*').count();
    let base = text.replace('*', " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let tag = base
        .strip_prefix("struct ")
        .or_else(|| base.strip_prefix("union "))
        .unwrap_or(&base);
    let known = SCALARS
        .iter()
        .find(|(c, _)| *c == base)
        .map(|(c, d)| if keep && KEPT.contains(c) { c } else { d }.to_string())
        .or_else(|| structs.contains(tag).then(|| tag.to_string()));
    let pointer = |b: &str| format!("{b} {}", "*".repeat(stars));
    if known.is_none() && structs.contains(&incomplete(tag)) {
        return match stars {
            0 => Err(format!(
                "`{original}` is an incomplete type, declared opaque: only a pointer to it can be \
                 passed, returned or stored"
            )),
            _ => Ok(Mapped {
                text: pointer(tag),
                substituted: None,
                unknown: None,
            }),
        };
    }
    match (known, stars) {
        (Some(b), 0) => Ok(Mapped {
            text: b,
            substituted: None,
            unknown: None,
        }),
        (Some(b), _) => Ok(Mapped {
            text: pointer(&b),
            substituted: None,
            unknown: None,
        }),
        (None, 0) => Err(format!(
            "`{original}` has a width only a header can give, and decomp is told none"
        )),
        (None, _) => Ok(substitute(pointer("void"))),
    }
}

/// A local or global's storage in decomp's words, keeping an array's element type and count
/// (ps4-abi ABI-166). A parameter's array decays ([`decomp_type`]); inline storage does not.
/// Nested dimensions are flattened to preserve the innermost type and total storage size.
pub fn local_type(
    spelling: &str,
    structs: &BTreeSet<String>,
) -> Result<(String, Option<u64>), String> {
    spaced(spelling)?;
    let text = words(spelling);
    match atlas_shared::types::array(&text) {
        Some((mut base, mut count)) => {
            while let Some((element, n)) = atlas_shared::types::array(base) {
                base = element;
                count = count
                    .checked_mul(n)
                    .ok_or_else(|| format!("{spelling}: array size overflows"))?;
            }
            Ok((decomp_type(base, structs)?.text, Some(count)))
        }
        None => Ok((decomp_type(spelling, structs)?.text, None)),
    }
}

/// `ty name` as C writes it.
pub fn declare(ty: &str, name: Option<&str>) -> String {
    match name {
        Some(n) if has_signature(ty) => match FunctionPointer::read(ty) {
            Ok(f) => f.declare(n),
            Err(_) => format!("{ty} {n}"),
        },
        Some(n) if atlas_shared::types::array(ty).is_some() => {
            let open = ty.find('[').expect("an array has bounds");
            format!("{} {n}{}", ty[..open].trim_end(), &ty[open..])
        }
        Some(n) if ty.ends_with('*') => format!("{ty}{n}"),
        Some(n) => format!("{ty} {n}"),
        None => ty.to_string(),
    }
}

/// How a set of the types decomp is told holds an incomplete one, a structure declared opaque: as
/// `X *`, for only a pointer to it is a type a declaration can use. [`decomp_type`] reads it so.
pub fn incomplete(name: &str) -> String {
    format!("{name} *")
}

/// Whether `spelling` is an array of an [`incomplete`] type, which C has not, so that it decays to
/// no pointer to one.
pub fn array_of_incomplete(spelling: &str, structs: &BTreeSet<String>) -> bool {
    spelling.split_once('[').is_some_and(|(element, _)| {
        let element = words(element);
        let element = element.strip_prefix("struct ").unwrap_or(&element);
        names::is_c_identifier(element)
            && !structs.contains(element)
            && structs.contains(&incomplete(element))
    })
}

pub fn usable_name(name: &str, structs: &BTreeSet<String>) -> bool {
    names::is_c_identifier(name)
        && !CORE.contains(&name)
        && !structs.contains(name)
        && !structs.contains(&incomplete(name))
        && !SCALARS.iter().any(|(c, _)| *c == name)
        && !matches!(
            name,
            "struct" | "union" | "enum" | "const" | "extern" | "static" | "typedef" | "syscall"
        )
}

#[cfg(test)]
mod array_tests {
    use super::*;

    #[test]
    fn nested_arrays_keep_leaf_storage_with_scalar_and_overflow_controls() {
        let structs = BTreeSet::new();
        assert_eq!(
            "uint32_t matrix[2][3]",
            declare("uint32_t [2][3]", Some("matrix"))
        );
        assert_eq!("uint32_t matrix", declare("uint32_t", Some("matrix")));
        assert_eq!("uint32_t [2][3]", declare("uint32_t [2][3]", None));
        assert_eq!(
            ("uint32_t".into(), Some(6)),
            local_type("uint32_t [2][3]", &structs).unwrap()
        );
        assert_eq!(
            ("uint32_t".into(), Some(6)),
            local_type("uint32_t [6]", &structs).unwrap()
        );
        assert_eq!(
            ("uint32_t".into(), None),
            local_type("uint32_t", &structs).unwrap()
        );
        assert!(local_type(&format!("uint32_t [{}][2]", u64::MAX), &structs).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// atl-107.75: each mapping answers a tab or a line break itself, at an end too, before the
    /// spelling's words are read. The control: the same types with a space.
    #[test]
    fn a_type_with_a_line_break_is_mapped_by_neither() {
        let none = BTreeSet::new();
        for bad in ["void\n*", "void *\n", "\tint32_t", "int32_t\u{3}"] {
            let why = decomp_type_as(bad, &none, true).unwrap_err();
            assert!(why.contains(&format!("{bad:?}")), "{why}");
            let why = local_type(bad, &none).unwrap_err();
            assert!(why.contains(&format!("{bad:?}")), "{why}");
        }
        assert!(local_type("uint8_t\n[4]", &none).is_err());
        for good in ["void *", "int32_t", "uint8_t [4]"] {
            assert!(spaced(good).is_ok(), "{good}");
            assert!(local_type(good, &none).is_ok(), "{good}");
        }
    }

    #[test]
    fn posix_typedefs_keep_their_target_types_with_core_and_unknown_controls() {
        let structs = BTreeSet::new();
        for (name, core) in [
            ("pid_t", "int4"),
            ("off_t", "int8"),
            ("ssize_t", "int8"),
            ("mode_t", "uint2"),
        ] {
            assert_eq!(kept_core(name), Some(core));
            assert!(kept_typedefs().contains(&format!("parse line typedef {core} {name};")));
            assert_eq!(decomp_type(name, &structs).unwrap().text, name);
            // Removing name preservation exposes the underlying signedness and width.
            assert_eq!(decomp_type_as(name, &structs, false).unwrap().text, core);
        }
        assert!(decomp_type("synthetic_unknown_t", &structs).is_err());
        assert!(kept_core("synthetic_unknown_t").is_none());
        let described = kept_described();
        for name in ["pid_t", "off_t", "mode_t"] {
            assert!(described
                .iter()
                .find(|ty| ty.name == name)
                .unwrap()
                .from
                .contains("pinned FreeBSD"));
        }
        // The new target-specific provenance does not replace C's fixed-width provenance.
        assert_eq!(
            described
                .iter()
                .find(|ty| ty.name == "int32_t")
                .unwrap()
                .from,
            KEPT_FROM
        );
    }
}
