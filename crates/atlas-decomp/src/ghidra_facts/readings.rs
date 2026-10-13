// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! How a constant passed to a parameter reads (ATL-27): a character function's character as a C
//! character literal, a bound set's value by its name. Display only (decision-25): the C keeps the
//! value under the words, and nothing here is told to decomp.

use super::*;

/// The functions whose `int` parameter is a character, as FreeBSD's pages declare them: the
/// string(3) and stdio(3) functions that search for, write or push back one character, and
/// ctype(3)'s. A `char` parameter of any function is a character too.
pub const CHARACTER_FUNCTIONS: &[&str] = &[
    "strchr",
    "strrchr",
    "strchrnul",
    "index",
    "rindex",
    "memchr",
    "memrchr",
    "memccpy",
    "putchar",
    "putchar_unlocked",
    "putc",
    "putc_unlocked",
    "fputc",
    "fputc_unlocked",
    "ungetc",
    "toupper",
    "tolower",
    "toascii",
    "digittoint",
    "isalnum",
    "isalpha",
    "isascii",
    "isblank",
    "iscntrl",
    "isdigit",
    "isgraph",
    "islower",
    "isprint",
    "ispunct",
    "isspace",
    "isupper",
    "isxdigit",
];

/// How the constants passed to one parameter read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reads {
    /// As a C character literal.
    Character,
    /// By the names of the set bound to it.
    Set(constant_sets::Set),
}

/// How the constants passed to one parameter of a function read, and what that rests on in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub reads: Reads,
    pub words: String,
}

/// Per function name decomp prints, per parameter position, how a constant passed there reads.
pub type Readings = BTreeMap<String, BTreeMap<usize, Reading>>;

/// Whether `ty`, a parameter of `function`, holds a character: a `char`, or the `int` of a
/// [`CHARACTER_FUNCTIONS`] function.
pub fn is_character(function: &str, ty: &str) -> bool {
    match constant_sets::bare_type(ty).as_deref() {
        Some("char" | "signed char" | "unsigned char") => true,
        Some("int") => CHARACTER_FUNCTIONS.contains(&function),
        _ => false,
    }
}

/// The readings of the parameters of `function`, whose prototype is `params` (each type and name),
/// what that prototype rests on being `from`: a set bound to the parameter (its own binding, by
/// position or by the page's name, else its type's) first, then a character.
pub fn readings_of(
    function: &str,
    params: &[(String, Option<String>)],
    from: &str,
    bindings: &[constant_sets::Binding],
    sets: &[constant_sets::Set],
) -> BTreeMap<usize, Reading> {
    let mut out = BTreeMap::new();
    for (i, (ty, name)) in params.iter().enumerate() {
        let spelled = match name {
            Some(n) => format!("`{} {n}`", ty.trim()),
            None => format!("`{}`", ty.trim()),
        };
        let bound = name
            .as_deref()
            .and_then(|n| constant_sets::bound_to_libc_param(bindings, function, n))
            .or_else(|| constant_sets::bound_to_param(bindings, function, i, Some(ty)));
        if let Some(b) = bound {
            if let Some(set) = sets.iter().find(|s| s.name == b.set) {
                out.insert(
                    i,
                    Reading {
                        reads: Reads::Set(set.clone()),
                        words: format!(
                            "the set {} ({}, {}), bound to {} (decision-41)",
                            set.name,
                            set.kind,
                            set.source_words(),
                            b.target.words()
                        ),
                    },
                );
                continue;
            }
        }
        if is_character(function, ty) {
            out.insert(
                i,
                Reading {
                    reads: Reads::Character,
                    words: format!("a character: {function}'s argument {i} is {spelled}, {from}"),
                },
            );
        }
    }
    out
}

/// The readings of the arguments of `function`, of which nothing gives a prototype: each set bound
/// to one of them by its position, the position decomp's.
pub fn by_position(
    function: &str,
    bindings: &[constant_sets::Binding],
    sets: &[constant_sets::Set],
) -> BTreeMap<usize, Reading> {
    let mut out = BTreeMap::new();
    for b in bindings {
        let constant_sets::Target::Param { function: f, param } = &b.target else {
            continue;
        };
        let Some(set) = sets.iter().find(|s| s.name == b.set) else {
            continue;
        };
        if f == function {
            out.entry(*param).or_insert_with(|| Reading {
                reads: Reads::Set(set.clone()),
                words: format!(
                    "the set {} ({}, {}), bound to {}, the argument's position decomp's: \
                     nothing gives {function} a prototype (decision-41)",
                    set.name,
                    set.kind,
                    set.source_words(),
                    b.target.words()
                ),
            });
        }
    }
    out
}

/// Every set of `libraries`' names/ and every binding, in their order.
pub(super) fn sets_and_bindings(
    libraries: &[Library],
    families: &dyn Families,
) -> (Vec<constant_sets::Set>, Vec<constant_sets::Binding>) {
    let mut sets = Vec::new();
    let mut bindings = Vec::new();
    for lib in libraries {
        sets.extend(
            constant_sets::sets(lib.names, families)
                .into_iter()
                .map(|(s, _)| s),
        );
        // decision-24: a set is a type, its own name bound to it.
        bindings.extend(constant_sets::with_own_types(lib.names));
    }
    (sets, bindings)
}

/// The readings of every function `out` names: by the prototype decomp was told, else by FreeBSD's
/// page of a function of its name (`pages`), where libc-report finds no page of it disagrees with
/// the measurement (`disagree`, by address). A name at several addresses (an import's PLT entry and
/// its slot) reads only where every one of them was told the same prototype.
pub(super) fn readings(
    out: &Facts,
    libraries: &[Library],
    families: &dyn Families,
    pages: Option<&dyn LibcPages>,
    disagree: &BTreeSet<u64>,
) -> Readings {
    let (sets, bindings) = sets_and_bindings(libraries, families);
    let mut by_name: BTreeMap<&str, Vec<(u64, &Function)>> = BTreeMap::new();
    for (at, f) in &out.functions {
        by_name.entry(f.name.as_str()).or_default().push((*at, f));
    }
    let mut readings = Readings::new();
    for (name, all) in by_name {
        let (_, f) = all[0];
        if all.iter().any(|(_, g)| g.prototype != f.prototype) {
            continue;
        }
        let (params, from) = match f.prototype.signature().and_then(|s| s.params) {
            Some(params) => (params, format!("its {}", f.prototype.said())),
            None if all.iter().any(|(at, _)| disagree.contains(at)) => continue,
            None => {
                let Some(d) = pages.and_then(|p| p.page(name)) else {
                    // No prototype at all: a set bound to an argument by its position still reads.
                    let r = by_position(name, &bindings, &sets);
                    if !r.is_empty() {
                        readings.insert(name.to_string(), r);
                    }
                    continue;
                };
                let from = format!(
                    "FreeBSD's page {} {}, `{}`, by the name alone: the argument's position is \
                     decomp's",
                    d.tree, d.page, d.prototype
                );
                (d.params, from)
            }
        };
        let r = readings_of(name, &params, &from, &bindings, &sets);
        if !r.is_empty() {
            readings.insert(name.to_string(), r);
        }
    }
    readings
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(kind: &str) -> constant_sets::Set {
        constant_sets::Set {
            base: None,
            name: "oflags".into(),
            kind: kind.into(),
            from: None,
            members: Vec::new(),
        }
    }

    fn by_position_binding() -> constant_sets::Binding {
        constant_sets::Binding {
            set: "oflags".into(),
            target: constant_sets::Target::Type("int".into()),
            sources: Value::Null,
        }
    }

    fn param(ty: &str, name: &str) -> (String, Option<String>) {
        (ty.to_string(), Some(name.to_string()))
    }

    /// ATL-27: strchr's `int ch` and any function's `char` read as characters, a parameter bound
    /// by the page's name or by its position as the set; the set wins over a character. The
    /// controls: the `int` of a function that is no character function, and a parameter no set
    /// is bound to, read as nothing.
    #[test]
    fn a_character_parameter_and_a_bound_one_read_and_others_do_not() {
        let strchr = [param("const char *", "p"), param("int", "ch")];
        let r = readings_of("strchr", &strchr, "a page", &[], &[]);
        assert_eq!(vec![1], r.keys().copied().collect::<Vec<_>>());
        assert_eq!(Reads::Character, r[&1].reads);
        assert!(r[&1].words.contains("`int ch`"), "{}", r[&1].words);
        let r = readings_of("sceFoo", &[param("char", "c")], "ours", &[], &[]);
        assert_eq!(Reads::Character, r[&0].reads);

        let open = [param("const char *", "path"), param("int", "flags")];
        let by_name = constant_sets::Binding {
            set: "oflags".into(),
            target: constant_sets::Target::LibcParam {
                function: "open".into(),
                param: "flags".into(),
            },
            sources: Value::Null,
        };
        let r = readings_of("open", &open, "a page", &[by_name], &[set("flags")]);
        assert_eq!(Reads::Set(set("flags")), r[&1].reads);
        assert!(r[&1].words.contains("open's flags"), "{}", r[&1].words);
        let at_1 = constant_sets::Binding {
            set: "oflags".into(),
            target: constant_sets::Target::Param {
                function: "strchr".into(),
                param: 1,
            },
            sources: Value::Null,
        };
        let r = readings_of("strchr", &strchr, "a page", &[at_1], &[set("enum")]);
        assert_eq!(Reads::Set(set("enum")), r[&1].reads, "the set wins");

        // With no prototype, a binding by position still reads; one by a page's name cannot.
        let open_at_1 = constant_sets::Binding {
            target: constant_sets::Target::Param {
                function: "open".into(),
                param: 1,
            },
            ..by_position_binding()
        };
        let r = by_position("open", &[open_at_1], &[set("flags")]);
        assert_eq!(vec![1], r.keys().copied().collect::<Vec<_>>());
        assert!(r[&1].words.contains("position decomp's"), "{}", r[&1].words);
        let by_name = constant_sets::Binding {
            target: constant_sets::Target::LibcParam {
                function: "open".into(),
                param: "flags".into(),
            },
            ..by_position_binding()
        };
        assert!(by_position("open", &[by_name], &[set("flags")]).is_empty());

        // The controls.
        assert!(readings_of("open", &open, "a page", &[], &[]).is_empty());
        assert!(readings_of("sceFoo", &[param("int", "c")], "ours", &[], &[]).is_empty());
        assert!(readings_of("strchr", &[param("int *", "ch")], "ours", &[], &[]).is_empty());
    }
}
