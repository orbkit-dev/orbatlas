//! What has a name already that a submission gives to something new (atl-107.88). A set and each of
//! its values are names of the library's header, and a set is a type of its name wherever that name
//! is spelled, so a new one that takes a name in use changes what is not the submitted function's.
use super::constants::{annotated, uses, Own, Uses};
use super::types::structures;
use super::*;
use atlas_choices::names::named_errors;

/// The words of C23 and C++17 that no declaration can take as a name, the types' own among them.
const WORDS: &[&str] = &[
    "_Alignas",
    "_Alignof",
    "_Atomic",
    "_BitInt",
    "_Bool",
    "_Complex",
    "_Decimal128",
    "_Decimal32",
    "_Decimal64",
    "_Generic",
    "_Imaginary",
    "_Noreturn",
    "_Static_assert",
    "_Thread_local",
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "auto",
    "bitand",
    "bitor",
    "bool",
    "break",
    "case",
    "catch",
    "char",
    "char16_t",
    "char32_t",
    "class",
    "compl",
    "const",
    "const_cast",
    "constexpr",
    "continue",
    "decltype",
    "default",
    "delete",
    "do",
    "double",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "false",
    "float",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "int",
    "long",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "register",
    "reinterpret_cast",
    "restrict",
    "return",
    "short",
    "signed",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "true",
    "try",
    "typedef",
    "typeid",
    "typename",
    "typeof",
    "typeof_unqual",
    "union",
    "unsigned",
    "using",
    "virtual",
    "void",
    "volatile",
    "wchar_t",
    "while",
    "xor",
    "xor_eq",
];

/// What has `name` that no library's header may name again: a word of C or C++, or a type of the
/// standard headers or of FreeBSD's.
fn reserved(session: &crate::Session, name: &str) -> Option<&'static str> {
    if WORDS.contains(&name) {
        return Some("a word of C or C++");
    }
    let standard = atlas_shared::types::SIZES.iter().any(|(n, _)| *n == name);
    // FreeBSD's headers are asked by a compile, and none of them names anything after Sony.
    let sony = name
        .get(..3)
        .is_some_and(|start| start.eq_ignore_ascii_case("sce"));
    (standard || !sony && session.tools().headers().declares_type(name))
        .then_some("a type that FreeBSD's headers define")
}

/// Something the library's header has a name for, and the number a `#define` of it gives.
type Named = (String, Option<i64>);

/// What the library's header declares or defines by `names`, by name, but for the set `but`.
fn header_names(names: &Map<String, Value>, but: &str) -> BTreeMap<String, Vec<Named>> {
    let mut out: BTreeMap<String, Vec<Named>> = BTreeMap::new();
    let mut add = |name: &Value, what: String, number: Option<i64>| {
        if let Some(name) = name.as_str() {
            out.entry(name.to_string())
                .or_default()
                .push((what, number));
        }
    };
    let entries = |section: &str| {
        let list = names.get(section).and_then(Value::as_array);
        list.into_iter().flatten()
    };
    for (section, key, what) in [
        ("functions", "function", "a function"),
        ("objects", "name", "an object"),
        ("structures", "structure", "a structure"),
    ] {
        for entry in entries(section) {
            add(&entry[key], format!("{what} of the library"), None);
        }
    }
    for set in entries("constants").filter(|s| s["set"] != but) {
        add(&set["set"], "a set of the library".into(), None);
        let of = set["set"].as_str().unwrap_or("?");
        for value in set["values"].as_array().into_iter().flatten() {
            let number = value["value"].as_i64();
            add(&value["name"], format!("a value of the set {of}"), number);
        }
    }
    for error in named_errors(names) {
        // Its own number is no exception: check gives an error's name to no value of a set.
        let what = format!("an error of {}, {:#x}", error.function, error.value);
        add(&Value::from(error.name.as_str()), what, None);
    }
    out
}

/// What takes the name of something new: `what` of `submitted`'s submission is `name`, with
/// `number` where it is a `#define`. Two `#define`s of one number agree.
fn faults(
    session: &crate::Session,
    header: &BTreeMap<String, Vec<Named>>,
    what: &str,
    name: &str,
    number: Option<i64>,
) -> Option<String> {
    let words = atlas_choices::constant_sets::value_words;
    let theirs = header.get(name).into_iter().flatten().find_map(|(is, n)| {
        let same = number.is_some() && number == *n;
        let number = n.map_or(String::new(), |n| format!(", {}", words(n)));
        (!same).then(|| format!("{is}{number}"))
    });
    let exported = || {
        let measured = &session.measured()["functions"];
        let exported = measured.get(atlas_shared::nid(name)).is_some();
        exported.then(|| "a function of the library".to_string())
    };
    let is = theirs
        .or_else(exported)
        .or_else(|| reserved(session, name).map(String::from))?;
    Some(format!(
        "{what} {name} takes a name in use: {name} is {is} already, and the library's header has \
         one meaning for each name. Give it a name of its own"
    ))
}

impl App {
    /// Why no set may be made as `set` for `function`: something of the library's header or of C has
    /// the name, or a type is spelled so already. It is asked before the batch is tried, of what was
    /// there: a type that the batch itself gives is the submission's own.
    pub(super) fn submit_set_name(
        &self,
        function: &FunctionId,
        set: &str,
    ) -> Result<Vec<Refusal>, Refusal> {
        let library = &function.library;
        let before = self.edits_of(library)?;
        if header_sets(&before.names).any(|there| there == set) {
            // The edit's own refusal says that the set is there.
            return Ok(Vec::new());
        }
        let taken = self.on(library, |wb| {
            let header = header_names(&before.names, set);
            Ok(faults(&wb.session, &header, "the set", set, None))
        })?;
        let users = self.submit_users(function, set, &before)?;
        let users = (!users.is_empty()).then(|| {
            let users = users.into_iter().collect::<Vec<_>>().join(", ");
            format!(
                "the name {set} is a type already, of {users}: a set of that name would give its \
                 values to all of them, and a submission makes a set for {} alone. Give the set a \
                 name that nothing uses as a type yet",
                function.function
            )
        });
        Ok(taken.into_iter().chain(users).map(refused).collect())
    }

    /// Refuse each name of a value or of a structure that the submission is the first to give, where
    /// something else has it. A name that was there before the submission is not its doing.
    pub(super) fn submit_names(
        &self,
        function: &FunctionId,
        [before, after]: [&Edits; 2],
        made: &BTreeSet<String>,
        issues: &mut Vec<SubmitIssue>,
    ) -> Result<(), Refusal> {
        let sets = |edits: &Edits| -> BTreeMap<String, BTreeSet<Named>> {
            let list = edits.names.get("constants").and_then(Value::as_array);
            let values = |set: &Value| -> BTreeSet<Named> {
                let list = set["values"].as_array().into_iter().flatten();
                list.filter_map(|v| Some((v["name"].as_str()?.to_string(), v["value"].as_i64())))
                    .collect()
            };
            list.into_iter()
                .flatten()
                .filter_map(|s| Some((s["set"].as_str()?.to_string(), values(s))))
                .collect()
        };
        let (old, new) = (sets(before), sets(after));
        // The choice each is of (its key and its label), and why it cannot be.
        let mut found: Vec<(String, String, String)> = Vec::new();
        self.on(&function.library, |wb| {
            let session = &wb.session;
            for (set, values) in &new {
                if old.get(set) == Some(values) {
                    continue;
                }
                let key = format!("names:constants:{set}");
                let header = header_names(&after.names, set);
                for (name, value) in values {
                    let there = old
                        .get(set)
                        .is_some_and(|v| v.contains(&(name.clone(), *value)));
                    if there {
                        continue;
                    }
                    let why = if name == set {
                        Some(format!("the value {name} has the name of its own set"))
                    } else {
                        faults(session, &header, "the value", name, *value)
                    };
                    let label = format!("{name} (set {set})");
                    found.extend(why.map(|why| (format!("{key}:{name}"), label, why)));
                }
            }
            // A structure of the image is a type beside the sets, which check of its file cannot see.
            for name in made.iter().filter(|name| new.contains_key(*name)) {
                found.push((
                    format!("structures:{name}"),
                    format!("structure {name}"),
                    format!(
                        "the structure {name} takes a name in use: {name} is a set of constants of \
                         the library already, and a type of that name. Give it a name of its own"
                    ),
                ));
            }
            Ok(())
        })?;
        issues.extend(found.into_iter().map(|(key, label, why)| SubmitIssue {
            item: SubmitItem::Choice { key },
            label,
            why,
            source: None,
        }));
        Ok(())
    }

    /// What has `set` as a type on either platform and in every image of the library, but for the
    /// submitted function itself.
    fn submit_users(
        &self,
        function: &FunctionId,
        set: &str,
        before: &Edits,
    ) -> Result<BTreeSet<String>, Refusal> {
        let at = self.on_edit_shown(function, |wb, shown| {
            let address = wb.shown_address(shown).map_err(unread)?;
            let file = wb.session.shown_file();
            Ok(file.map(|f| f.path.clone()).zip(Some(address)))
        })?;
        let own = &Own {
            nid: &function.function,
            at: at.as_ref().map(|(path, at)| (path.as_path(), *at)),
        };
        let files = self.on(&function.library, |wb| {
            wb.session.annotation_files().map_err(unread)
        })?;
        let one = |uses: &mut Uses,
                   names: &Map<String, Value>,
                   doc: &Map<String, Value>,
                   path: &std::path::Path| {
            annotated(doc, path, (names, set), own, uses);
            if structures(true, doc).any(|name| name == set) {
                uses.others
                    .insert(format!("the structure {set} of {}", path.display()));
            }
        };
        let mut out = uses(&before.names, set, own);
        for (path, doc) in &files {
            one(&mut out, &before.names, doc, path);
        }
        for (platform, names, files) in self.library_elsewhere(before)? {
            // Another platform's own set of the name is what its types mean.
            if header_sets(&names).any(|other| other == set) {
                continue;
            }
            let mut theirs = uses(&names, set, own);
            for (path, doc) in &files {
                one(&mut theirs, &names, doc, path);
            }
            let on = |user: String| match user.contains(" of ") {
                true => user,
                false => format!("{user} on {platform}"),
            };
            out.others.extend(theirs.others.into_iter().map(on));
        }
        Ok(out.others)
    }

    /// The library's names and annotations on each other platform the project holds, at the firmware
    /// it holds: the names as the session had them before the submission (an entry taken there is not
    /// saved yet), the annotations as their files are, which only a session there edits.
    fn library_elsewhere(&self, before: &Edits) -> Result<Vec<Elsewhere>, Refusal> {
        let library = before.library();
        let here = self.held.borrow().inputs.platform().to_string();
        let mut out = Vec::new();
        for (platform, firmware) in crate::commands::project::held_platforms(&self.root_path()) {
            if platform == here {
                continue;
            }
            let (_, measured) = self.across_paths(library, &platform);
            let (mut names, files) = if atlas_format::layout::has_library(&measured, library) {
                self.on_other(library, &platform, firmware.as_deref(), |wb| {
                    let files = wb.session.annotation_files()?;
                    Ok((wb.session.names().clone(), files))
                })?
            } else {
                Default::default()
            };
            if let Some((_, held, _)) = before.across.iter().find(|(p, _, _)| *p == platform) {
                names = held.clone();
            }
            out.push((platform, names, files));
        }
        Ok(out)
    }
}

/// A platform, and the library's names file and annotations there, each of these by its path.
type Elsewhere = (
    String,
    Map<String, Value>,
    BTreeMap<std::path::PathBuf, Map<String, Value>>,
);

/// The names of a names file's sets.
fn header_sets(names: &Map<String, Value>) -> impl Iterator<Item = &str> {
    let sets = names.get("constants").and_then(Value::as_array);
    sets.into_iter().flatten().filter_map(|s| s["set"].as_str())
}
