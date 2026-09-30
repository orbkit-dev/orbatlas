//! `pins.toml` read, and where each pinned input lives on this machine: the layout ps4-abi's
//! scripts used, so a cache they filled is reused as it is. `cargo xtask bootstrap` fills it; what
//! is missing is an error naming that command, never a skip.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// pins.toml as it was when this crate was built.
const BUILT: &str = include_str!("../../../pins.toml");

/// One pinned FreeBSD tree, `[freebsd.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tree {
    /// The table's name: `11`, `9`.
    pub name: String,
    /// A full 40-digit commit.
    pub commit: String,
    pub source: String,
}

impl Tree {
    /// The first twelve digits of the commit, which name the tree's directory.
    pub fn short(&self) -> &str {
        self.commit.get(..12).unwrap_or(&self.commit)
    }
}

/// `[llvm]` and its `[llvm.<host>]` archives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Llvm {
    pub version: String,
    pub tag: String,
    /// The release's download directory.
    pub source: String,
    /// host → (archive file name, its sha256).
    pub archives: BTreeMap<String, (String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ghidra {
    pub tag: String,
    pub commit: String,
    pub source: String,
    /// The checkout's two directories.
    pub decompiler: String,
    pub languages: String,
    /// The sha256 of `x86-64.sla` as the pinned sleigh compiles it.
    pub sla_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mandoc {
    pub version: String,
    pub source: String,
    pub file: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ps4libdoc {
    pub source: String,
    /// branch → the commit it must be at.
    pub branches: BTreeMap<String, String>,
}

/// `[reference]`: the data repository whose committed files the tests hold the outputs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    /// The repository's name: `ps4-abi`.
    pub repository: String,
    /// Its clone, relative to the home directory.
    pub path: String,
    /// A full 40-digit commit.
    pub commit: String,
}

/// Everything pins.toml pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    pub freebsd: Vec<Tree>,
    pub llvm: Llvm,
    pub ghidra: Ghidra,
    pub mandoc: Mandoc,
    pub ps4libdoc: Ps4libdoc,
    /// `[rust] channel`, held to rust-toolchain.toml.
    pub rust_channel: String,
    /// `[sce-linker-script]`: the path from the workspace root, and its sha256.
    pub linker_script: (String, String),
    pub reference: Reference,
}

fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn table<'a>(t: &'a toml::Table, name: &str) -> Result<&'a toml::Table, String> {
    t.get(name)
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("pins.toml: no [{name}]"))
}

fn string(t: &toml::Table, table: &str, key: &str) -> Result<String, String> {
    t.get(key)
        .and_then(toml::Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("pins.toml: [{table}] has no {key}"))
}

fn hex(t: &toml::Table, table: &str, key: &str, n: usize) -> Result<String, String> {
    let v = string(t, table, key)?;
    if is_hex(&v, n) {
        Ok(v)
    } else {
        Err(format!(
            "pins.toml: [{table}] {key} {v:?} is not {n} hex digits"
        ))
    }
}

impl Pins {
    /// pins.toml's text read. A table missing a key, or a commit or sha256 that is not whole, is an
    /// error: nothing is fetched at a guess.
    pub fn parse(text: &str) -> Result<Pins, String> {
        let t: toml::Table = text.parse().map_err(|e| format!("pins.toml: {e}"))?;

        let mut freebsd = Vec::new();
        for (name, v) in table(&t, "freebsd")? {
            let what = format!("freebsd.{name}");
            let v = v
                .as_table()
                .ok_or_else(|| format!("pins.toml: [{what}] is not a table"))?;
            freebsd.push(Tree {
                name: name.clone(),
                commit: hex(v, &what, "commit", 40)?,
                source: string(v, &what, "source")?,
            });
        }
        if freebsd.is_empty() {
            return Err("pins.toml: [freebsd] pins no tree".into());
        }

        let l = table(&t, "llvm")?;
        let mut archives = BTreeMap::new();
        for (host, v) in l.iter().filter(|(_, v)| v.is_table()) {
            let what = format!("llvm.{host}");
            let v = v.as_table().ok_or("unreachable")?;
            archives.insert(
                host.clone(),
                (string(v, &what, "file")?, hex(v, &what, "sha256", 64)?),
            );
        }
        let llvm = Llvm {
            version: string(l, "llvm", "version")?,
            tag: string(l, "llvm", "tag")?,
            source: string(l, "llvm", "source")?,
            archives,
        };

        let g = table(&t, "ghidra")?;
        let ghidra = Ghidra {
            tag: string(g, "ghidra", "tag")?,
            commit: hex(g, "ghidra", "commit", 40)?,
            source: string(g, "ghidra", "source")?,
            decompiler: string(g, "ghidra", "decompiler")?,
            languages: string(g, "ghidra", "languages")?,
            sla_sha256: hex(g, "ghidra", "sla_sha256", 64)?,
        };

        let m = table(&t, "mandoc")?;
        let mandoc = Mandoc {
            version: string(m, "mandoc", "version")?,
            source: string(m, "mandoc", "source")?,
            file: string(m, "mandoc", "file")?,
            sha256: hex(m, "mandoc", "sha256", 64)?,
        };

        let p = table(&t, "ps4libdoc")?;
        let mut branches = BTreeMap::new();
        for (branch, commit) in
            table(p, "branches").map_err(|_| "pins.toml: no [ps4libdoc.branches]")?
        {
            let commit = commit.as_str().filter(|c| is_hex(c, 40)).ok_or_else(|| {
                format!("pins.toml: ps4libdoc branch {branch} is not a full commit")
            })?;
            branches.insert(branch.clone(), commit.to_string());
        }
        if branches.is_empty() {
            return Err("pins.toml: [ps4libdoc.branches] names no branch".into());
        }
        let ps4libdoc = Ps4libdoc {
            source: string(p, "ps4libdoc", "source")?,
            branches,
        };

        let r = table(&t, "reference")?;
        let reference = Reference {
            repository: string(r, "reference", "repository")?,
            path: string(r, "reference", "path")?,
            commit: hex(r, "reference", "commit", 40)?,
        };
        if Path::new(&reference.path).is_absolute() {
            return Err(format!(
                "pins.toml: [reference] path {:?} is not relative to the home directory",
                reference.path
            ));
        }

        let s = table(&t, "sce-linker-script")?;
        Ok(Pins {
            freebsd,
            llvm,
            ghidra,
            mandoc,
            ps4libdoc,
            rust_channel: string(table(&t, "rust")?, "rust", "channel")?,
            linker_script: (
                string(s, "sce-linker-script", "path")?,
                hex(s, "sce-linker-script", "sha256", 64)?,
            ),
            reference,
        })
    }

    pub fn read(path: &Path) -> Result<Pins, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Pins::parse(&text)
    }

    /// The workspace's pins.toml.
    pub fn workspace() -> Result<Pins, String> {
        Pins::read(&workspace_root().join("pins.toml"))
    }

    /// The pins this orbatlas was built with: pins.toml as it was at build time, which is what a
    /// running orbatlas reads its tools by (atlas-app, decision-2 amended).
    pub fn built() -> Result<Pins, String> {
        Pins::parse(BUILT)
    }

    /// Each way these pins disagree with the files under `root` that pin the same things
    /// (rust-toolchain.toml's channel, the linker script's bytes), as a line; empty when they agree.
    pub fn disagreements(&self, root: &Path) -> Vec<String> {
        let mut out = Vec::new();
        let toolchain = root.join("rust-toolchain.toml");
        let channel = std::fs::read_to_string(&toolchain)
            .map_err(|e| format!("{}: {e}", toolchain.display()))
            .and_then(|t| {
                let t: toml::Table = t.parse().map_err(|e| format!("rust-toolchain.toml: {e}"))?;
                t.get("toolchain")
                    .and_then(|t| t.get("channel"))
                    .and_then(toml::Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| "rust-toolchain.toml has no [toolchain] channel".to_string())
            });
        match channel {
            Ok(c) if c == self.rust_channel => {}
            Ok(c) => out.push(format!(
                "[rust] channel is {:?}, rust-toolchain.toml says {c:?}",
                self.rust_channel
            )),
            Err(e) => out.push(e),
        }
        let (path, want) = &self.linker_script;
        match std::fs::read(root.join(path)) {
            Ok(bytes) if crate::store::sha256_hex(&bytes) == *want => {}
            Ok(bytes) => out.push(format!(
                "[sce-linker-script] sha256 is {want}, {path}'s is {}",
                crate::store::sha256_hex(&bytes)
            )),
            Err(e) => out.push(format!("[sce-linker-script] {path}: {e}")),
        }
        out
    }
}

/// The workspace's root, where pins.toml is.
pub fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// This host's name in `[llvm.<host>]`, or `None` where no LLVM is pinned for it.
pub fn host() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Some("macos-arm64"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        _ => None,
    }
}

/// Where the pinned inputs live: under a home directory, as ps4-abi laid them out, plus orbsdk's
/// cache, whose downloaded archives are looked in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cache {
    pub home: PathBuf,
    /// orbsdk's cache: `$ORBIS_CACHE`, else `<home>/.orbis`.
    pub orbis: PathBuf,
    /// Another clone of the reference repository than `[reference] path`: `$ORBATLAS_REFERENCE`.
    pub reference: Option<PathBuf>,
}

impl Cache {
    /// The cache under `$HOME`.
    pub fn from_env() -> Result<Cache, String> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let home = PathBuf::from(home);
        let orbis = std::env::var_os("ORBIS_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".orbis"));
        let reference = std::env::var_os("ORBATLAS_REFERENCE")
            .filter(|d| !d.is_empty())
            .map(PathBuf::from);
        Ok(Cache {
            home,
            orbis,
            reference,
        })
    }

    /// The cache under `home`, with orbsdk's under it too: for a test that must touch nothing of the
    /// machine's.
    pub fn at(home: &Path) -> Cache {
        Cache {
            home: home.to_path_buf(),
            orbis: home.join(".orbis"),
            reference: None,
        }
    }

    fn dot_cache(&self) -> PathBuf {
        self.home.join(".cache")
    }

    /// `~/.cache/ps4-abi-freebsd-<short>`.
    pub fn freebsd(&self, tree: &Tree) -> PathBuf {
        self.dot_cache()
            .join(format!("ps4-abi-freebsd-{}", tree.short()))
    }

    /// `~/.cache/ps4-abi-llvm/<version>/<host>`, the unpacked release.
    pub fn llvm(&self, llvm: &Llvm, host: &str) -> PathBuf {
        self.dot_cache()
            .join("ps4-abi-llvm")
            .join(&llvm.version)
            .join(host)
    }

    /// Where LLVM archives are looked for, in order; the first is where a download goes.
    pub fn llvm_archives(&self) -> Vec<PathBuf> {
        vec![
            self.dot_cache().join("ps4-abi-llvm/downloads"),
            self.orbis.join("downloads"),
        ]
    }

    /// `~/.cache/ps4-abi-ghidra/<first 12 of the commit>`.
    pub fn ghidra(&self, ghidra: &Ghidra) -> PathBuf {
        let short = ghidra.commit.get(..12).unwrap_or(&ghidra.commit);
        self.dot_cache().join("ps4-abi-ghidra").join(short)
    }

    /// `~/.cache/ps4-abi-mandoc/<version>`.
    pub fn mandoc(&self, mandoc: &Mandoc) -> PathBuf {
        self.dot_cache()
            .join("ps4-abi-mandoc")
            .join(&mandoc.version)
    }

    /// The reference repository's clone: `$ORBATLAS_REFERENCE`, else `<home>/<path>`.
    pub fn reference(&self, reference: &Reference) -> PathBuf {
        self.reference
            .clone()
            .unwrap_or_else(|| self.home.join(&reference.path))
    }

    /// `~/.cache/ps4-abi-ps4libdoc/repo.git`, a bare clone.
    pub fn ps4libdoc(&self) -> PathBuf {
        self.dot_cache().join("ps4-abi-ps4libdoc/repo.git")
    }
}

/// The pinned LLVM's `bin` under `cache`, which must hold a clang.
pub fn llvm_bin_in(pins: &Pins, cache: &Cache) -> Result<PathBuf, String> {
    let host = host().ok_or("no LLVM is pinned for this host")?;
    let bin = cache.llvm(&pins.llvm, host).join("bin");
    if bin.join("clang").is_file() {
        Ok(bin)
    } else {
        Err(format!(
            "no {}: run `cargo xtask bootstrap`",
            bin.join("clang").display()
        ))
    }
}

/// The pinned LLVM's `bin` on this machine. ⚠ Missing it is a failure, never a skip.
pub fn llvm_bin() -> Result<PathBuf, String> {
    llvm_bin_in(&Pins::workspace()?, &Cache::from_env()?)
}

/// The pinned mandoc on this machine, built by `cargo xtask bootstrap`.
pub fn mandoc() -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let bin = Cache::from_env()?.mandoc(&pins.mandoc).join("bin/mandoc");
    if bin.is_file() {
        Ok(bin)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", bin.display()))
    }
}

/// The pinned FreeBSD tree `name` (`11`, `9`) on this machine.
pub fn freebsd(name: &str) -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let tree = pins
        .freebsd
        .iter()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("pins.toml pins no FreeBSD {name}"))?;
    let dir = Cache::from_env()?.freebsd(tree);
    if dir.join(".git").exists() {
        Ok(dir)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", dir.display()))
    }
}

/// The bare clone of ps4libdoc on this machine, where `cargo xtask bootstrap` put it.
pub fn ps4libdoc() -> Result<PathBuf, String> {
    let dir = Cache::from_env()?.ps4libdoc();
    if dir.join("HEAD").is_file() {
        Ok(dir)
    } else {
        Err(format!("no {}: run `cargo xtask bootstrap`", dir.display()))
    }
}

/// The root of the pinned Ghidra build on this machine: `bin/decomp`, `bin/sleigh`, and
/// `sleighhome/`, what `SLEIGHHOME` names for decomp.
pub fn ghidra() -> Result<PathBuf, String> {
    let pins = Pins::workspace()?;
    let root = Cache::from_env()?.ghidra(&pins.ghidra);
    if root.join("bin/decomp").is_file() {
        Ok(root)
    } else {
        Err(format!(
            "no {}: run `cargo xtask bootstrap`",
            root.join("bin/decomp").display()
        ))
    }
}
