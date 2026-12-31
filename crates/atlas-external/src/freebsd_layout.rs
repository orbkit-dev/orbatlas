// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A structure FreeBSD's pinned headers define, as the pinned LLVM lays it out for amd64, and whether
//! a measured layout agrees with it (ps4-abi decision-20, ABI-61). docs/names-schema.md is the specification.
//!
//! ⚠ Nothing here parses C. The pinned clang reads the pinned tree's headers for
//! `x86_64-unknown-freebsd<N>`, which resolves every `#if` and typedef the way a FreeBSD compile would:
//! its AST gives each member's name, type and place in the header, and its record layout gives each
//! offset and size. The two are held to each other, and each member's place is held to the header's
//! own text, before anything is proposed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::program::Program;

use serde_json::Value;

use atlas_shared::types::{array, type_size};

use crate::Tree;

/// The headers the probe includes, so that a type a manual page or `syscalls.master` names is
/// declared: every libc header whose functions libkernel exports, and the `sys/` headers of their
/// structures.
const PRELUDE: &[&str] = &[
    "sys/types.h",
    "sys/time.h",
    "sys/stat.h",
    "sys/select.h",
    "sys/socket.h",
    "sys/uio.h",
    "sys/wait.h",
    "sys/event.h",
    "sys/mman.h",
    "sys/resource.h",
    "sys/utsname.h",
    "sys/times.h",
    "dirent.h",
    "errno.h",
    "fcntl.h",
    "poll.h",
    "pthread.h",
    "sched.h",
    "semaphore.h",
    "setjmp.h",
    "signal.h",
    "stdio.h",
    "stdlib.h",
    "string.h",
    "termios.h",
    "time.h",
    "unistd.h",
];

/// One member of a structure, as FreeBSD's header declares it and clang lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// The type as the header spells it: `__dev_t`, `struct timespec`.
    pub freebsd: String,
    /// The same type with every typedef resolved, for amd64: `unsigned int`.
    pub canonical: String,
    /// A spelling of fixed width, of the same size: `uint32_t`, or `uint8_t[16]` for a member that is
    /// not a scalar, a pointer or an array of scalars ([`atlas_shared::types::type_size`] sizes it).
    pub spelling: String,
    /// The line of the member's name in [`Layout::header`], counted from 1.
    pub line: usize,
}

/// A structure from one pinned tree, laid out for amd64.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// The tag, `stat` in `struct stat`.
    pub tag: String,
    /// The header, relative to the tree: `sys/sys/stat.h`.
    pub header: String,
    /// The line of the tag in `struct stat {`.
    pub line: usize,
    pub size: u64,
    pub members: Vec<Member>,
    /// The tree's full commit and its label.
    pub commit: String,
    pub tree: String,
}

impl Layout {
    /// `sys/sys/stat.h:122`, as a `freebsd` source cites it.
    pub fn at(&self, line: usize) -> String {
        format!("{}:{line}", self.header)
    }
}

/// A scratch directory, removed when dropped.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// The words of `VAR=` in a FreeBSD Makefile, across its continuation lines.
fn makefile_list(text: &str, var: &str) -> Vec<String> {
    let mut out = Vec::new();
    let prefix = format!("{var}=");
    for line in text.lines().skip_while(|l| !l.starts_with(&prefix)) {
        let body = line.strip_prefix(&prefix).unwrap_or(line);
        out.extend(
            body.trim_end_matches('\\')
                .split_whitespace()
                .map(str::to_string),
        );
        if !line.trim_end().ends_with('\\') {
            break;
        }
    }
    out
}

/// `/usr/include` as the tree's `include/Makefile` installs it, as links in `dir`: `sys`, `machine`
/// and `x86`, and each header that Makefile links from `sys/sys` to the top. The rest of libc's
/// headers are the tree's `include/`, searched after it.
pub fn sysroot(tree: &Path, dir: &Path) -> Result<(), String> {
    use std::os::unix::fs::symlink;
    let link = |from: PathBuf, to: PathBuf| {
        symlink(&from, &to).map_err(|e| format!("{}: {e}", to.display()))
    };
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    link(tree.join("sys/sys"), dir.join("sys"))?;
    link(tree.join("sys/amd64/include"), dir.join("machine"))?;
    link(tree.join("sys/x86/include"), dir.join("x86"))?;
    let makefile = tree.join("include/Makefile");
    let text =
        std::fs::read_to_string(&makefile).map_err(|e| format!("{}: {e}", makefile.display()))?;
    for var in ["LHDRS", "PHDRS"] {
        for h in makefile_list(&text, var) {
            link(tree.join("sys/sys").join(&h), dir.join(&h))?;
        }
    }
    Ok(())
}

/// The headers a program compiled for a pinned tree's FreeBSD sees, `-nostdinc`: the pinned clang's
/// own, then `/usr/include` as the tree installs it ([`sysroot`], links in a scratch directory kept
/// while this lives), then the rest of libc's from the tree's `include/`. What a probe of the tree
/// and a generated header that includes one of FreeBSD's (decision-19) are compiled against.
pub struct Includes {
    /// The `-isystem` directories, in their order.
    pub dirs: Vec<PathBuf>,
    _scratch: Scratch,
}

impl Includes {
    /// `tree`'s headers for the clang in `bin`.
    pub fn of(tree: &Tree, bin: &Path) -> Result<Includes, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static N: AtomicUsize = AtomicUsize::new(0);
        let clang = bin.join("clang");
        if !clang.is_file() {
            return Err(format!(
                "{}: missing; run `cargo xtask bootstrap`",
                clang.display()
            ));
        }
        let dir = tree.checkout()?.to_path_buf();
        let out = Command::new(&clang)
            .arg("-print-resource-dir")
            .answered()
            .map_err(|e| format!("{}: {e}", clang.display()))?;
        let resource = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        let scratch = Scratch(std::env::temp_dir().join(format!(
            "ps4-abi-freebsd-layout-{}-{}-{}",
            std::process::id(),
            tree.short(),
            N.fetch_add(1, Ordering::Relaxed)
        )));
        std::fs::remove_dir_all(&scratch.0).ok();
        sysroot(&dir, &scratch.0.join("usr/include"))?;
        Ok(Includes {
            dirs: vec![
                resource.join("include"),
                scratch.0.join("usr/include"),
                dir.join("include"),
            ],
            _scratch: scratch,
        })
    }

    /// The scratch directory, where a probe may be written.
    fn scratch(&self) -> &Path {
        &self._scratch.0
    }

    /// `-nostdinc` and each directory as `-isystem`, for clang's command line.
    pub fn args(&self) -> Vec<std::ffi::OsString> {
        let mut out = vec!["-nostdinc".into()];
        for d in &self.dirs {
            out.push("-isystem".into());
            out.push(d.clone().into_os_string());
        }
        out
    }
}

/// How long a probe may take: it reads headers and writes nothing, in well under a second.
const PROBE_LIMIT: std::time::Duration = std::time::Duration::from_secs(120);

/// `ty`, a type a probe is asked of, where it holds no control character (atl-107.75): past a line
/// break in it a probe's source would hold a line of the data's own, an `#include` among them.
fn one_line(ty: &str) -> Result<(), String> {
    if ty.contains(char::is_control) {
        return Err(format!(
            "{ty:?} is no type: it holds a line break or another control character"
        ));
    }
    Ok(())
}

/// The pinned clang and the tree's headers, ready to compile a probe against.
pub(crate) struct Compiler<'t> {
    clang: PathBuf,
    tree: &'t Tree,
    dir: PathBuf,
    includes: Includes,
}

impl<'t> Compiler<'t> {
    pub(crate) fn new(tree: &'t Tree, bin: &Path) -> Result<Compiler<'t>, String> {
        let includes = Includes::of(tree, bin)?;
        Ok(Compiler {
            clang: bin.join("clang"),
            tree,
            dir: tree.checkout()?.to_path_buf(),
            includes,
        })
    }

    /// Compile `source` after the prelude with `args`, for the tree's FreeBSD on amd64; its stdout.
    pub(crate) fn run(&self, source: &str, args: &[&str]) -> Result<String, String> {
        self.run_including(source, args, PRELUDE)
    }

    fn run_including(
        &self,
        source: &str,
        args: &[&str],
        headers: &[&str],
    ) -> Result<String, String> {
        let mut text = String::new();
        for h in headers {
            text.push_str("#include <");
            text.push_str(h);
            text.push_str(">\n");
        }
        text.push_str(source);
        let file = self.includes.scratch().join("probe.c");
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        let out = Command::new(&self.clang)
            .arg(format!("--target=x86_64-unknown-freebsd{}", self.tree.name))
            .args(["-std=c11", "-fsyntax-only"])
            .args(self.includes.args())
            .args(args)
            .arg(&file)
            .answered_within(PROBE_LIMIT)
            .map_err(|e| format!("{}: {e}", self.clang.display()))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            let first = stderr
                .lines()
                .find_map(|l| l.find("error:").map(|at| &l[at..]))
                .unwrap_or("");
            return Err(format!("the probe does not compile: {first}"));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Every JSON value clang's filtered AST dump printed for declarations whose name has `filter`.
    pub(crate) fn ast(&self, source: &str, filter: &str) -> Result<Vec<Value>, String> {
        let out = self.run(
            source,
            &[
                "-Xclang",
                "-ast-dump=json",
                "-Xclang",
                &format!("-ast-dump-filter={filter}"),
            ],
        )?;
        serde_json::Deserializer::from_str(&out)
            .into_iter::<Value>()
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("clang's AST dump: {e}"))
    }

    /// `path`, a header clang read, relative to the tree, and its text: `None` for a header from
    /// anywhere else, which is never a source (ps4-abi decision-20).
    fn in_tree(&self, path: &str) -> Option<(String, String)> {
        let real = std::fs::canonicalize(path).ok()?;
        let root = std::fs::canonicalize(&self.dir).ok()?;
        let rel = real
            .strip_prefix(&root)
            .ok()?
            .to_string_lossy()
            .into_owned();
        let text = std::fs::read_to_string(&real).ok()?;
        Some((rel, text))
    }
}

/// `const`, `volatile` and `restrict` taken off a type's spelling.
fn unqualified(spelling: &str) -> String {
    spelling
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "restrict" | "__restrict"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Each builtin scalar type as clang prints it canonically for amd64, and its fixed-width spelling
/// (sized by [`atlas_shared::types::SIZES`], the one table).
const FIXED: &[(&str, &str)] = &[
    ("_Bool", "bool"),
    ("char", "char"),
    ("signed char", "int8_t"),
    ("unsigned char", "uint8_t"),
    ("short", "int16_t"),
    ("unsigned short", "uint16_t"),
    ("int", "int32_t"),
    ("unsigned int", "uint32_t"),
    ("long", "int64_t"),
    ("long long", "int64_t"),
    ("unsigned long", "uint64_t"),
    ("unsigned long long", "uint64_t"),
    ("float", "float"),
    ("double", "double"),
];

/// The fixed-width spelling of a builtin scalar type clang prints canonically.
fn fixed(canonical: &str) -> Option<&'static str> {
    FIXED.iter().find(|(c, _)| *c == canonical).map(|(_, s)| *s)
}

/// A fixed-width spelling for a member of `canonical` type and `size` bytes: a fixed-width scalar,
/// a pointer, an array of either, or else `size` bytes.
fn spelling_for(canonical: &str, size: u64) -> String {
    let c = unqualified(canonical);
    if let Some(s) = fixed(&c) {
        return s.to_string();
    }
    if c.contains('*') {
        // A pointer to a scalar keeps its pointee; any other pointer is `void *`, its FreeBSD
        // spelling kept in the note.
        return match c.strip_suffix('*').map(str::trim).and_then(fixed) {
            Some(s) => format!("{s} *"),
            None => "void *".into(),
        };
    }
    if let Some((base, count)) = array(&c) {
        if let Some(s) = fixed(base.trim()) {
            return format!("{s}[{count}]");
        }
    }
    format!("uint8_t[{size}]")
}

/// Where a location in clang's JSON dump points, in the order the dumper wrote it: the dumper leaves
/// out a location's file when it is the one written before, so the reader carries it on.
#[derive(Default)]
struct Locations {
    file: String,
}

impl Locations {
    /// `(file, offset, is a macro expansion)` of one location, the expansion's for a macro.
    fn read(&mut self, loc: &Value) -> Option<(String, usize, bool)> {
        if loc.get("spellingLoc").is_some() {
            self.bare(&loc["spellingLoc"]);
            return self.bare(&loc["expansionLoc"]).map(|(f, o)| (f, o, true));
        }
        self.bare(loc).map(|(f, o)| (f, o, false))
    }

    fn bare(&mut self, loc: &Value) -> Option<(String, usize)> {
        if let Some(f) = loc["file"].as_str() {
            self.file = f.to_string();
        }
        let offset = loc["offset"].as_u64()?;
        Some((self.file.clone(), usize::try_from(offset).ok()?))
    }

    /// Every location of `node` and its children in the dumper's order; the FieldDecls directly
    /// under the record, each with its location, are collected into `fields`.
    fn walk(
        &mut self,
        node: &Value,
        depth: usize,
        fields: &mut Vec<(Value, (String, usize, bool))>,
    ) {
        let here = self.read(&node["loc"]);
        self.read(&node["range"]["begin"]);
        self.read(&node["range"]["end"]);
        if depth == 1 && node["kind"] == "FieldDecl" {
            if let Some(here) = here {
                fields.push((node.clone(), here));
            }
        }
        for child in node["inner"].as_array().into_iter().flatten() {
            self.walk(child, depth + 1, fields);
        }
    }
}

/// The line `offset` falls on in `text`, counted from 1.
fn line_of(text: &str, offset: usize) -> usize {
    text.as_bytes()
        .iter()
        .take(offset)
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// One block of clang's `-fdump-record-layouts`: the record's name, its direct members' offsets by
/// name in order (a bitfield's with its bits, an unnamed one's name empty), and its size.
#[derive(Debug, Default)]
struct Dumped {
    record: String,
    members: Vec<(String, String)>,
    size: Option<u64>,
}

fn record_layouts(text: &str) -> Vec<Dumped> {
    let mut out: Vec<Dumped> = Vec::new();
    for line in text.lines() {
        if line.starts_with("*** Dumping AST Record Layout") {
            out.push(Dumped::default());
            continue;
        }
        let Some(block) = out.last_mut() else {
            continue;
        };
        let Some((left, right)) = line.split_once(" | ") else {
            continue;
        };
        let right = right.trim_end_matches('\n');
        if let Some(rest) = right.trim().strip_prefix("[sizeof=") {
            block.size = rest.split([',', ']']).next().and_then(|n| n.parse().ok());
            continue;
        }
        if block.record.is_empty() {
            block.record = right.trim().to_string();
            continue;
        }
        let depth = right.len() - right.trim_start().len();
        if depth == 2 {
            let name = if right.ends_with(' ') {
                String::new()
            } else {
                right.rsplit(' ').next().unwrap_or("").to_string()
            };
            block.members.push((name, left.trim().to_string()));
        }
    }
    out
}

/// A declaration's type with the typedefs at its top resolved, as clang's JSON writes it.
fn top_type(decl: &Value) -> String {
    decl["type"]["desugaredQualType"]
        .as_str()
        .or(decl["type"]["qualType"].as_str())
        .unwrap_or("")
        .to_string()
}

/// `struct stat`, as the pointee of the parameter type `pointer` resolves in the tree's headers:
/// its tag, or why it is not a structure.
fn pointee_tag(c: &Compiler, pointer: &str) -> Result<Result<String, String>, String> {
    one_line(pointer)?;
    // A parameter declared this way decays as the prototype's does: `sigjmp_buf` is a pointer too,
    // and so is `struct pollfd[]`, whose brackets follow the parameter's name.
    let (base, brackets) = match pointer.trim_end().ends_with(']') {
        true => pointer.split_at(pointer.find('[').unwrap_or(pointer.len())),
        false => (pointer, ""),
    };
    let probe = format!(
        "static void __ps4abi_probe({base} __ps4abi_p{brackets}) {{\n\
         \ttypedef __typeof__(*__ps4abi_p) __ps4abi_pointee;\n\
         \t(void)sizeof(__ps4abi_pointee);\n}}\n"
    );
    let decls = c.ast(&probe, "__ps4abi_pointee")?;
    let ty = decls
        .iter()
        .find(|d| d["name"] == "__ps4abi_pointee")
        .map(|d| {
            d["type"]["desugaredQualType"]
                .as_str()
                .or(d["type"]["qualType"].as_str())
                .unwrap_or("")
                .to_string()
        })
        .ok_or_else(|| format!("clang declared no pointee for `{pointer}`"))?;
    let ty = unqualified(&ty);
    match ty.strip_prefix("struct ") {
        Some(tag) if tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => {
            Ok(Ok(tag.to_string()))
        }
        _ => Ok(Err(format!(
            "`{pointer}` points to `{ty}`, which is not a structure with a tag"
        ))),
    }
}

/// Compile `source` against the tree's headers for amd64, after the probe's includes, with the pinned
/// clang in `bin`: `Ok` when it compiles, else the first error. How a test holds a [`Layout`] to
/// `offsetof` and `sizeof` in a compile of its own.
pub fn compiles(tree: &Tree, bin: &Path, source: &str) -> Result<(), String> {
    Compiler::new(tree, bin)?.run(source, &[]).map(|_| ())
}

/// The structure `pointer` points to, from the tree's headers laid out for amd64. A structure the
/// probe cannot resolve, one with a named bitfield or an anonymous member, or one clang's AST and
/// layout disagree about, is an error naming why.
pub fn read(tree: &Tree, bin: &Path, pointer: &str) -> Result<Layout, String> {
    read_struct(tree, bin, pointer)?
}

/// As [`read`], but `Ok(Err(why))` where `pointer` points to no structure with a tag (`char *`,
/// `int[2]`), apart from an error reading one: a layout of such an argument has nothing of
/// FreeBSD's to be held to (ps4-abi ABI-146).
pub fn read_struct(
    tree: &Tree,
    bin: &Path,
    pointer: &str,
) -> Result<Result<Layout, String>, String> {
    let c = Compiler::new(tree, bin)?;
    let tag = match pointee_tag(&c, pointer)? {
        Ok(tag) => tag,
        Err(not) => return Ok(Err(not)),
    };
    let use_it = format!("int __ps4abi_size = sizeof(struct {tag});\n");
    let record = c
        .ast(&use_it, &tag)?
        .into_iter()
        .find(|d| {
            d["kind"] == "RecordDecl"
                && d["name"] == tag.as_str()
                && d["tagUsed"] == "struct"
                && d["completeDefinition"] == true
        })
        .ok_or_else(|| format!("no definition of struct {tag} in {}", tree.label()))?;
    let mut locations = Locations::default();
    let (file, offset, _) = locations
        .read(&record["loc"])
        .ok_or_else(|| format!("struct {tag} has no location"))?;
    let (header, text) = c.in_tree(&file).ok_or_else(|| {
        format!("struct {tag} is defined in {file}, which is not in the pinned tree")
    })?;
    let line = line_of(&text, offset);
    let mut fields = Vec::new();
    locations.read(&record["range"]["begin"]);
    locations.read(&record["range"]["end"]);
    for child in record["inner"].as_array().into_iter().flatten() {
        locations.walk(child, 1, &mut fields);
    }

    // clang's layout of the structure, and of a one-member wrapper around each member's type, whose
    // size is the member's.
    let mut probe = use_it.clone();
    let mut named = Vec::new();
    for (i, (field, _)) in fields.iter().enumerate() {
        let name = field["name"].as_str().unwrap_or("");
        if field["isBitfield"] == true {
            if name.is_empty() {
                continue;
            }
            return Err(format!(
                "struct {tag} has a bitfield, {name}, which no byte-wise field can declare"
            ));
        }
        if name.is_empty() {
            return Err(format!("struct {tag} has an anonymous member"));
        }
        probe.push_str(&format!(
            "struct __ps4abi_member_{i} {{ __typeof__(((struct {tag} *)0)->{name}) m; }};\n\
             int __ps4abi_member_size_{i} = sizeof(struct __ps4abi_member_{i});\n"
        ));
        // clang's JSON resolves typedefs at the top of a type only, so an array's element is asked
        // for on its own: `__uint32_t[4]` is `unsigned int` four times.
        if top_type(field).ends_with(']') {
            probe.push_str(&format!(
                "struct __ps4abi_elem_{i} {{ __typeof__(((struct {tag} *)0)->{name}[0]) e; }};\n\
                 int __ps4abi_elem_size_{i} = sizeof(struct __ps4abi_elem_{i});\n"
            ));
        }
        named.push(i);
    }
    let dumped = record_layouts(&c.run(&probe, &["-Xclang", "-fdump-record-layouts"])?);
    let elements: Vec<Value> = if probe.contains("__ps4abi_elem_") {
        c.ast(&probe, "__ps4abi_elem_")?
    } else {
        Vec::new()
    };
    let element = |i: usize| -> Option<(String, u64)> {
        let wrapper = elements
            .iter()
            .find(|d| d["kind"] == "RecordDecl" && d["name"] == format!("__ps4abi_elem_{i}"))?;
        let ty = top_type(&wrapper["inner"][0]);
        let size = dumped
            .iter()
            .find(|d| d.record == format!("struct __ps4abi_elem_{i}"))?
            .size?;
        Some((ty, size))
    };
    let block = |record: &str| dumped.iter().find(|d| d.record == record);
    let own = block(&format!("struct {tag}"))
        .ok_or_else(|| format!("clang dumped no layout of struct {tag}"))?;
    let size = own
        .size
        .ok_or_else(|| format!("clang's layout of struct {tag} has no size"))?;
    let laid: Vec<&(String, String)> = own.members.iter().filter(|(n, _)| !n.is_empty()).collect();
    let mut members = Vec::new();
    for (k, &i) in named.iter().enumerate() {
        let (field, (file, offset, macro_)) = &fields[i];
        let name = field["name"].as_str().unwrap_or("");
        // ⚠ The AST and the layout are two readings of one header; a member one has and the other
        // has not, or in another order, is a reason to propose nothing.
        let Some((laid_name, laid_offset)) = laid.get(k) else {
            return Err(format!(
                "clang's layout of struct {tag} lacks {name}, which its AST declares"
            ));
        };
        if laid_name != name {
            return Err(format!(
                "clang's AST of struct {tag} has {name} where its layout has {laid_name}"
            ));
        }
        let at: u64 = laid_offset
            .parse()
            .map_err(|_| format!("struct {tag}.{name}: offset {laid_offset:?}"))?;
        let member_size = block(&format!("struct __ps4abi_member_{i}"))
            .and_then(|d| d.size)
            .ok_or_else(|| format!("clang gave no size for struct {tag}.{name}"))?;
        let (member_header, member_text) = c
            .in_tree(file)
            .ok_or_else(|| format!("struct {tag}.{name} is declared outside the pinned tree"))?;
        // The member's place is held to the header's own text: its name is written there.
        if !macro_
            && member_text
                .get(*offset..)
                .is_none_or(|t| !t.starts_with(name))
        {
            return Err(format!(
                "clang places struct {tag}.{name} at {member_header} byte {offset}, where the header \
                 does not spell it"
            ));
        }
        if member_header != header {
            return Err(format!(
                "struct {tag}.{name} is declared in {member_header}, not beside the structure"
            ));
        }
        let freebsd = field["type"]["qualType"].as_str().unwrap_or("").to_string();
        let canonical = match element(i) {
            Some((ty, each)) if each > 0 => format!("{ty}[{}]", member_size / each),
            _ => top_type(field),
        };
        let spelling = spelling_for(&canonical, member_size);
        let sized = type_size(&spelling, &BTreeMap::new());
        if sized != Some(member_size) {
            return Err(format!(
                "struct {tag}.{name}: `{spelling}` is {sized:?} bytes where clang lays out \
                 {member_size}"
            ));
        }
        members.push(Member {
            name: name.to_string(),
            offset: at,
            size: member_size,
            freebsd,
            canonical,
            spelling,
            line: line_of(&member_text, *offset),
        });
    }
    if laid.len() != members.len() {
        return Err(format!(
            "clang's layout of struct {tag} has {} named members and its AST {}",
            laid.len(),
            members.len()
        ));
    }
    let mut end = 0;
    for m in &members {
        if m.offset < end || m.offset + m.size > size {
            return Err(format!(
                "struct {tag}.{name} at {} of {} bytes overlaps what precedes it or runs past {size}",
                m.offset,
                m.size,
                name = m.name
            ));
        }
        end = m.offset + m.size;
    }
    Ok(Ok(Layout {
        tag,
        header,
        line,
        size,
        members,
        commit: tree.commit.clone(),
        tree: tree.label(),
    }))
}

// --- a type a manual page names, resolved for the decompiler (ps4-abi ABI-159) -----------------------------

/// Each of `names` as the tree's headers declare it, the typedefs at its top resolved for amd64
/// (`pthread_once_t` is `struct pthread_once`, `socklen_t` is `unsigned int`), or why it has none:
/// one compile of every name, and one per name where that one fails.
pub fn canonical_types(
    tree: &Tree,
    bin: &Path,
    names: &[String],
) -> Result<std::collections::BTreeMap<String, Result<String, String>>, String> {
    let c = Compiler::new(tree, bin)?;
    let read = |names: &[&String]| -> Result<Vec<(String, String)>, String> {
        let mut probe = String::new();
        for (i, n) in names.iter().enumerate() {
            probe.push_str(&format!("typedef {n} __ps4abi_type_{i};\n"));
        }
        let decls = c.ast(&probe, "__ps4abi_type_")?;
        Ok(names
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                let d = decls
                    .iter()
                    .find(|d| d["name"] == format!("__ps4abi_type_{i}").as_str())?;
                Some(((*n).clone(), unqualified(&top_type(d))))
            })
            .collect())
    };
    let mut out = std::collections::BTreeMap::new();
    let mut all: Vec<&String> = Vec::new();
    for n in names {
        match one_line(n) {
            Ok(()) => all.push(n),
            Err(why) => {
                out.insert(n.clone(), Err(why));
            }
        }
    }
    match read(&all) {
        Ok(found) => out.extend(found.into_iter().map(|(n, t)| (n, Ok(t)))),
        Err(_) => {
            for n in &all {
                out.insert(
                    (*n).clone(),
                    read(&[*n]).and_then(|f| {
                        f.into_iter()
                            .next()
                            .map(|(_, t)| t)
                            .ok_or_else(|| format!("clang declared no type for {n}"))
                    }),
                );
            }
        }
    }
    for n in names {
        out.entry(n.clone())
            .or_insert_with(|| Err(format!("{} declares no type {n}", tree.label())));
    }
    Ok(out)
}

/// What [`PinnedTypes`] has laid out: each structure by the tree's commit and its tag.
type Laid = std::collections::BTreeMap<(String, String), Result<Layout, String>>;

/// What [`PinnedTypes`] has resolved: each type name by the tree's commit and the name.
type Resolved = std::collections::BTreeMap<(String, String), Result<String, String>>;

/// The pinned trees' headers as the decompiler reads their types: each structure laid out and each
/// name resolved once per tree by this instance, and remembered.
pub struct PinnedTypes {
    trees: Vec<Tree>,
    bin: PathBuf,
    laid: std::sync::Mutex<Laid>,
    seen: std::sync::Mutex<Resolved>,
}

impl PinnedTypes {
    pub fn new(trees: Vec<Tree>, bin: PathBuf) -> PinnedTypes {
        PinnedTypes {
            trees,
            bin,
            laid: Default::default(),
            seen: Default::default(),
        }
    }

    /// `struct <tag>` of the tree labelled `tree` ([`Tree::label`]).
    pub fn layout(&self, tree: &str, tag: &str) -> Result<Layout, String> {
        let t = self
            .trees
            .iter()
            .find(|t| t.label() == tree)
            .ok_or_else(|| format!("no pinned tree is {tree}"))?;
        let key = (t.commit.clone(), tag.to_string());
        if let Some(done) = self.laid.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return done;
        }
        let done = read(t, &self.bin, &format!("struct {tag} *"));
        if let Ok(mut m) = self.laid.lock() {
            m.insert(key, done.clone());
        }
        done
    }

    /// Each of `names` in the tree labelled `tree`, as [`canonical_types`] resolves it.
    pub fn canonical(
        &self,
        tree: &str,
        names: &[String],
    ) -> std::collections::BTreeMap<String, Result<String, String>> {
        let Some(t) = self.trees.iter().find(|t| t.label() == tree) else {
            return names
                .iter()
                .map(|n| (n.clone(), Err(format!("no pinned tree is {tree}"))))
                .collect();
        };
        let key = |n: &str| (t.commit.clone(), n.to_string());
        let known = self.seen.lock().map(|m| m.clone()).unwrap_or_default();
        let missing: Vec<String> = names
            .iter()
            .filter(|n| !known.contains_key(&key(n)))
            .cloned()
            .collect();
        let mut fresh = std::collections::BTreeMap::new();
        if !missing.is_empty() {
            fresh = canonical_types(t, &self.bin, &missing).unwrap_or_else(|why| {
                missing
                    .iter()
                    .map(|n| (n.clone(), Err(why.clone())))
                    .collect()
            });
            if let Ok(mut m) = self.seen.lock() {
                for (n, r) in &fresh {
                    m.insert(key(n), r.clone());
                }
            }
        }
        names
            .iter()
            .map(|n| {
                let r = fresh
                    .get(n)
                    .or_else(|| known.get(&key(n)))
                    .cloned()
                    .unwrap_or_else(|| Err(format!("{n} was not resolved")));
                (n.clone(), r)
            })
            .collect()
    }
}

// --- a header source looked up in the pinned tree (ps4-abi decision-21's amendment, ABI-97) ----------------

fn declaration(tree: &Tree, bin: &Path, name: &str) -> Result<String, String> {
    one_line(name)?;
    let c = Compiler::new(tree, bin)?;
    let probe = |ty: &str| {
        format!("typedef {ty} __atlas_type;\ntypedef char __atlas_complete[sizeof(__atlas_type) ? 1 : -1];\n")
    };
    // sizeof requires a real definition: C alone permits a pointer to an invented tag.
    let (source, alias) = if c.run(&probe(name), &[]).is_ok() {
        (probe(name), String::new())
    } else if name.split_whitespace().count() == 1
        && c.run(&probe(&format!("struct {name}")), &[]).is_ok()
    {
        let alias = format!("typedef struct {name} {name};\n");
        (format!("{alias}{}", probe(name)), alias)
    } else {
        return Err(format!("{} declares no complete type {name}", tree.label()));
    };
    // Many FreeBSD headers require sys/types.h first. Search the existing catalog prelude,
    // retaining only a pair that actually declares the type in both consumer languages.
    for header in PRELUDE {
        let mut includes = vec![PRELUDE[0]];
        if *header != includes[0] {
            includes.push(header);
        }
        let strict = ["-Wall", "-Wextra", "-Werror", "-pedantic"];
        let cxx = ["-x", "c++", "-std=c++17"];
        if c.run_including(&source, &strict, &includes).is_ok()
            && c.run_including(
                &source,
                &[strict.as_slice(), cxx.as_slice()].concat(),
                &includes,
            )
            .is_ok()
        {
            let mut out = includes
                .iter()
                .map(|h| format!("#include <{h}>\n"))
                .collect::<String>();
            out.push_str(&alias);
            return Ok(out);
        }
    }
    Err(format!(
        "{name} has no standalone C and C++ declaration in {}",
        tree.label()
    ))
}

/// The FreeBSD trees `pins.toml` pins, laid out by the pinned clang in `bin`, as `ps4-abi check`
/// looks up a `freebsd` header source in them. Each structure is laid out once.
pub struct PinnedHeaders {
    trees: Vec<Tree>,
    bin: PathBuf,
    laid: std::sync::Mutex<Laid>,
    /// Whether some tree declares a type, by its name.
    declared: std::sync::Mutex<std::collections::BTreeMap<String, bool>>,
    declarations: std::sync::Mutex<BTreeMap<String, Result<String, String>>>,
    /// The constant families, each read once.
    families: crate::constants::Pinned,
}

impl PinnedHeaders {
    pub fn new(trees: Vec<Tree>, bin: PathBuf) -> PinnedHeaders {
        PinnedHeaders {
            families: crate::constants::Pinned::new(trees.clone(), bin.clone()),
            trees,
            bin,
            laid: Default::default(),
            declared: Default::default(),
            declarations: Default::default(),
        }
    }

    /// `struct <tag>` of `tree`, laid out once.
    pub fn layout(&self, tree: &Tree, tag: &str) -> Result<Layout, String> {
        let key = (tree.commit.clone(), tag.to_string());
        if let Some(done) = self.laid.lock().ok().and_then(|m| m.get(&key).cloned()) {
            return done;
        }
        let done = read(tree, &self.bin, &format!("struct {tag} *"));
        if let Ok(mut m) = self.laid.lock() {
            m.insert(key, done.clone());
        }
        done
    }

    /// Whether some pinned tree declares the type `name`, as [`canonical_types`] resolves it.
    pub fn declares_type(&self, name: &str) -> bool {
        if let Some(known) = self.declared.lock().ok().and_then(|m| m.get(name).copied()) {
            return known;
        }
        let found = self.trees.iter().any(|t| {
            canonical_types(t, &self.bin, &[name.to_string()])
                .is_ok_and(|m| m.get(name).is_some_and(Result::is_ok))
        });
        if let Ok(mut m) = self.declared.lock() {
            m.insert(name.to_string(), found);
        }
        found
    }

    /// Includes declaring `name`, selected from the same prelude that resolves the catalog's
    /// types, and verified in C and C++. Bare structure tags also receive their C typedef.
    /// Nothing is guessed from the host, nor is there a second list of supported type names.
    pub fn type_declaration(&self, name: &str) -> Result<String, String> {
        if let Some(done) = self
            .declarations
            .lock()
            .ok()
            .and_then(|m| m.get(name).cloned())
        {
            return done;
        }
        let done = self
            .trees
            .first()
            .ok_or_else(|| "no pinned FreeBSD headers were given".to_string())
            .and_then(|tree| declaration(tree, &self.bin, name));
        if let Ok(mut m) = self.declarations.lock() {
            m.insert(name.to_string(), done.clone());
        }
        done
    }

    /// The constant family `prefix` of `header` in the tree named `tree`, read from the tree itself
    /// ([`crate::constants::Pinned`]).
    pub fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<crate::constants::Family, String> {
        crate::constants::Families::family(&self.families, tree, header, prefix)
    }

    /// The second names of that family ([`crate::constants::Families::second_names`]).
    pub fn second_names(&self, tree: &str, header: &str, prefix: &str) -> BTreeMap<String, String> {
        crate::constants::Families::second_names(&self.families, tree, header, prefix)
    }

    /// The member a `freebsd` header source cites: `at` is `<path>.h:<line>` in the tree pinned at
    /// the full `commit`, and the line must declare a member of the structure it is inside.
    pub fn member(&self, commit: &str, at: &str) -> Result<Member, String> {
        let tree = self
            .trees
            .iter()
            .find(|t| t.commit == commit)
            .ok_or_else(|| format!("no FreeBSD tree is pinned at the full commit {commit:?}"))?;
        let (path, line) = at
            .rsplit_once(':')
            .and_then(|(p, l)| Some((p, l.parse::<usize>().ok()?)))
            .ok_or_else(|| format!("{at:?} is not <path>.h:<line>"))?;
        let file = tree.checkout()?.join(path);
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("{} in {}: {e}", path, tree.label()))?;
        let tag = enclosing_tag(&text, line)
            .ok_or_else(|| format!("line {line} of {path} is inside no structure"))?;
        let layout = self.layout(tree, &tag)?;
        if layout.header != path {
            return Err(format!(
                "struct {tag} is defined in {}, not in {path}",
                layout.header
            ));
        }
        layout
            .members
            .iter()
            .find(|m| m.line == line)
            .cloned()
            .ok_or_else(|| format!("line {line} of {path} declares no member of struct {tag}"))
    }
}

/// The tag of the last `struct <tag> {` that opens on or before line `line` of `text`.
fn enclosing_tag(text: &str, line: usize) -> Option<String> {
    text.lines()
        .take(line)
        .filter_map(|l| {
            let rest = l.trim_start().strip_prefix("struct")?;
            let tag = rest.trim_start().split('{').next()?.trim();
            let ident =
                !tag.is_empty() && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            (ident && rest.contains('{')).then(|| tag.to_string())
        })
        .last()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_layout_dump_is_read_to_its_direct_members() {
        let text = "\n*** Dumping AST Record Layout\n         0 | struct stat\n         0 |   __dev_t st_dev\n\
                    24 |   struct timespec st_atim\n        24 |     time_t tv_sec\n\
                    120:- |   unsigned int \n           | [sizeof=120, align=8]\n";
        let d = record_layouts(text);
        assert_eq!(1, d.len());
        assert_eq!("struct stat", d[0].record);
        assert_eq!(Some(120), d[0].size);
        assert_eq!(
            vec![
                ("st_dev".to_string(), "0".to_string()),
                ("st_atim".to_string(), "24".to_string()),
                (String::new(), "120:-".to_string())
            ],
            d[0].members
        );
    }

    /// Every fixed-width spelling a member may take is one the shared table sizes (one table,
    /// decision-3), and at the size of its canonical type; the control, a spelling outside the
    /// table, is not sized, so a member spelled so would be refused.
    #[test]
    fn every_fixed_spelling_is_sized_by_the_shared_table() {
        let sizes: BTreeMap<&str, u64> = atlas_shared::types::sized_spellings().collect();
        for (canonical, spelling) in FIXED {
            let size = type_size(spelling, &BTreeMap::new());
            assert!(
                size.is_some(),
                "{spelling} (for {canonical}) is not in the table"
            );
            assert_eq!(size, sizes.get(spelling).copied(), "{spelling}");
        }
        assert_eq!(None, type_size("uint128_t", &BTreeMap::new()));
        assert_eq!(None, type_size("struct timespec", &BTreeMap::new()));
    }

    #[test]
    fn each_canonical_type_has_a_spelling_of_its_size() {
        for (canonical, size, want) in [
            ("unsigned int", 4, "uint32_t"),
            ("long", 8, "int64_t"),
            ("unsigned int[4]", 16, "uint32_t[4]"),
            ("char *", 8, "char *"),
            ("void (*)(int)", 8, "void *"),
            ("struct timespec", 16, "uint8_t[16]"),
            ("const unsigned short", 2, "uint16_t"),
        ] {
            let got = spelling_for(canonical, size);
            assert_eq!(want, got);
            assert_eq!(Some(size), type_size(&got, &BTreeMap::new()), "{got}");
        }
    }
}
