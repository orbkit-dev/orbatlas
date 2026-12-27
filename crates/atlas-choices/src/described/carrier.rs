// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A type a FreeBSD prototype spells, carried (ps4-abi ABI-159): resolved in the pinned trees' headers
//! and laid out by the pinned clang.

use super::*;

/// The name a page's type spelling is built on, and how many pointers deep it is used: `pthread_once_t`
/// and 1 for `const pthread_once_t *`, `timespec` for `struct timespec *`; an array parameter is
/// the pointer it decays to. `None` for a function pointer.
pub fn type_base(spelling: &str) -> Option<(String, usize, bool)> {
    base_parts(spelling).map(|(name, stars, tag)| (name, stars, tag.is_some()))
}

/// Header layout lookup is specific to the tag kind, even when decomp drops its spelling.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tag {
    Struct,
    Union,
}

/// Whether libc's `spelling` points at a function. A page can cut one short (`void (*`, signal(3)'s
/// return of FreeBSD 9), and what is left of it still says so; `(char *)0` and `_Atomic(T) *` do not.
fn points_at_function(spelling: &str) -> bool {
    spelling.contains("(*") || FunctionPointer::read(spelling).is_ok()
}

fn base_parts(spelling: &str) -> Option<(String, usize, Option<Tag>)> {
    if points_at_function(spelling) {
        return None;
    }
    let (body, array) = match spelling.find('[') {
        Some(i) => (&spelling[..i], true),
        None => (spelling, false),
    };
    let text = words(body);
    let stars = text.matches('*').count() + usize::from(array);
    let base = text.replace('*', " ");
    let base = base.split_whitespace().collect::<Vec<_>>().join(" ");
    let (name, tag) = base
        .strip_prefix("struct ")
        .map(|name| (name, Some(Tag::Struct)))
        .or_else(|| {
            base.strip_prefix("union ")
                .map(|name| (name, Some(Tag::Union)))
        })
        .unwrap_or((&base, None));
    Some((name.to_string(), stars, tag))
}

/// A type a FreeBSD prototype spells, carried into decomp, or why it is not: its name in decomp and
/// the commands that declare it, and what it was carried as.
pub type Carried = Result<(String, Vec<String>, Option<String>), String>;

/// A parameter as FreeBSD spells it: its type and its name, where it has one.
pub type Param = (String, Option<String>);

/// The types a FreeBSD prototype spells, carried into decomp (ps4-abi ABI-159): the one path libc's
/// agreeing pages and a proven thin wrapper's syscalls.master row take. Each type decomp knows as
/// it is; a function pointer as `code *`; a typedef the pinned tree's headers resolve to a scalar
/// or a pointer as that typedef; a structure (a tag, or a typedef of one) laid out from the headers
/// by the pinned clang (ps4-abi decision-20), its members at their offsets; any other type through a
/// pointer as a named opaque type (`typedef xunknown1 <name>`), which claims no size and no field.
/// A type is carried once per image, under its own name unless decomp knows a function by it.
pub struct Carrier<'a> {
    types: &'a dyn HeaderTypes,
    /// The constant sets bound in names/, as enums (ps4-abi decision-41): known to decomp as types.
    pub enums: Enums,
    structs: BTreeSet<String>,
    aligns: BTreeMap<String, u64>,
    sizes: BTreeMap<String, u64>,
    /// The names decomp knows a function by, which no type may take.
    taken: BTreeSet<String>,
    resolved: BTreeMap<(String, String), Result<String, String>>,
    carried: BTreeMap<(String, String, Option<Tag>), Carried>,
    /// The names sent as opaque types.
    opaque: BTreeSet<String>,
    /// Each type carried, as a person reads it (ATL-23).
    pub described: BTreeMap<String, Described>,
}

impl<'a> Carrier<'a> {
    /// A carrier over `types`, the names/ structures already sent (`structs`, `aligns`, `sizes`),
    /// and `taken`, the names decomp knows functions by.
    pub fn new(
        types: &'a dyn HeaderTypes,
        (structs, aligns, sizes): Sized,
        taken: BTreeSet<String>,
    ) -> Carrier<'a> {
        Carrier {
            types,
            enums: Enums::default(),
            structs,
            aligns,
            sizes,
            taken,
            resolved: BTreeMap::new(),
            carried: BTreeMap::new(),
            opaque: BTreeSet::new(),
            described: BTreeMap::new(),
        }
    }

    /// The name of every type carried so far, opaque ones included.
    pub fn names(&self) -> BTreeSet<String> {
        self.carried
            .values()
            .filter_map(|c| c.as_ref().ok())
            .map(|(n, _, _)| n.clone())
            .chain(self.opaque.iter().cloned())
            .collect()
    }

    /// Header type names renamed to avoid decomp's function/type namespace collision.
    /// Only resolved types participate; an opaque fallback proves no alias.
    pub fn aliases(&self) -> BTreeMap<String, String> {
        self.carried
            .iter()
            .filter_map(|((_, base, _), carried)| {
                let (name, _, _) = carried.as_ref().ok()?;
                (name != base).then(|| (base.clone(), name.clone()))
            })
            .collect()
    }

    /// Whether decomp takes `spelling` as it is.
    fn known(&self, spelling: &str) -> bool {
        points_at_function(spelling)
            || decomp_type(spelling, &self.structs).is_ok_and(|m| m.substituted.is_none())
    }

    /// Resolves every typedef name `spellings` use in the tree labelled `tree`, in one reading of
    /// its headers.
    pub fn prefetch<'s>(&mut self, tree: &str, spellings: impl IntoIterator<Item = &'s str>) {
        let names: BTreeSet<String> = spellings
            .into_iter()
            .filter(|t| !self.known(t))
            .filter_map(type_base)
            .filter(|(n, _, tagged)| {
                !tagged && !self.resolved.contains_key(&(tree.to_string(), n.clone()))
            })
            .map(|(n, _, _)| n)
            .collect();
        if names.is_empty() {
            return;
        }
        let names: Vec<String> = names.into_iter().collect();
        for (n, r) in self.types.canonical(tree, &names) {
            self.resolved.insert((tree.to_string(), n), r);
        }
    }

    /// `spelling` in decomp's words, the commands declaring what it names pushed onto `commands`
    /// and each substitution onto `substituted`.
    pub fn map(
        &mut self,
        tree: &str,
        spelling: &str,
        commands: &mut Vec<String>,
        substituted: &mut Vec<String>,
    ) -> Result<String, String> {
        let original = spelling.trim();
        if points_at_function(original) {
            let text = FunctionPointer::read(original)
                .map_or_else(|_| "code *".to_string(), |f| code_pointer(&f));
            substituted.push(format!("{original} → {text}"));
            return Ok(text);
        }
        if let Ok(m) = decomp_type(original, &self.structs) {
            if m.substituted.is_none() {
                return Ok(m.text);
            }
        }
        let (base, stars, tag) = base_parts(original).ok_or("no type")?;
        let (name, lines, how) = self.carry(tree, &base, tag, stars > 0)?;
        for l in lines {
            if !commands.contains(&l) {
                commands.push(l);
            }
        }
        if let Some(how) = how {
            substituted.push(format!("{original} → {name}, {how}"));
        }
        Ok(match stars {
            0 => name,
            n => format!("{name} {}", "*".repeat(n)),
        })
    }

    /// Resolve a chosen prototype type from pinned headers, without inventing an opaque
    /// pointee. A bare structure name may name a header tag, as names/ layouts do.
    pub fn resolve(&mut self, tree: &str, spelling: &str) -> Carried {
        let (base, stars, tag) =
            base_parts(spelling).ok_or("a function pointer has no carried form")?;
        let carried = self.carry(tree, &base, tag, false);
        let (name, commands, how) = match carried {
            Err(why) if tag.is_none() => {
                let laid = self
                    .carry(tree, &base, Some(Tag::Struct), false)
                    .map_err(|_| why);
                self.carried
                    .insert((tree.to_string(), base, tag), laid.clone());
                laid?
            }
            other => other?,
        };
        Ok((
            if stars == 0 {
                name
            } else {
                format!("{name} {}", "*".repeat(stars))
            },
            commands,
            how,
        ))
    }

    fn carry(&mut self, tree: &str, base: &str, tag: Option<Tag>, pointer: bool) -> Carried {
        let key = (tree.to_string(), base.to_string(), tag);
        if let Some(done) = self.carried.get(&key).cloned() {
            return match done {
                Err(why) if pointer => self.opaque(base, &why),
                other => other,
            };
        }
        let name = if self.taken.contains(base) || !usable_name(base, &self.structs) {
            format!("struct_{base}")
        } else {
            base.to_string()
        };
        if !usable_name(&name, &self.structs) || self.taken.contains(&name) {
            return Err(format!("{base} is no name decomp can give a type"));
        }
        let canonical = match tag {
            Some(Tag::Struct) => Ok(format!("struct {base}")),
            Some(Tag::Union) => Ok(format!("union {base}")),
            None => {
                let k = (tree.to_string(), base.to_string());
                if !self.resolved.contains_key(&k) {
                    let r = self
                        .types
                        .canonical(tree, &[base.to_string()])
                        .remove(base)
                        .unwrap_or_else(|| Err(format!("{base} was not resolved")));
                    self.resolved.insert(k.clone(), r);
                }
                self.resolved[&k].clone()
            }
        };
        let done = canonical.and_then(|c| self.carried_as(tree, &name, &c));
        self.carried.insert(key, done.clone());
        match done {
            Err(why) if pointer => self.opaque(base, &why),
            other => other,
        }
    }

    /// `name`, whose type the headers resolve to `canonical`, as decomp's commands.
    fn carried_as(&mut self, tree: &str, name: &str, canonical: &str) -> Carried {
        let c = words(canonical);
        if c.starts_with("union ") {
            return Err(format!(
                "`{canonical}` has no carried form: header union layouts are not supported"
            ));
        }
        let tag = c
            .strip_prefix("struct ")
            .filter(|t| !t.contains('*') && !t.contains('['));
        if let Some(tag) = tag {
            let layout = self.types.layout(tree, tag)?;
            let fields: Vec<Value> = layout
                .members
                .iter()
                .map(|m| {
                    serde_json::json!({"offset": m.offset, "name": m.name, "type": m.spelling,
                                       "spelled": m.freebsd})
                })
                .collect();
            let refs: Vec<&Value> = fields.iter().collect();
            let (line, align, size, members) = layout_of(
                name,
                &refs,
                Some(layout.size),
                &self.structs,
                &self.aligns,
                &self.sizes,
            )?;
            self.aligns.insert(name.to_string(), align);
            self.sizes.insert(name.to_string(), size);
            let how = format!(
                "struct {tag} laid out from {} {}",
                layout.tree,
                layout.at(layout.line)
            );
            self.described.insert(
                name.to_string(),
                Described {
                    name: name.to_string(),
                    shape: Shape::Structure { size, members },
                    from: format!("{how} by the pinned clang (decision-20)"),
                    source: Source::FreeBsd {
                        tree: layout.tree.clone(),
                        header: layout.header.clone(),
                        line: layout.line,
                    },
                },
            );
            return Ok((name.to_string(), vec![line], Some(how)));
        }
        let text = match decomp_type(&c, &self.structs) {
            Ok(m) if m.substituted.is_none() => m.text,
            _ if c.ends_with('*') => "void *".to_string(),
            _ => return Err(format!("`{canonical}` has no carried form")),
        };
        self.described.insert(
            name.to_string(),
            Described {
                name: name.to_string(),
                shape: Shape::Typedef { to: text.clone() },
                from: format!("{tree}'s headers resolve it to `{canonical}`"),
                source: Source::Resolved {
                    tree: tree.to_string(),
                    canonical: canonical.to_string(),
                },
            },
        );
        Ok((
            name.to_string(),
            vec![format!(
                "parse line typedef {};",
                declare(&text, Some(name))
            )],
            None,
        ))
    }

    /// `base` through a pointer, as a named opaque type.
    fn opaque(&mut self, base: &str, why: &str) -> Carried {
        let name = if self.taken.contains(base) {
            format!("struct_{base}")
        } else {
            base.to_string()
        };
        if !usable_name(&name, &self.structs) {
            return Err(format!("{base} is no name decomp can give a type"));
        }
        self.opaque.insert(name.clone());
        self.described.insert(
            name.clone(),
            Described {
                name: name.clone(),
                shape: Shape::Opaque {
                    why: why.to_string(),
                },
                from: "a named opaque type, carried through a pointer for a FreeBSD prototype \
                       (ABI-159)"
                    .into(),
                source: Source::Opaque,
            },
        );
        Ok((
            name.clone(),
            vec![format!("parse line typedef xunknown1 {name};")],
            Some(format!("a named opaque type ({why})")),
        ))
    }

    /// The decomp line `extern <returns> <name>(<params>);`, the commands it needs first, and what
    /// was substituted. `by_register` gives a parameter no carried form `xunknown8`, as FreeBSD
    /// reads a syscall's argument from a register; otherwise such a parameter refuses the line.
    pub fn line(
        &mut self,
        tree: &str,
        name: &str,
        returns: &str,
        params: &[(String, Option<String>)],
        variadic: bool,
        by_register: bool,
    ) -> Result<(String, Vec<String>, Vec<String>), String> {
        if !names::is_c_identifier(name) {
            return Err(format!(
                "decomp knows it as {name}, which its C parser cannot read"
            ));
        }
        self.prefetch(
            tree,
            std::iter::once(returns).chain(params.iter().map(|(t, _)| t.as_str())),
        );
        let mut commands = Vec::new();
        let mut substituted = Vec::new();
        let map = |c: &mut Self, t: &str, cmds: &mut Vec<String>, subs: &mut Vec<String>| match c
            .map(tree, t, cmds, subs)
        {
            Err(_) if by_register => Ok("xunknown8".to_string()),
            other => other,
        };
        let returns = map(self, returns, &mut commands, &mut substituted)?;
        let mut typed = Vec::new();
        for (ty, pname) in params {
            typed.push((map(self, ty, &mut commands, &mut substituted)?, pname));
        }
        // A parameter may not be named as a type is: `struct rusage *rusage` is `rusage *`.
        let types = self.names();
        let mut list = Vec::new();
        for (ty, pname) in &typed {
            let pname = pname.as_deref().filter(|n| {
                usable_name(n, &self.structs) && !self.taken.contains(*n) && !types.contains(*n)
            });
            list.push(declare(ty, pname));
        }
        if variadic {
            list.push("...".into());
        }
        if list.is_empty() {
            list.push("void".into());
        }
        Ok((
            format!(
                "parse line extern {}({});",
                declare(&returns, Some(name)),
                list.join(", ")
            ),
            commands,
            substituted,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic header catalog: `struct SyntheticTag { int value; };`
    /// and `typedef union SyntheticUnion { int value; } SyntheticUnion_t;`.
    struct Headers;

    impl HeaderTypes for Headers {
        fn canonical(&self, _: &str, names: &[String]) -> BTreeMap<String, Result<String, String>> {
            names
                .iter()
                .map(|name| {
                    let result = if name == "SyntheticUnion_t" {
                        Ok("union SyntheticUnion".into())
                    } else {
                        Err(format!("no typedef {name}"))
                    };
                    (name.clone(), result)
                })
                .collect()
        }

        fn layout(&self, _: &str, tag: &str) -> Result<Layout, String> {
            if tag != "SyntheticTag" {
                return Err(format!("no struct {tag}"));
            }
            Ok(Layout {
                tag: tag.into(),
                header: "include/synthetic.h".into(),
                line: 1,
                size: 4,
                members: vec![atlas_external::freebsd_layout::Member {
                    name: "value".into(),
                    offset: 0,
                    size: 4,
                    freebsd: "int".into(),
                    canonical: "int".into(),
                    spelling: "int32_t".into(),
                    line: 1,
                }],
                commit: "0".into(),
                tree: "synthetic".into(),
            })
        }
    }

    #[test]
    fn header_tag_kinds_have_distinct_cache_entries_with_struct_control() {
        for union_first in [false, true] {
            let mut carrier = Carrier::new(&Headers, Default::default(), BTreeSet::new());
            let mut spellings = ["struct SyntheticTag *", "union SyntheticTag *"];
            if union_first {
                spellings.reverse();
            }
            // Repeat both lookups to exercise cached successes and failures too.
            for spelling in spellings.into_iter().cycle().take(4) {
                let result = carrier.resolve("synthetic", spelling);
                if spelling.starts_with("union ") {
                    let why = result.expect_err("a struct is no union");
                    assert!(why.contains("union SyntheticTag"), "{why}");
                    assert!(
                        why.contains("header union layouts are not supported"),
                        "{why}"
                    );
                } else {
                    let (ty, commands, _) = result.unwrap();
                    assert_eq!(ty, "SyntheticTag *");
                    assert!(commands[0].starts_with("parse line struct SyntheticTag {"));
                }
            }
        }
    }

    #[test]
    fn defined_header_unions_are_refused_with_an_explicit_reason() {
        let mut carrier = Carrier::new(&Headers, Default::default(), BTreeSet::new());
        assert_eq!(
            Headers.canonical("synthetic", &["SyntheticUnion_t".into()])["SyntheticUnion_t"],
            Ok("union SyntheticUnion".into())
        );
        for spelling in ["union SyntheticUnion *", "SyntheticUnion_t *"] {
            let why = carrier.resolve("synthetic", spelling).unwrap_err();
            assert!(why.contains("union SyntheticUnion"), "{why}");
            assert!(
                why.contains("header union layouts are not supported"),
                "{why}"
            );
        }
        assert!(carrier.names().is_empty());
        assert!(carrier.described.is_empty());
        // The same catalog does provide a supported structure layout.
        assert!(carrier
            .resolve("synthetic", "struct SyntheticTag *")
            .is_ok());
    }

    #[test]
    fn bare_header_tags_share_collision_aliases_with_explicit_tags_and_missing_control() {
        let taken = BTreeSet::from(["SyntheticTag".into()]);
        for bare_first in [false, true] {
            let mut carrier = Carrier::new(&Headers, Default::default(), taken.clone());
            let mut spellings = ["struct SyntheticTag *", "SyntheticTag *"];
            if bare_first {
                spellings.reverse();
            }
            let mut previous = None;
            for spelling in spellings.into_iter().cycle().take(4) {
                let result = carrier.resolve("synthetic", spelling).unwrap();
                assert_eq!(result.0, "struct_SyntheticTag *");
                assert!(result.1[0].starts_with("parse line struct struct_SyntheticTag {"));
                if let Some(previous) = &previous {
                    assert_eq!(&result, previous);
                }
                previous = Some(result);
                assert_eq!(
                    carrier.aliases(),
                    BTreeMap::from([("SyntheticTag".into(), "struct_SyntheticTag".into())])
                );
            }
            assert!(carrier.resolve("synthetic", "SyntheticMissing *").is_err());
            assert!(!carrier.aliases().contains_key("SyntheticMissing"));
        }
    }
}
