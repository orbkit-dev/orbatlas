//! `cargo xtask bootstrap [--verify]`: every input pins.toml pins, fetched, built and verified where
//! ps4-abi's scripts put them (atlas-testkit's `pins::Cache`), so a cache those scripts filled is
//! used as it is (ATL-5.1). Rust in place of ps4-abi's scripts/fetch-*.sh; it runs git, curl, tar,
//! the pinned clang and mandoc's own configure and make, and no shell of ours.
//!
//! ⚠ Nothing that is there is deleted. A tree, a toolchain or a checkout that is there but wrong is
//! an error saying what is wrong with it, for a person to see to; only a build's own products (a
//! Ghidra or mandoc build that no longer verifies) are made again. `--verify` fetches and builds
//! nothing: every input must be there and verify.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use atlas_testkit::pins::{self, Cache, Pins, Tree};

pub fn run(args: &[String]) -> Result<(), String> {
    let verify = match args {
        [] => false,
        [a] if a == "--verify" => true,
        other => {
            return Err(format!(
                "bootstrap takes --verify or nothing, not {other:?}"
            ))
        }
    };
    run_selected(verify, true)
}

/// CI may omit Ghidra only when all its consumers run on macOS instead. Ordinary bootstrap
/// always includes it; neither path accepts a different SLA digest.
pub fn run_selected(verify: bool, with_ghidra: bool) -> Result<(), String> {
    let pins = Pins::workspace()?;
    let found = pins.disagreements(&pins::workspace_root());
    if !found.is_empty() {
        return Err(format!("pins.toml:\n  {}", found.join("\n  ")));
    }
    let cache = Cache::from_env()?;
    let mut failed = Vec::new();
    let selected = if with_ghidra {
        inputs(&pins, &cache, verify)
    } else {
        selected_inputs(&pins, &cache, verify, false)
    };
    for (what, result) in selected {
        match result {
            Ok(said) => println!("{what}: {said}"),
            Err(why) => {
                eprintln!("{what}: {why}");
                failed.push(what);
            }
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!("bootstrap: {} did not verify", failed.join(", ")))
    }
}

/// Each input by name, fetched (unless `verify`) and verified, in the order they depend on each
/// other: Ghidra and mandoc are built with the LLVM.
pub fn inputs(pins: &Pins, cache: &Cache, verify: bool) -> Vec<(String, Result<String, String>)> {
    selected_inputs(pins, cache, verify, true)
}

fn selected_inputs(
    pins: &Pins,
    cache: &Cache,
    verify: bool,
    with_ghidra: bool,
) -> Vec<(String, Result<String, String>)> {
    let mut out = Vec::new();
    for tree in &pins.freebsd {
        out.push((
            format!("freebsd {}", tree.name),
            freebsd(tree, &cache.freebsd(tree), verify),
        ));
    }
    out.push(("llvm".into(), llvm(pins, cache, verify)));
    if with_ghidra {
        out.push(("ghidra".into(), ghidra(pins, cache, verify)));
    }
    out.push(("mandoc".into(), mandoc(pins, cache, verify)));
    out.push(("ps4libdoc".into(), ps4libdoc(pins, cache, verify)));
    out.push(("sce_symbols".into(), sce_symbols(pins, cache, verify)));
    out
}

// --- running things -------------------------------------------------------------------------------

/// `git -C dir`, without any GIT_* variable: a hook's GIT_DIR must not aim it elsewhere.
fn git(dir: &Path) -> Command {
    let mut c = atlas_testkit::git::git();
    c.arg("-C").arg(dir);
    c
}

/// `cmd` run to completion: its stdout, or an error with its stderr.
fn output(cmd: &mut Command) -> Result<String, String> {
    let what = format!("{:?}", cmd.get_program());
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(format!(
            "{what} {:?}: {}{}",
            cmd.get_args().collect::<Vec<_>>(),
            String::from_utf8_lossy(&out.stderr).trim(),
            String::from_utf8_lossy(&out.stdout).trim()
        ))
    }
}

fn curl(url: &str, to: &Path) -> Result<(), String> {
    let part = to.with_extension("part");
    output(
        Command::new("curl")
            .args([
                "--fail",
                "--location",
                "--retry",
                "3",
                "--silent",
                "--show-error",
            ])
            .arg("--output")
            .arg(&part)
            .arg(url),
    )?;
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// A scratch directory of this process, removed when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new(what: &str) -> Result<Scratch, String> {
        let dir =
            std::env::temp_dir().join(format!("atlas-bootstrap-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Scratch(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn jobs() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

/// The macOS SDK, which gives the pinned clang its C library; `None` elsewhere.
fn macos_sdk() -> Result<Option<String>, String> {
    if cfg!(target_os = "macos") {
        let sdk = output(Command::new("xcrun").arg("--show-sdk-path"))?;
        Ok(Some(sdk.trim().to_string()))
    } else {
        Ok(None)
    }
}

// --- the FreeBSD trees ----------------------------------------------------------------------------

/// What of each tree is checked out.
pub const FREEBSD_PATHS: &[&str] = &[
    "include",
    "lib/libc",
    "lib/libthr",
    "lib/msun",
    "share/man/man2",
    "share/man/man3",
    "sys/sys",
    "sys/amd64/include",
    "sys/x86/include",
    "sys/kern/syscalls.master",
];

/// `None` when the sparse checkout at `dir` is at `commit` with every one of `paths` the commit has
/// checked out and no tracked file changed; else what is wrong. An untracked file is no fault.
fn sparse_fault<S: AsRef<str>>(dir: &Path, commit: &str, paths: &[S]) -> Option<String> {
    let have = output(git(dir).args(["rev-parse", "HEAD"]))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if have != commit {
        let have = if have.is_empty() { "missing" } else { &have };
        return Some(format!("not at {commit} ({have})"));
    }
    for p in paths.iter().map(AsRef::as_ref) {
        // A path the commit does not have (share/man/man2 in FreeBSD 11) is not wanted on disk.
        let in_commit = git(dir)
            .args(["rev-parse", "-q", "--verify", &format!("HEAD:{p}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if in_commit && !dir.join(p).exists() {
            return Some(format!("no {p} checked out"));
        }
    }
    match output(git(dir).args(["status", "--porcelain", "--untracked-files=no"])) {
        Err(e) => Some(format!("unreadable: {e}")),
        Ok(s) if !s.trim().is_empty() => Some(format!(
            "changed since the checkout: {}",
            s.lines().next().unwrap_or_default()
        )),
        Ok(_) => None,
    }
}

/// The tree `tree` at `dir`: fetched sparsely when `dir` is not there (unless `verify`), refused
/// when it is there and wrong.
pub fn freebsd(tree: &Tree, dir: &Path, verify: bool) -> Result<String, String> {
    sparse(&tree.source, &tree.commit, FREEBSD_PATHS, dir, verify)
}

/// `paths` of `source` at `commit`, checked out sparsely into `dir` when it is not there (unless
/// `verify`), refused when it is there and wrong: a checkout that is there is never fetched again.
fn sparse<S: AsRef<str>>(
    source: &str,
    commit: &str,
    paths: &[S],
    dir: &Path,
    verify: bool,
) -> Result<String, String> {
    let Some(why) = sparse_fault(dir, commit, paths) else {
        return Ok(format!("{} at {commit}", dir.display()));
    };
    if dir.exists() {
        return Err(format!(
            "{} is {why}; not deleted: see to it by hand, or remove it and run `cargo xtask bootstrap`",
            dir.display()
        ));
    }
    if verify {
        return Err(format!(
            "{} is {why}; run `cargo xtask bootstrap`",
            dir.display()
        ));
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    output(git(dir).args(["init", "-q"]))?;
    output(git(dir).args(["remote", "add", "origin", source]))?;
    output(
        git(dir)
            .args(["sparse-checkout", "set", "--no-cone"])
            .args(paths.iter().map(AsRef::as_ref)),
    )?;
    output(git(dir).args([
        "fetch",
        "-q",
        "--depth",
        "1",
        "--filter=blob:none",
        "origin",
        commit,
    ]))?;
    output(git(dir).args(["checkout", "-q", "FETCH_HEAD"]))?;
    match sparse_fault(dir, commit, paths) {
        None => Ok(format!("fetched into {} at {commit}", dir.display())),
        Some(why) => Err(format!("fetched, but {} is {why}", dir.display())),
    }
}

// --- LLVM -----------------------------------------------------------------------------------------

/// The first line `clang --version` prints.
fn clang_version(bin: &Path) -> Result<String, String> {
    let out = output(Command::new(bin.join("clang")).arg("--version"))?;
    Ok(out.lines().next().unwrap_or_default().to_string())
}

/// The version number in `clang --version`'s first line.
fn version_in(line: &str) -> Option<&str> {
    let rest = &line[line.find("version ")? + "version ".len()..];
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    Some(&rest[..end])
}

/// The pinned release unpacked, from an archive whose sha256 is the pinned one: one already in a
/// cache (ps4-abi's or orbsdk's), else one downloaded.
pub fn llvm(pins: &Pins, cache: &Cache, verify: bool) -> Result<String, String> {
    let host = pins::host().ok_or("no LLVM is pinned for this host")?;
    let (file, want) = pins
        .llvm
        .archives
        .get(host)
        .ok_or_else(|| format!("pins.toml has no [llvm.{host}]"))?;
    let root = cache.llvm(&pins.llvm, host);
    if !root.join("bin/clang").is_file() {
        if root.exists() {
            return Err(format!(
                "{} has no bin/clang; not deleted: see to it by hand",
                root.display()
            ));
        }
        if verify {
            return Err(format!(
                "{} is missing; run `cargo xtask bootstrap`",
                root.display()
            ));
        }
        let dirs = cache.llvm_archives();
        let mut archive = None;
        for dir in &dirs {
            let a = dir.join(file);
            if a.is_file() && atlas_testkit::sha256_file(&a)? == *want {
                archive = Some(a);
                break;
            }
        }
        let archive = match archive {
            Some(a) => a,
            None => {
                let a = dirs[0].join(file);
                std::fs::create_dir_all(&dirs[0])
                    .map_err(|e| format!("{}: {e}", dirs[0].display()))?;
                curl(&format!("{}/{file}", pins.llvm.source), &a)?;
                let got = atlas_testkit::sha256_file(&a)?;
                if got != *want {
                    return Err(format!("{} is {got}, pins.toml says {want}", a.display()));
                }
                a
            }
        };
        let parent = root.parent().ok_or("the LLVM root has no parent")?;
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        let stage = parent.join(format!(".stage-{}", std::process::id()));
        std::fs::create_dir_all(&stage).map_err(|e| format!("{}: {e}", stage.display()))?;
        let unpacked = (|| {
            output(
                Command::new("tar")
                    .arg("-xf")
                    .arg(&archive)
                    .arg("-C")
                    .arg(&stage),
            )?;
            let tops: Vec<PathBuf> = std::fs::read_dir(&stage)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            match tops.as_slice() {
                [top] if top.join("bin/clang").is_file() => {
                    std::fs::rename(top, &root).map_err(|e| format!("{}: {e}", root.display()))
                }
                _ => Err(format!("{file} holds no one directory with bin/clang")),
            }
        })();
        let _ = std::fs::remove_dir_all(&stage);
        unpacked?;
    }
    let line = clang_version(&root.join("bin"))?;
    match version_in(&line) {
        Some(v) if v == pins.llvm.version => Ok(format!("{}, clang {v}", root.display())),
        got => Err(format!(
            "{}/bin/clang reports {got:?}, pins.toml says {}",
            root.display(),
            pins.llvm.version
        )),
    }
}

// --- Ghidra's decompiler --------------------------------------------------------------------------

/// The Makefile's partition of the sources at the pinned commit.
const CORE: &[&str] = &[
    "xml",
    "marshal",
    "space",
    "float",
    "address",
    "pcoderaw",
    "translate",
    "opcodes",
    "globalcontext",
];
const DECCORE: &[&str] = &[
    "capability",
    "architecture",
    "options",
    "graph",
    "cover",
    "block",
    "cast",
    "typeop",
    "database",
    "cpool",
    "comment",
    "stringmanage",
    "modelrules",
    "fspec",
    "action",
    "loadimage",
    "grammar",
    "varnode",
    "op",
    "type",
    "variable",
    "varmap",
    "jumptable",
    "emulate",
    "emulateutil",
    "flow",
    "userop",
    "expression",
    "multiprecision",
    "funcdata",
    "funcdata_block",
    "funcdata_op",
    "funcdata_varnode",
    "unionresolve",
    "pcodeinject",
    "heritage",
    "prefersplit",
    "rangeutil",
    "ruleaction",
    "subflow",
    "blockaction",
    "merge",
    "double",
    "transform",
    "constseq",
    "bitfield",
    "coreaction",
    "condexe",
    "override",
    "dynamic",
    "crc32",
    "prettyprint",
    "printlanguage",
    "printc",
    "printjava",
    "memstate",
    "opbehavior",
    "paramid",
    "signature",
];
const SLEIGH: &[&str] = &[
    "sleigh",
    "pcodeparse",
    "pcodecompile",
    "sleighbase",
    "slghsymbol",
    "slghpatexpress",
    "slghpattern",
    "semantics",
    "context",
    "slaformat",
    "compression",
    "filemanage",
];
const GHIDRA: &[&str] = &[
    "ghidra_arch",
    "inject_ghidra",
    "ghidra_translate",
    "loadimage_ghidra",
    "typegrp_ghidra",
    "database_ghidra",
    "ghidra_context",
    "cpool_ghidra",
    "ghidra_process",
    "comment_ghidra",
    "string_ghidra",
    "signature_ghidra",
];
const SLACOMP: &[&str] = &["slgh_compile", "slghparse", "slghscan"];
const SPECIAL: &[&str] = &["consolemain", "sleighexample", "test"];
/// Left out of decomp: they need GNU libbfd, and the image reaches decomp as XML.
const BFD: &[&str] = &["bfd_arch", "loadimage_bfd", "analyzesigs", "codedata"];
/// What decomp reads beside x86-64.sla.
const SPECS: &[&str] = &["x86-64.pspec", "x86-64-gcc.cspec", "x86.ldefs"];

fn sleighhome_languages(root: &Path) -> PathBuf {
    root.join("sleighhome/Ghidra/Processors/x86/data/languages")
}

/// `None` when the build at `root` is the pinned one: the checkout at the commit, both programs,
/// the specs as checked out, an x86-64.sla of the pinned sha256 that the sleigh built here still
/// compiles, and a decomp that decompiles `lea eax, [rdi+5]; ret`. Else what is wrong.
pub fn ghidra_fault(pins: &Pins, root: &Path) -> Option<String> {
    let g = &pins.ghidra;
    let have = output(git(&root.join("src")).args(["rev-parse", "HEAD"]))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if have != g.commit {
        return Some(format!(
            "{}/src is not at {} ({have:?})",
            root.display(),
            g.commit
        ));
    }
    for exe in ["decomp", "sleigh"] {
        if !root.join("bin").join(exe).is_file() {
            return Some(format!("no {}/bin/{exe}", root.display()));
        }
    }
    let home = sleighhome_languages(root);
    let languages = root.join("src").join(&g.languages);
    for f in SPECS {
        if std::fs::read(languages.join(f)).ok() != std::fs::read(home.join(f)).ok() {
            return Some(format!(
                "{} is missing or differs from the checkout's",
                home.join(f).display()
            ));
        }
    }
    match atlas_testkit::sha256_file(&home.join("x86-64.sla")) {
        Ok(s) if s == g.sla_sha256 => {}
        Ok(s) => {
            return Some(format!(
                "x86-64.sla is {s}, pins.toml says {}",
                g.sla_sha256
            ))
        }
        Err(e) => return Some(e),
    }
    let tmp = match Scratch::new("ghidra") {
        Ok(t) => t,
        Err(e) => return Some(e),
    };
    let sla = tmp.0.join("x86-64.sla");
    if let Err(e) = output(
        Command::new(root.join("bin/sleigh"))
            .arg(languages.join("x86-64.slaspec"))
            .arg(&sla),
    ) {
        return Some(format!("bin/sleigh does not compile x86-64.slaspec: {e}"));
    }
    match atlas_testkit::sha256_file(&sla) {
        Ok(s) if s == g.sla_sha256 => {}
        Ok(s) => {
            return Some(format!(
                "bin/sleigh compiles x86-64.slaspec to {s}, pins.toml says {}",
                g.sla_sha256
            ))
        }
        Err(e) => return Some(e),
    }
    let image = tmp.0.join("smoke.xml");
    let xml = "<binaryimage arch=\"x86:LE:64:default:gcc\">\n\
        <bytechunk space=\"ram\" offset=\"0x1000\" readonly=\"true\">\n8d4705c3\n</bytechunk>\n\
        <symbol space=\"ram\" offset=\"0x1000\" name=\"smoke\"/>\n</binaryimage>\n";
    if let Err(e) = std::fs::write(&image, xml) {
        return Some(e.to_string());
    }
    let said = decompile(
        root,
        &format!(
            "load file {}\nlo fu smoke\ndecompile\nprint C\nquit\n",
            image.display()
        ),
    );
    match said {
        Ok(s) if s.contains("param_1 + 5") => None,
        Ok(s) => Some(format!(
            "bin/decomp does not decompile a three-instruction function:\n{s}"
        )),
        Err(e) => Some(e),
    }
}

/// decomp run with `commands` on stdin: what it printed, stdout and stderr.
fn decompile(root: &Path, commands: &str) -> Result<String, String> {
    use std::io::Write;
    let mut child = Command::new(root.join("bin/decomp"))
        .env("SLEIGHHOME", root.join("sleighhome"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("bin/decomp: {e}"))?;
    child
        .stdin
        .take()
        .ok_or("decomp's stdin")?
        .write_all(commands.as_bytes())
        .map_err(|e| format!("decomp's stdin: {e}"))?;
    let out = child
        .wait_with_output()
        .map_err(|e| format!("bin/decomp: {e}"))?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

/// `names`' sources under `src`, compiled into `obj` in parallel.
fn compile(
    cxx: &Path,
    flags: &[String],
    src: &Path,
    obj: &Path,
    names: &[&str],
) -> Result<(), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    std::fs::create_dir_all(obj).map_err(|e| format!("{}: {e}", obj.display()))?;
    let next = AtomicUsize::new(0);
    let failures = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs() {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(name) = names.get(i) else { break };
                let done = output(
                    Command::new(cxx)
                        .args(flags)
                        .arg("-c")
                        .arg(src.join(format!("{name}.cc")))
                        .arg("-o")
                        .arg(obj.join(format!("{name}.o"))),
                );
                if let Err(e) = done {
                    failures.lock().map(|mut f| f.push(e)).ok();
                }
            });
        }
    });
    let failures = failures.into_inner().unwrap_or_default();
    match failures.first() {
        None => Ok(()),
        Some(e) => Err(format!(
            "{} of {} did not compile; the first: {e}",
            failures.len(),
            names.len()
        )),
    }
}

/// The release's libc++ layout can be flat or per-target. Never fall back to host C++ headers
/// or libraries: missing archive components are an error, with the macOS CI lane as the fallback.
fn linux_libcxx(llvm: &Path) -> Result<(Vec<String>, Vec<String>), String> {
    let headers = llvm.join("include/c++/v1");
    let lib = llvm.join("lib");
    let mut candidates = vec![lib.clone()];
    if let Ok(entries) = std::fs::read_dir(&lib) {
        let mut targets: Vec<_> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        targets.sort();
        candidates.extend(targets);
    }
    for libs in candidates {
        let target_headers = llvm
            .join("include")
            .join(libs.strip_prefix(&lib).map_err(|e| e.to_string())?)
            .join("c++/v1");
        if !headers.join("__config").is_file()
            || !target_headers.join("__config_site").is_file()
            || !["libc++.so", "libc++abi.so.1", "libunwind.so.1"]
                .iter()
                .all(|f| libs.join(f).is_file())
        {
            continue;
        }
        let compile = vec![
            "-stdlib=libc++".into(),
            "-nostdinc++".into(),
            "-isystem".into(),
            target_headers.display().to_string(),
            "-isystem".into(),
            headers.display().to_string(),
        ];
        let link = vec![
            "-stdlib=libc++".into(),
            format!("-L{}", libs.display()),
            // DT_RPATH, rather than RUNPATH, also resolves libc++'s indirect ABI/unwind deps.
            format!("-Wl,--disable-new-dtags,-rpath,{}", libs.display()),
        ];
        return Ok((compile, link));
    }
    Err(format!(
        "{} has no complete libc++ headers/libc++/libc++abi/libunwind installation; use CI's ghidra-on-macos fallback",
        llvm.display()
    ))
}

fn link(
    cxx: &Path,
    flags: &[String],
    exe: &Path,
    obj: &Path,
    names: &[&str],
) -> Result<(), String> {
    output(
        Command::new(cxx)
            .args(flags)
            .arg("-o")
            .arg(exe)
            .args(names.iter().map(|n| obj.join(format!("{n}.o"))))
            .arg("-lz"),
    )
    .map(drop)
}

/// Ghidra's decompiler at the pinned commit, built with the pinned LLVM, and the x86-64 spec compiled
/// by it. Only two directories of Ghidra are checked out; no Java, make, bison or flex is needed.
pub fn ghidra(pins: &Pins, cache: &Cache, verify: bool) -> Result<String, String> {
    let g = &pins.ghidra;
    let root = cache.ghidra(g);
    let Some(why) = ghidra_fault(pins, &root) else {
        return Ok(format!(
            "{}, {}, x86-64.sla {}",
            root.display(),
            g.tag,
            g.sla_sha256
        ));
    };
    if verify {
        return Err(format!("{why}; run `cargo xtask bootstrap`"));
    }
    let src = root.join("src");
    let have = output(git(&src).args(["rev-parse", "HEAD"])).unwrap_or_default();
    if have.trim() != g.commit {
        if root.exists() {
            return Err(format!(
                "{why}; {} is there and not deleted: see to it by hand",
                root.display()
            ));
        }
        std::fs::create_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
        output(git(&src).args(["init", "-q"]))?;
        output(git(&src).args(["remote", "add", "origin", &g.source]))?;
        // The tag must name the commit: a tag moved upstream is a pin to revisit, not to follow.
        let refs =
            output(git(&src).args(["ls-remote", "origin", &format!("refs/tags/{}", g.tag)]))?;
        let tagged = refs
            .lines()
            .enumerate()
            .filter(|(i, l)| *i == 0 || l.ends_with("^{}"))
            .filter_map(|(_, l)| l.split_whitespace().next())
            .last()
            .unwrap_or_default();
        if tagged != g.commit {
            return Err(format!(
                "{}'s tag {} is {tagged:?}, pins.toml says {}",
                g.source, g.tag, g.commit
            ));
        }
        output(git(&src).args([
            "sparse-checkout",
            "set",
            "--no-cone",
            &g.decompiler,
            &g.languages,
        ]))?;
        output(git(&src).args([
            "fetch",
            "-q",
            "--depth",
            "1",
            "--filter=blob:none",
            "origin",
            &g.commit,
        ]))?;
        output(git(&src).args(["checkout", "-q", "FETCH_HEAD"]))?;
    }

    let bin = pins::llvm_bin_in(pins, cache)?;
    let cxx = bin.join("clang++");
    let mut flags: Vec<String> = ["-std=c++11", "-O2", "-w"].map(String::from).to_vec();
    let mut link_flags = flags.clone();
    if let Some(sdk) = macos_sdk()? {
        // The pinned clang has no C library: the macOS SDK gives it, and libc++ too, headers and
        // dylib together: the pinned LLVM's libc++ headers mix with /usr/lib/libc++ and abort.
        flags.extend([
            "-isysroot".into(),
            sdk.clone(),
            "-nostdinc++".into(),
            "-isystem".into(),
            format!("{sdk}/usr/include/c++/v1"),
        ]);
        link_flags = flags.clone();
    } else if cfg!(target_os = "linux") {
        let llvm = bin.parent().ok_or("LLVM bin has no parent")?;
        let (compile, link) = linux_libcxx(llvm)?;
        println!("ghidra: pinned libc++ compile {compile:?}, link {link:?}");
        flags.extend(compile);
        link_flags.extend(link);
    }
    let cc = src.join(&g.decompiler);
    // Every other source goes into decomp.
    let listed: Vec<&str> = [CORE, DECCORE, SLEIGH, GHIDRA, SLACOMP, SPECIAL, BFD].concat();
    let mut extra: Vec<String> = std::fs::read_dir(&cc)
        .map_err(|e| format!("{}: {e}", cc.display()))?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".cc").map(str::to_string)
        })
        .filter(|n| !listed.contains(&n.as_str()))
        .collect();
    extra.sort();
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();

    for d in ["obj", "bin", "sleighhome"] {
        let _ = std::fs::remove_dir_all(root.join(d));
    }
    let home = sleighhome_languages(&root);
    for d in [root.join("bin"), home.clone()] {
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let decomp: Vec<&str> = [CORE, DECCORE, &extra, SLEIGH, &["consolemain"]].concat();
    let mut decomp_flags = flags.clone();
    decomp_flags.push("-D__TERMINAL__".into());
    compile(&cxx, &decomp_flags, &cc, &root.join("obj/decomp"), &decomp)?;
    link(
        &cxx,
        &link_flags,
        &root.join("bin/decomp"),
        &root.join("obj/decomp"),
        &decomp,
    )?;
    let sleigh: Vec<&str> = [CORE, SLEIGH, SLACOMP].concat();
    compile(&cxx, &flags, &cc, &root.join("obj/sleigh"), &sleigh)?;
    link(
        &cxx,
        &link_flags,
        &root.join("bin/sleigh"),
        &root.join("obj/sleigh"),
        &sleigh,
    )?;

    let languages = src.join(&g.languages);
    for f in SPECS {
        std::fs::copy(languages.join(f), home.join(f)).map_err(|e| format!("{f}: {e}"))?;
    }
    // Its warnings (unreferenced tables, NOP constructors) are Ghidra's to read, kept beside the
    // objects.
    let log = std::fs::File::create(root.join("obj/sleigh.log")).map_err(|e| e.to_string())?;
    let status = Command::new(root.join("bin/sleigh"))
        .arg(languages.join("x86-64.slaspec"))
        .arg(home.join("x86-64.sla"))
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .status()
        .map_err(|e| format!("bin/sleigh: {e}"))?;
    if !status.success() {
        return Err(format!(
            "bin/sleigh failed: see {}",
            root.join("obj/sleigh.log").display()
        ));
    }
    match ghidra_fault(pins, &root) {
        None => Ok(format!(
            "built {}, {}, x86-64.sla {}",
            root.display(),
            g.tag,
            g.sla_sha256
        )),
        Some(why) => Err(format!("built, but {why}")),
    }
}

// --- mandoc ---------------------------------------------------------------------------------------

/// What `built` holds: the tarball's sha256 and the clang that built it, a line each.
fn mandoc_stamp(pins: &Pins, cache: &Cache) -> Result<String, String> {
    let bin = pins::llvm_bin_in(pins, cache)?;
    Ok(format!(
        "{}\n{}\n",
        pins.mandoc.sha256,
        clang_version(&bin)?
    ))
}

/// `None` when the build at `root` is the pinned one: the tarball of the pinned sha256, a binary
/// built from it by the pinned clang, which lints a clean page to nothing and finds fault with a
/// broken one. Else what is wrong.
pub fn mandoc_fault(pins: &Pins, cache: &Cache, root: &Path) -> Option<String> {
    let m = &pins.mandoc;
    match atlas_testkit::sha256_file(&root.join(&m.file)) {
        Ok(s) if s == m.sha256 => {}
        Ok(s) => {
            return Some(format!(
                "{}/{} is {s}, pins.toml says {}",
                root.display(),
                m.file,
                m.sha256
            ))
        }
        Err(e) => return Some(format!("no tarball: {e}")),
    }
    let mandoc = root.join("bin/mandoc");
    if !mandoc.is_file() {
        return Some(format!("no {}", mandoc.display()));
    }
    let stamp = match mandoc_stamp(pins, cache) {
        Ok(s) => s,
        Err(e) => return Some(e),
    };
    let built = std::fs::read_to_string(root.join("built")).unwrap_or_default();
    if built.trim_end() != stamp.trim_end() {
        return Some(format!(
            "{} was not built from the pinned tarball with the pinned clang",
            mandoc.display()
        ));
    }
    let page = ".Dd September 28, 2026\n.Dt SMOKE 3\n.Os PS4\n.Sh NAME\n.Nm smoke\n.Nd a page\n.Sh DESCRIPTION\n";
    let lint = |body: &str| -> Result<(bool, String), String> {
        use std::io::Write;
        let mut child = Command::new(&mandoc)
            .args(["-T", "lint", "-W", "style"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("{}: {e}", mandoc.display()))?;
        child
            .stdin
            .take()
            .ok_or("mandoc's stdin")?
            .write_all(format!("{page}{body}").as_bytes())
            .map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        Ok((
            out.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
        ))
    };
    match lint("Text.\n") {
        Ok((true, s)) if s.trim().is_empty() => {}
        Ok((_, s)) => {
            return Some(format!(
                "{} finds fault with a clean page: {s}",
                mandoc.display()
            ))
        }
        Err(e) => return Some(e),
    }
    match lint(".Bl -tag\n") {
        Ok((_, s)) if s.contains("WARNING") || s.contains("ERROR") => None,
        Ok((_, s)) => Some(format!(
            "{} passes a page with an unclosed list: {s}",
            mandoc.display()
        )),
        Err(e) => Some(e),
    }
}

/// mandoc at the pinned release, built with the pinned LLVM by its own configure and make.
pub fn mandoc(pins: &Pins, cache: &Cache, verify: bool) -> Result<String, String> {
    let m = &pins.mandoc;
    let root = cache.mandoc(m);
    let Some(why) = mandoc_fault(pins, cache, &root) else {
        return Ok(format!(
            "{}/bin/mandoc, {}, {}",
            root.display(),
            m.version,
            m.sha256
        ));
    };
    if verify {
        return Err(format!("{why}; run `cargo xtask bootstrap`"));
    }
    std::fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let tarball = root.join(&m.file);
    if atlas_testkit::sha256_file(&tarball).ok().as_deref() != Some(m.sha256.as_str()) {
        if tarball.exists() {
            return Err(format!(
                "{} is not the pinned tarball; not deleted: see to it by hand",
                tarball.display()
            ));
        }
        curl(&format!("{}/{}", m.source, m.file), &tarball)?;
        let got = atlas_testkit::sha256_file(&tarball)?;
        if got != m.sha256 {
            return Err(format!(
                "{}/{} is {got}, pins.toml says {}",
                m.source, m.file, m.sha256
            ));
        }
    }
    let bin = pins::llvm_bin_in(pins, cache)?;
    let mut cc = bin.join("clang").display().to_string();
    if let Some(sdk) = macos_sdk()? {
        // The pinned clang has no C library: the macOS SDK gives it.
        cc = format!("{cc} -isysroot {sdk}");
    }
    for d in ["src", "bin", "built"] {
        let p = root.join(d);
        let _ = std::fs::remove_dir_all(&p);
        let _ = std::fs::remove_file(&p);
    }
    let src = root.join("src");
    for d in [&src, &root.join("bin")] {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    output(
        Command::new("tar")
            .arg("-xzf")
            .arg(&tarball)
            .arg("-C")
            .arg(&src)
            .args(["--strip-components", "1"]),
    )?;
    // configure.local is mandoc's own way to set what configure would otherwise take from the host.
    std::fs::write(
        src.join("configure.local"),
        format!(
            "CC=\"{cc}\"\nAR=\"{}\"\nPREFIX=\"{}\"\n",
            bin.join("llvm-ar").display(),
            root.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    output(Command::new("./configure").current_dir(&src))?;
    output(
        Command::new("make")
            .current_dir(&src)
            .args(["-j", &jobs().to_string(), "mandoc"]),
    )?;
    std::fs::copy(src.join("mandoc"), root.join("bin/mandoc")).map_err(|e| e.to_string())?;
    std::fs::write(root.join("built"), mandoc_stamp(pins, cache)?).map_err(|e| e.to_string())?;
    match mandoc_fault(pins, cache, &root) {
        None => Ok(format!(
            "built {}/bin/mandoc, {}, {}",
            root.display(),
            m.version,
            m.sha256
        )),
        Some(why) => Err(format!("built, but {why}")),
    }
}

// --- sce_symbols ----------------------------------------------------------------------------------

/// zecoxao/sce_symbols's pinned files at the pinned commit (decision-20), checked out sparsely as a
/// FreeBSD tree is: never fetched over a checkout that is there.
pub fn sce_symbols(pins: &Pins, cache: &Cache, verify: bool) -> Result<String, String> {
    let s = &pins.sce_symbols;
    sparse(
        &s.source,
        &s.commit,
        &s.files,
        &cache.sce_symbols(s),
        verify,
    )
}

// --- ps4libdoc ------------------------------------------------------------------------------------

/// ps4libdoc cloned bare, unless a clone is there (a fetch could move a branch off its pin), with
/// every pinned branch at its commit.
pub fn ps4libdoc(pins: &Pins, cache: &Cache, verify: bool) -> Result<String, String> {
    let repo = cache.ps4libdoc();
    if !repo.exists() {
        if verify {
            return Err(format!(
                "{} is missing; run `cargo xtask bootstrap`",
                repo.display()
            ));
        }
        let parent = repo.parent().ok_or("the clone has no parent")?;
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        output(
            git(parent)
                .args(["clone", "-q", "--bare", &pins.ps4libdoc.source])
                .arg(&repo),
        )?;
    }
    for (branch, commit) in &pins.ps4libdoc.branches {
        let have = output(git(&repo).args([
            "rev-parse",
            "-q",
            "--verify",
            &format!("refs/heads/{branch}^{{commit}}"),
        ]))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
        if have != *commit {
            return Err(format!(
                "{} branch {branch} is {:?}, pins.toml says {commit}",
                repo.display(),
                have
            ));
        }
    }
    Ok(format!(
        "{} holds the {} pinned branches",
        repo.display(),
        pins.ps4libdoc.branches.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_libcxx_requires_pinned_headers_and_transitive_runtime_libraries() {
        let scratch = Scratch::new("libcxx").unwrap();
        for target in ["", "x86_64-unknown-linux-gnu"] {
            let llvm = scratch
                .0
                .join(if target.is_empty() { "flat" } else { "target" });
            let headers = llvm.join("include/c++/v1");
            let site = llvm.join("include").join(target).join("c++/v1");
            let libs = if target.is_empty() {
                llvm.join("lib")
            } else {
                llvm.join("lib").join(target)
            };
            for dir in [&headers, &site, &libs] {
                std::fs::create_dir_all(dir).unwrap();
            }
            let files = [
                headers.join("__config"),
                site.join("__config_site"),
                libs.join("libc++.so"),
                libs.join("libc++abi.so.1"),
                libs.join("libunwind.so.1"),
            ];
            for file in &files {
                std::fs::write(file, "fixture").unwrap();
            }
            let (compile, link) = linux_libcxx(&llvm).unwrap();
            assert!(compile.contains(&"-nostdinc++".into()));
            assert!(compile.contains(&site.display().to_string()));
            assert!(compile.contains(&headers.display().to_string()));
            assert!(compile.contains(&"-stdlib=libc++".into()));
            assert!(link.contains(&"-stdlib=libc++".into()));
            assert!(link.contains(&format!("-L{}", libs.display())));
            assert!(link.contains(&format!(
                "-Wl,--disable-new-dtags,-rpath,{}",
                libs.display()
            )));
            // Controls: each missing component must fail, never silently select host libstdc++.
            for file in &files {
                std::fs::remove_file(file).unwrap();
                assert!(linux_libcxx(&llvm)
                    .unwrap_err()
                    .contains("no complete libc++"));
                std::fs::write(file, "fixture").unwrap();
            }
        }
    }

    /// ⚠ Every pinned input is on this machine and verifies, or this fails: nothing that needs one
    /// skips.
    #[test]
    fn every_pinned_input_is_there_and_verifies() {
        let pins = Pins::workspace().expect("pins.toml");
        let cache = Cache::from_env().expect("HOME");
        let failed: Vec<String> = inputs(&pins, &cache, true)
            .into_iter()
            .filter_map(|(what, r)| r.err().map(|e| format!("{what}: {e}")))
            .collect();
        assert_eq!(failed, Vec::<String>::new());
    }

    /// The control: under a home that holds nothing, every input fails to verify, each naming the
    /// command that fetches it, and nothing is created.
    #[test]
    fn control_under_an_empty_home_every_input_is_missing() {
        let empty =
            std::env::temp_dir().join(format!("atlas-bootstrap-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty).expect("mkdir");
        let pins = Pins::workspace().expect("pins.toml");
        let found = inputs(&pins, &Cache::at(&empty), true);
        // The CI fallback omits only Ghidra. Normal bootstrap still requires it, and every
        // other missing input remains a failure rather than being hidden by the allocation.
        let fallback = selected_inputs(&pins, &Cache::at(&empty), true, false);
        assert_eq!(fallback.len() + 1, found.len());
        assert!(found
            .iter()
            .any(|(name, result)| name == "ghidra" && result.is_err()));
        assert!(fallback
            .iter()
            .all(|(name, result)| name != "ghidra" && result.is_err()));
        let created: Vec<_> = std::fs::read_dir(&empty).expect("read").collect();
        std::fs::remove_dir_all(&empty).ok();
        assert_eq!(found.len(), pins.freebsd.len() + 5);
        for (what, r) in found {
            let why = r.expect_err(&what);
            assert!(why.contains("cargo xtask bootstrap"), "{what}: {why}");
        }
        assert!(created.is_empty(), "{created:?}");
    }

    /// The controls of the builds that verify: each pin drifted in turn, the same build on disk is
    /// a fault.
    #[test]
    fn control_a_build_held_to_a_drifted_pin_is_a_fault() {
        let pins = Pins::workspace().expect("pins.toml");
        let cache = Cache::from_env().expect("HOME");
        let ghidra_root = cache.ghidra(&pins.ghidra);
        let mandoc_root = cache.mandoc(&pins.mandoc);

        let mut p = pins.clone();
        p.ghidra.sla_sha256 = "0".repeat(64);
        let why = ghidra_fault(&p, &ghidra_root).expect("a fault");
        assert!(why.contains("x86-64.sla is"), "{why}");

        let mut p = pins.clone();
        p.ghidra.commit = "1".repeat(40);
        let why = ghidra_fault(&p, &ghidra_root).expect("a fault");
        assert!(why.contains("is not at"), "{why}");

        let mut p = pins.clone();
        p.mandoc.sha256 = "0".repeat(64);
        let why = mandoc_fault(&p, &cache, &mandoc_root).expect("a fault");
        assert!(why.contains("pins.toml says"), "{why}");

        let mut p = pins.clone();
        p.ps4libdoc.branches.insert("doc".into(), "0".repeat(40));
        let why = ps4libdoc(&p, &cache, true).expect_err("a fault");
        assert!(why.contains("branch doc"), "{why}");

        // The checkout of sce_symbols held to another commit.
        let dir = cache.sce_symbols(&pins.sce_symbols);
        assert_eq!(
            sparse_fault(&dir, &pins.sce_symbols.commit, &pins.sce_symbols.files),
            None
        );
        let why = sparse_fault(&dir, &"1".repeat(40), &pins.sce_symbols.files).expect("a fault");
        assert!(why.contains("not at"), "{why}");
    }

    #[test]
    fn a_clang_version_line_reads_as_its_number() {
        assert_eq!(
            version_in("clang version 22.1.8 (https://github.com/llvm/llvm-project 1)"),
            Some("22.1.8")
        );
        assert_eq!(
            version_in("Apple clang version 17.0.0 (clang-1700)"),
            Some("17.0.0")
        );
        assert_eq!(version_in("no number here"), None);
    }

    fn git_ok(dir: &Path, args: &[&str]) -> String {
        let mut c = git(dir);
        c.args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
        ]);
        output(c.args(args))
            .unwrap_or_else(|e| panic!("{e}"))
            .trim()
            .to_string()
    }

    /// ps4-abi's ABI-111, with nothing deleted: a tree is fetched where there is none; an untracked
    /// file is no fault and is kept; a changed tracked file is refused and left as it is. The source
    /// is a repository this test made, and the tree is under a directory of its own.
    #[test]
    fn a_tree_is_fetched_where_none_is_and_a_changed_one_refused() {
        let scratch = Scratch::new("freebsd").expect("scratch");
        let source = scratch.0.join("source");
        std::fs::create_dir_all(source.join("sys/kern")).expect("mkdir");
        git_ok(&source, &["init", "-q"]);
        std::fs::write(
            source.join("sys/kern/syscalls.master"),
            "0\tAUE_NULL\tSTD\n",
        )
        .expect("write");
        git_ok(&source, &["add", "."]);
        // Plumbing, unsigned: a fixture's commit, not one of this repository's.
        let tree = git_ok(&source, &["write-tree"]);
        let commit = git_ok(&source, &["commit-tree", &tree, "-m", "a tree"]);
        git_ok(&source, &["update-ref", "HEAD", &commit]);
        git_ok(
            &source,
            &["config", "uploadpack.allowAnySHA1InWant", "true"],
        );
        git_ok(&source, &["config", "uploadpack.allowFilter", "true"]);
        let pinned = Tree {
            name: "t".into(),
            commit: commit.clone(),
            source: format!("file://{}", source.display()),
        };
        let dir = scratch.0.join("tree");
        let master = dir.join("sys/kern/syscalls.master");

        let said = freebsd(&pinned, &dir, true).expect_err("--verify fetches nothing");
        assert!(
            said.contains("cargo xtask bootstrap") && !dir.exists(),
            "{said}"
        );

        let said = freebsd(&pinned, &dir, false).unwrap_or_else(|e| panic!("{e}"));
        assert!(said.starts_with("fetched into"), "{said}");
        assert!(master.is_file());

        let planted = dir.join("sys/kern/untracked.txt");
        std::fs::write(&planted, "somebody's note").expect("plant");
        let said = freebsd(&pinned, &dir, true).unwrap_or_else(|e| panic!("{e}"));
        assert!(!said.starts_with("fetched"), "{said}");
        assert!(planted.is_file());

        // The control: a tracked file changed is a fault, and the tree is left as it is.
        std::fs::write(&master, "changed").expect("change");
        for verify in [true, false] {
            let why = freebsd(&pinned, &dir, verify).expect_err("refused");
            assert!(
                why.contains("changed since the checkout") && why.contains("not deleted"),
                "{why}"
            );
        }
        assert_eq!(std::fs::read_to_string(&master).expect("kept"), "changed");
        assert!(planted.is_file());
    }
}
