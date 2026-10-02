// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each type decomp is told is, as a person reads it (ATL-23): a structure's fields at their
//! offsets, a typedef's type, an enum's values, a named opaque type; with where it came from. Made
//! by the same path that tells decomp, so a card says what decomp was given and nothing else.

use super::*;

/// One member of a structure decomp is told, laid out as it was sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// Its type in decomp's words, an array's count after it: `int64_t`, `uint1 [4]`.
    pub ty: String,
    /// The type as its source spells it, where that is not `ty`: FreeBSD's `time_t`.
    pub spelled: Option<String>,
}

/// What a type is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    Structure {
        size: u64,
        members: Vec<Member>,
    },
    /// A typedef of `to`, in decomp's words.
    Typedef {
        to: String,
    },
    /// An enum of `size` bytes and its values.
    Enum {
        size: u64,
        values: Vec<(String, i64)>,
    },
    /// A type through a pointer that claims no size and no field, and why it has no layout.
    Opaque {
        why: String,
    },
    /// One of decomp's own types: its size, where it has one.
    Core {
        size: Option<u64>,
    },
}

/// A type decomp is told, by the name decomp knows it by, and where it comes from in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub name: String,
    pub shape: Shape,
    pub from: String,
}

/// Where each [`KEPT`] typedef comes from.
pub const KEPT_FROM: &str =
    "C's fixed-width typedef, told decomp under its own name as its core type (ABI-166)";

/// Where decomp's own types come from.
pub const CORE_FROM: &str = "decomp's own type: nothing we told it, and nothing more is known";

/// decomp's own type `name`, as it prints one: its size where the name gives one (`int4`,
/// `xunknown8`, `undefined8`, `uint`, …); `None` for a name that is none of decomp's.
pub fn core(name: &str) -> Option<Described> {
    let digits = |prefix: &str| {
        name.strip_prefix(prefix)
            .and_then(|n| n.parse::<u64>().ok())
            .filter(|n| *n > 0)
    };
    let size = match name {
        "void" => None,
        "bool" | "char" | "byte" | "uchar" | "sbyte" => Some(1),
        "short" | "ushort" | "word" | "wchar2" => Some(2),
        "int" | "uint" | "float" | "dword" | "wchar4" | "wchar_t" => Some(4),
        "long" | "ulong" | "double" | "qword" | "longlong" | "ulonglong" => Some(8),
        "code" => None,
        _ => {
            let sized = ["xunknown", "undefined", "unkbyte", "uint", "int", "float"]
                .iter()
                .find_map(|p| digits(p));
            sized?;
            sized
        }
    };
    Some(Described {
        name: name.to_string(),
        shape: Shape::Core { size },
        from: CORE_FROM.into(),
    })
}

/// Each [`KEPT`] typedef as decomp is told it ([`kept_typedefs`]).
pub fn kept_described() -> Vec<Described> {
    KEPT.iter()
        .filter_map(|n| {
            Some(Described {
                name: n.to_string(),
                shape: Shape::Typedef {
                    to: kept_core(n)?.to_string(),
                },
                from: KEPT_FROM.into(),
            })
        })
        .collect()
}

impl Facts {
    /// What decomp is told `name` is, or, for one of decomp's own types, that it is decomp's;
    /// `None` where nothing describes it.
    pub fn described(&self, name: &str) -> Option<Described> {
        self.described.get(name).cloned().or_else(|| core(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// decomp's own types are its own, sized where their name says; any other name is none of
    /// them (the control), so nothing describes it.
    #[test]
    fn decomps_own_types_are_said_to_be_its_own() {
        let size = |n: &str| match core(n).map(|d| d.shape) {
            Some(Shape::Core { size }) => Some(size),
            _ => None,
        };
        assert_eq!(Some(Some(4)), size("int4"));
        assert_eq!(Some(Some(8)), size("xunknown8"));
        assert_eq!(Some(Some(8)), size("undefined8"));
        assert_eq!(Some(None), size("void"));
        assert_eq!(None, size("timespec"));
        assert_eq!(None, size("int0"));
        assert_eq!(None, Facts::default().described("timespec"));
        let kept = kept_described();
        assert!(kept
            .iter()
            .any(|d| d.name == "int64_t" && d.shape == Shape::Typedef { to: "int8".into() }));
    }
}
