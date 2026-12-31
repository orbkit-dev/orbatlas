// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! FreeBSD's constant families (ps4-abi decision-41): the `#define`s of a pinned header whose names begin
//! with a prefix, each with the value the pinned clang evaluates it to for amd64. A constant set in
//! names/ takes a family; the families are transposed into external/freebsd-man/constants/ by
//! `ps4-abi external-freebsd-man`, never hand-edited. The sets and their bindings are names/'
//! (atlas-choices); what callers pass is measured (`call_constants`, ps4-abi ABI-160).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::Tree;

/// Where the families are transposed, below external/freebsd-man.
pub const SUBDIR: &str = "constants";

// --- FreeBSD's families ---------------------------------------------------------------------------

/// A `#define` of the family, read from the header's text: its name and line.
fn defines(text: &str, prefix: &str) -> Vec<(String, usize)> {
    defines_of(text, prefix, false)
}

/// As [`defines`], a function-like macro too where `function_like`.
fn defines_of(text: &str, prefix: &str, function_like: bool) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let Some(rest) = line.trim_start().strip_prefix('#') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix("define") else {
            continue;
        };
        if !rest.starts_with([' ', '\t']) {
            continue;
        }
        let rest = rest.trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(rest.len());
        let name = &rest[..end];
        // A function-like macro is no constant.
        if !name.starts_with(prefix)
            || name.len() == prefix.len()
            || (!function_like && rest[end..].starts_with('('))
        {
            continue;
        }
        if !out.iter().any(|(n, _)| n == name) {
            out.push((name.to_string(), n + 1));
        }
    }
    out
}

/// The words before a name in a comment that says a constant is that one under another name:
/// `POSIX synonym for O_FSYNC`.
const SAYS_SAME: &[&str] = &["synonym", "alias", "name"];

/// Each `#define` of the family that the header's `text` itself says is another of the family under
/// a second name, with the other: its body is the other's name (`#define MAP_COPY MAP_PRIVATE`), or
/// its comment calls it a name for the other ([`SAYS_SAME`]), with no "not" in it. Two that only have one number are not
/// told: the prefix may hold two families, as PTHREAD_CANCEL_ does.
fn second_names_of(text: &str, prefix: &str) -> BTreeMap<String, String> {
    let names = defines(text, prefix);
    let member = |n: &str| names.iter().any(|(m, _)| m == n);
    let lines: Vec<&str> = text.lines().collect();
    let mut out = BTreeMap::new();
    for (name, line) in &names {
        let Some((_, rest)) = lines[line - 1].split_once("define") else {
            continue;
        };
        let rest = &rest.trim_start()[name.len()..];
        let (body, comment) = rest.split_once("/*").unwrap_or((rest, ""));
        let body = body.trim_matches(|c: char| c.is_whitespace() || c == '(' || c == ')');
        let words: Vec<&str> = comment
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|w| !w.is_empty())
            .collect();
        let said = words
            .windows(3)
            .filter(|_| !words.contains(&"not"))
            .find(|w| SAYS_SAME.contains(&w[0]) && w[1] == "for" && member(w[2]))
            .map(|w| w[2]);
        let other = Some(body).filter(|b| member(b)).or(said);
        if let Some(other) = other.filter(|o| o != name) {
            out.insert(name.clone(), other.to_string());
        }
    }
    out
}

/// Whether `a` and `b` are one constant by `second`, the second names of their family
/// ([`Families::second_names`]): each is followed through the names it stands for, and the two meet.
/// So do two that stand for each other: FreeBSD's AF_LOCAL is AF_UNIX by its body, and AF_UNIX a
/// "standardized name for AF_LOCAL" by its comment.
pub fn one_constant(second: &BTreeMap<String, String>, a: &str, b: &str) -> bool {
    fn names<'n>(second: &'n BTreeMap<String, String>, name: &'n str) -> BTreeSet<&'n str> {
        let mut out = BTreeSet::from([name]);
        let mut at = name;
        while let Some(next) = second.get(at).filter(|n| out.insert(n.as_str())) {
            at = next;
        }
        out
    }
    !names(second, a).is_disjoint(&names(second, b))
}

/// How a header of the tree is included: `sys/sys/time.h` is `<sys/time.h>`.
pub fn include_name(header: &str) -> Option<String> {
    for (from, to) in [
        ("sys/sys/", "sys/"),
        ("sys/amd64/include/", "machine/"),
        ("sys/x86/include/", "x86/"),
        ("include/", ""),
    ] {
        // Never out of the tree: `sys/sys/../..` is no header of it.
        if let Some(rest) = header
            .strip_prefix(from)
            .filter(|r| !r.split('/').any(|part| part == ".."))
        {
            return Some(format!("{to}{rest}"));
        }
    }
    None
}

/// The `#define`s of `header` in `tree` whose names begin with `prefix`, each with the value the
/// pinned clang evaluates it to for the tree's FreeBSD on amd64 and its line. A macro that is no
/// integer constant there, or is not defined for a program (a kernel-only one), is left out. ⚠
/// Nothing here parses C: which names is read from the header's text, what each is worth from clang.
pub fn read_family(
    tree: &Tree,
    bin: &Path,
    header: &str,
    prefix: &str,
) -> Result<Vec<(String, i64, usize)>, String> {
    let include = include_name(header).ok_or_else(|| {
        format!("{header}: not a header the tree installs (sys/sys/, sys/amd64/include/, include/)")
    })?;
    let path = tree.checkout()?.join(header);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let names = defines(&text, prefix);
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let c = crate::freebsd_layout::Compiler::new(tree, bin)?;
    let eval = |which: &[usize]| -> Result<BTreeMap<usize, i64>, String> {
        let mut probe = format!("#include <{include}>\n");
        for i in which {
            probe.push_str(&format!(
                "enum {{ __ps4abi_constant_{i} = ({}) }};\n",
                names[*i].0
            ));
        }
        let decls = c.ast(&probe, "__ps4abi_constant_")?;
        let mut out = BTreeMap::new();
        for d in &decls {
            let Some(i) = d["name"]
                .as_str()
                .and_then(|n| n.strip_prefix("__ps4abi_constant_"))
                .and_then(|n| n.parse::<usize>().ok())
            else {
                continue;
            };
            let value = d["inner"]
                .as_array()
                .into_iter()
                .flatten()
                .find_map(|e| e["value"].as_str()?.parse::<i64>().ok());
            if let Some(v) = value {
                out.insert(i, v);
            }
        }
        Ok(out)
    };
    let all: Vec<usize> = (0..names.len()).collect();
    let values = match eval(&all) {
        Ok(v) => v,
        // One that is no constant fails the compile: each is asked alone.
        Err(_) => all
            .iter()
            .filter_map(|i| eval(&[*i]).ok()?.remove(i).map(|v| (*i, v)))
            .collect(),
    };
    Ok(values
        .into_iter()
        .map(|(i, v)| (names[i].0.clone(), v, names[i].1))
        .collect())
}

/// The `#define`d names of every header of a tree's `sys/sys/` and `include/`, read once as text:
/// what a family is proposed from ([`Defines::propose`]) without reading the headers again.
#[derive(Debug, Clone, Default)]
pub struct Defines {
    /// `(header, names)` per header, in the order of their paths.
    headers: Vec<(String, Vec<String>)>,
}

/// The directories of a tree whose headers it installs, as [`include_name`] maps them: what a
/// name of a person's is held clear of (decision-19).
pub const INSTALLED: &[&str] = &["sys/sys", "sys/amd64/include", "sys/x86/include", "include"];

impl Defines {
    /// The `#define`s of `tree`'s `sys/sys/` and `include/` headers, as text; a header that cannot
    /// be read is left out.
    pub fn of(tree: &Tree) -> Defines {
        Defines::under(tree, &["sys/sys", "include"], false)
    }

    /// The `#define`s of every header the tree installs at the top of its directories
    /// ([`INSTALLED`]), as text: a person's name that is one of them is refused (decision-19).
    pub fn installed(tree: &Tree) -> Defines {
        Defines::under(tree, INSTALLED, true)
    }

    fn under(tree: &Tree, subs: &[&str], function_like: bool) -> Defines {
        let mut headers = Vec::new();
        for sub in subs {
            let Ok(entries) = std::fs::read_dir(tree.dir.join(sub)) else {
                continue;
            };
            let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            for path in files
                .iter()
                .filter(|p| p.extension().is_some_and(|e| e == "h"))
            {
                let Ok(text) = std::fs::read_to_string(path) else {
                    continue;
                };
                let names: Vec<String> = defines_of(&text, "", function_like)
                    .into_iter()
                    .map(|(n, _)| n)
                    .collect();
                if names.is_empty() {
                    continue;
                }
                let file = path
                    .file_name()
                    .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
                headers.push((format!("{sub}/{file}"), names));
            }
        }
        Defines { headers }
    }

    /// The first header, in the order of their paths, that `#define`s `name`.
    pub fn header_of(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(_, names)| names.iter().any(|n| n == name))
            .map(|(h, _)| h.as_str())
    }

    /// Headers that `#define` names beginning with one of `prefixes`: `(header, prefix, how
    /// many)`, most first. A proposal only: what a family is worth is [`read_family`]'s.
    pub fn propose<'p>(
        &self,
        prefixes: impl IntoIterator<Item = &'p str>,
    ) -> Vec<(String, String, usize)> {
        let prefixes: BTreeSet<&str> = prefixes.into_iter().collect();
        let mut out = Vec::new();
        for (header, names) in &self.headers {
            for prefix in &prefixes {
                let n = names
                    .iter()
                    .filter(|m| m.starts_with(prefix) && m.len() > prefix.len())
                    .count();
                if n > 0 {
                    out.push((header.clone(), prefix.to_string(), n));
                }
            }
        }
        out.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)).then(a.1.cmp(&b.1)));
        out
    }
}

/// The prefixes the words of `name` propose: `clock_id` proposes `CLOCK_`.
pub fn name_prefixes(name: &str) -> BTreeSet<String> {
    name.split('_')
        .filter(|w| w.len() >= 3)
        .map(|w| format!("{}_", w.to_uppercase()))
        .collect()
}

/// Headers of `tree`'s `sys/sys/` and `include/` that `#define` names beginning with a word of
/// `name` (`clock_id` proposes `CLOCK_`), read as text: `(header, prefix, how many)`, most first.
/// A proposal only: what a family is worth is [`read_family`]'s.
pub fn propose_headers(tree: &Tree, name: &str) -> Vec<(String, String, usize)> {
    let prefixes = name_prefixes(name);
    Defines::of(tree).propose(prefixes.iter().map(String::as_str))
}

/// The file a family is transposed into, below external/freebsd-man.
pub fn family_file(commit: &str, header: &str, prefix: &str) -> String {
    let short = commit.get(..12).unwrap_or(commit);
    format!("{SUBDIR}/{short}/{header}/{prefix}.tsv")
}

/// A family's transposition: a line naming where it is from, then `value\tname\tline` per member.
pub fn family_text(
    tree: &Tree,
    header: &str,
    prefix: &str,
    members: &[(String, i64, usize)],
) -> String {
    let mut out = format!(
        "# {} {header}, the #define(s) named {prefix}*: value, name, line. GENERATED by atlas-cli \
         external-freebsd-man from the pinned tree; do not edit (decision-41).\n",
        tree.label()
    );
    for (name, value, line) in members {
        out.push_str(&format!("{value}\t{name}\t{line}\n"));
    }
    out
}

/// A transposed family read back: `(name, value, line)` per member.
pub fn of_family_text(text: &str) -> Vec<(String, i64, usize)> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split('\t');
            let value = parts.next()?.parse().ok()?;
            let name = parts.next()?.to_string();
            let line = parts.next()?.parse().ok()?;
            Some((name, value, line))
        })
        .collect()
}

/// The families of `wanted`, `(tree, header, prefix)` (those the constant sets of names/ take), each
/// read from its tree of `trees` by the pinned clang in `bin`, as the files `ps4-abi
/// external-freebsd-man` writes below external/freebsd-man. A family naming a tree `trees` lacks, or
/// matching nothing, is an error: check refuses the set that names it.
pub fn transpose(
    trees: &[Tree],
    bin: &Path,
    wanted: &BTreeSet<(String, String, String)>,
) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    for (tree, header, prefix) in wanted {
        let t = trees
            .iter()
            .find(|t| &t.name == tree)
            .ok_or_else(|| format!("no FreeBSD tree {tree:?} is pinned"))?;
        let members = read_family(t, bin, header, prefix)?;
        if members.is_empty() {
            return Err(format!(
                "{} {header}: no #define named {prefix}* that is an integer constant",
                t.label()
            ));
        }
        files.insert(
            family_file(&t.commit, header, prefix),
            family_text(t, header, prefix, &members),
        );
    }
    Ok(files)
}

/// A family as read: the tree's label, its full commit, and `(name, value, line)` per member.
pub type Family = (String, String, Vec<(String, i64, usize)>);

/// A family as check and the decompiler read it: the pinned tree's, through `families`.
pub trait Families {
    /// The family, `(name, value, line)` per member, with the tree's label and full commit.
    fn family(&self, tree: &str, header: &str, prefix: &str) -> Result<Family, String>;

    /// Each name of the family that its header says is a second name of another of the family, with
    /// that other: `MAP_COPY` of `MAP_PRIVATE`. None where the header's text is not read, so two
    /// names of one number are then not known to be one constant.
    fn second_names(&self, _tree: &str, _header: &str, _prefix: &str) -> BTreeMap<String, String> {
        BTreeMap::new()
    }
}

/// The families as transposed into `dir` (external/freebsd-man), which the gate holds to `trees`:
/// what the decompiler and serve read.
pub struct Transposed<'p> {
    pub trees: &'p [Tree],
    pub dir: &'p Path,
}

impl Families for Transposed<'_> {
    fn family(&self, tree: &str, header: &str, prefix: &str) -> Result<Family, String> {
        let t = self
            .trees
            .iter()
            .find(|t| t.name == tree)
            .ok_or_else(|| format!("no FreeBSD tree {tree:?} is pinned"))?;
        let file = self.dir.join(family_file(&t.commit, header, prefix));
        let text = std::fs::read_to_string(&file).map_err(|e| {
            format!(
                "{}: {e}; run atlas-cli external-freebsd-man",
                file.display()
            )
        })?;
        Ok((t.label(), t.commit.clone(), of_family_text(&text)))
    }
}

/// What [`Pinned`] has read: each family by the tree's commit, the header and the prefix.
type Read = BTreeMap<(String, String, String), Result<Vec<(String, i64, usize)>, String>>;

/// The families read from the pinned trees themselves, by the pinned clang in `bin`: what `ps4-abi
/// check` holds a set's family to. Each is read once by this instance.
pub struct Pinned {
    pub trees: Vec<Tree>,
    pub bin: PathBuf,
    read: std::sync::Mutex<Read>,
}

impl Pinned {
    pub fn new(trees: Vec<Tree>, bin: PathBuf) -> Pinned {
        Pinned {
            trees,
            bin,
            read: Default::default(),
        }
    }
}

impl Families for Pinned {
    fn family(&self, tree: &str, header: &str, prefix: &str) -> Result<Family, String> {
        let t = self
            .trees
            .iter()
            .find(|t| t.name == tree)
            .ok_or_else(|| format!("no FreeBSD tree {tree:?} is pinned"))?;
        let key = (t.commit.clone(), header.to_string(), prefix.to_string());
        if let Some(done) = self.read.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return done.map(|m| (t.label(), t.commit.clone(), m));
        }
        let done = read_family(t, &self.bin, header, prefix);
        if let Ok(mut m) = self.read.lock() {
            m.insert(key, done.clone());
        }
        done.map(|m| (t.label(), t.commit.clone(), m))
    }

    fn second_names(&self, tree: &str, header: &str, prefix: &str) -> BTreeMap<String, String> {
        let text = include_name(header)
            .and_then(|_| self.trees.iter().find(|t| t.name == tree))
            .and_then(|t| std::fs::read_to_string(t.checkout().ok()?.join(header)).ok());
        text.map_or_else(BTreeMap::new, |t| second_names_of(&t, prefix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tree of two headers written by the test, removed when dropped.
    struct Written(PathBuf);

    impl Drop for Written {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn written() -> (Written, Tree) {
        written_at("defines")
    }

    /// As [`written`], in a directory of its own named by `tag`, so tests run side by side.
    fn written_at(tag: &str) -> (Written, Tree) {
        let dir = std::env::temp_dir().join(format!("atlas-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sys/sys")).expect("mkdir");
        std::fs::create_dir_all(dir.join("include")).expect("mkdir");
        std::fs::write(
            dir.join("sys/sys/time.h"),
            "#define CLOCK_REALTIME 0\n#define\tCLOCK_MONOTONIC 4\n#define CLOCK_MAC(x) (x)\n",
        )
        .expect("write");
        std::fs::write(dir.join("include/time.h"), "#define CLOCK_REALTIME 0\n").expect("write");
        let tree = Tree {
            name: "11".into(),
            commit: "0".repeat(40),
            dir: dir.clone(),
        };
        (Written(dir), tree)
    }

    #[test]
    fn a_tree_s_defines_propose_the_headers_a_prefix_names() {
        let (_w, tree) = written();
        let d = Defines::of(&tree);
        assert_eq!(
            d.propose(["CLOCK_"]),
            vec![
                ("sys/sys/time.h".to_string(), "CLOCK_".to_string(), 2),
                ("include/time.h".to_string(), "CLOCK_".to_string(), 1),
            ],
            "a function-like macro is no constant"
        );
        // The same as reading the headers again, by a parameter's name.
        assert_eq!(propose_headers(&tree, "clock_id"), d.propose(["CLOCK_"]));
        // Control: a prefix no header defines proposes none.
        assert!(d.propose(["TIMER_"]).is_empty());
    }

    /// atl-107.98: a second name is one that the header says is another's: by its body, by its
    /// comment, and through another second name. The controls: one number alone (two families under
    /// one prefix), a comment that only mentions the other, one that says it is not the other, and one
    /// that names no member.
    #[test]
    fn a_second_name_is_one_the_header_says_is_another_s() {
        let text = "#define T_A 1\n#define T_B T_A /* Obsolete */\n# define\tT_C\t(T_B)\n\
                    #define T_D 2\n#define T_E 2 /* POSIX synonym for T_D */\n\
                    #define T_ON 0\n#define T_LATE 0\n#define T_SEE 0 /* not T_ON, see T_ON */\n\
                    #define T_X 0 /* alias for U_ON */\n#define T_NO 0 /* not a synonym for T_ON */\n#define T_SUM (T_A | T_D)\n";
        let second = second_names_of(text, "T_");
        let pairs: Vec<(&str, &str)> = second
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(pairs, [("T_B", "T_A"), ("T_C", "T_B"), ("T_E", "T_D")]);
        let one = |a, b| one_constant(&second, a, b);
        assert!(one("T_A", "T_B") && one("T_A", "T_C") && one("T_C", "T_B") && one("T_D", "T_E"));
        for other in ["T_LATE", "T_SEE", "T_X", "T_NO", "T_A"] {
            assert!(!one("T_ON", other), "{other}");
        }
    }

    /// Two names that stand for each other are one constant, and so is a third that stands for
    /// either. The controls: a name of the same number that no name stands for, and a second circle.
    #[test]
    fn two_names_that_stand_for_each_other_are_one_constant() {
        let text = "#define T_LOCAL T_UNIX /* local to host */\n\
                    #define T_UNIX 1 /* standardized name for T_LOCAL */\n\
                    #define T_FILE T_UNIX\n#define T_ONE 1\n\
                    #define T_C T_D\n#define T_D 1 /* alias for T_C */\n";
        let second = second_names_of(text, "T_");
        let one = |a, b| one_constant(&second, a, b);
        for (a, b) in [
            ("T_LOCAL", "T_UNIX"),
            ("T_LOCAL", "T_FILE"),
            ("T_UNIX", "T_FILE"),
            ("T_C", "T_D"),
        ] {
            assert!(one(a, b) && one(b, a), "{a} {b}");
        }
        for other in ["T_ONE", "T_C", "T_D"] {
            assert!(!one("T_LOCAL", other) && !one(other, "T_FILE"), "{other}");
        }
    }

    /// decision-19: every name the tree's installed headers define is found, a function-like macro
    /// and a machine header's included, by the first header to define it. The control: a name none
    /// defines, and a function-like macro to the proposals, which take constants only.
    #[test]
    fn the_installed_headers_say_where_a_name_is_defined() {
        let (_w, tree) = written_at("installed");
        std::fs::create_dir_all(tree.dir.join("sys/amd64/include")).expect("mkdir");
        std::fs::write(
            tree.dir.join("sys/amd64/include/param.h"),
            "#define PAGE_SIZE 4096\n",
        )
        .expect("write");
        let d = Defines::installed(&tree);
        assert_eq!(d.header_of("CLOCK_REALTIME"), Some("sys/sys/time.h"));
        assert_eq!(d.header_of("CLOCK_MAC"), Some("sys/sys/time.h"));
        assert_eq!(d.header_of("PAGE_SIZE"), Some("sys/amd64/include/param.h"));
        assert_eq!(d.header_of("SCE_CLOCK_EXAMPLE"), None);
        assert_eq!(Defines::of(&tree).header_of("CLOCK_MAC"), None);
    }
}
