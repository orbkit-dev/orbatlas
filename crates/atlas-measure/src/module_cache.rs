// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The image a measured file was measured from, looked up in the store (ps4-abi ABI-46, doc-5 §4,
//! ps4-abi decision-32): `<store>/<platform>/firmware/<firmware>/<console path>`, the platform the
//! measured file's image names (absent: PS4), and only that image (ATL-66.2). Its sha256
//! must be the one `measured/` records; an image from another firmware, or another dump, is refused
//! with a message that says what to copy and from where. Nothing here writes a file.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use atlas_image::image::Image;

/// The image `measured` names, and where it has to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub library: String,
    /// `ps4` or `ps5`, as the measured file's image names it (absent: PS4).
    pub platform: String,
    pub firmware: String,
    /// The console path, `/system/common/lib/libkernel.sprx`.
    pub source_path: String,
    pub sha256: String,
    /// `<store>/<platform>/firmware/<firmware>/<console path>`.
    pub path: PathBuf,
    /// The home directory, written `~` where the path is under it.
    pub home: Option<PathBuf>,
}

impl Wanted {
    /// The image `measured` names, in the store at `store`.
    pub fn of(store: &Path, home: Option<&Path>, measured: &Value) -> Result<Wanted, String> {
        let library = measured["library"].as_str().unwrap_or("?").to_string();
        let image: atlas_format::measured::Image =
            atlas_format::measured::read(&measured["image"]).unwrap_or_default();
        let field = |key: &str, value: Option<String>| {
            value.filter(|s| !s.is_empty()).ok_or_else(|| {
                format!(
                    "the measurement of {library} records no image {key}, so no image is looked for"
                )
            })
        };
        let (firmware, source_path, sha256) = (
            field("firmware", image.firmware)?,
            field("source_path", image.source_path)?,
            field("sha256", image.sha256)?,
        );
        let platform = image
            .platform
            .unwrap_or_else(|| atlas_format::conventions::DEFAULT_PLATFORM.to_string());
        // ATL-84: an image of a caller corpus lies in the corpus, at its path below its root.
        let path = match measured["image"]["corpus"].as_str() {
            Some(corpus) => corpora_dir(store, &platform)
                .join(corpus)
                .join(&source_path),
            None => {
                firmware_dir(store, &platform, &firmware).join(source_path.trim_start_matches('/'))
            }
        };
        Ok(Wanted {
            library,
            platform,
            firmware,
            source_path,
            sha256,
            path,
            home: home.map(Path::to_path_buf),
        })
    }

    fn file_name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    /// The directory, with the home directory written `~` as a person types it.
    fn shown_dir(&self) -> String {
        let dir = self.path.parent().unwrap_or(Path::new("/"));
        match self.home.as_deref().and_then(|h| dir.strip_prefix(h).ok()) {
            Some(rest) => format!("~/{}/", rest.display()),
            None => format!("{}/", dir.display()),
        }
    }

    fn advice(&self) -> String {
        format!(
            "Copy it from your own console, firmware {fw}, then run:  atlas-cli store \
             add-firmware <dir> --platform {platform} --firmware {fw}\nAn image from another firmware is not used: \
             its offsets differ, and its code is not what was measured.",
            fw = self.firmware,
            platform = self.platform
        )
    }

    /// ps4-abi doc-5 §4: no file where the image has to be.
    pub fn missing(&self) -> String {
        format!(
            "No {} for firmware {} in {}.\nThe measurement of {} was made from that image (sha256 \
             {}). {}",
            self.file_name(),
            self.firmware,
            self.shown_dir(),
            self.library,
            self.sha256,
            self.advice()
        )
    }

    /// ps4-abi doc-5 §4: a file with the right name and another sha256.
    pub fn different(&self, found: &str) -> String {
        format!(
            "The {} for firmware {} in {} has sha256 {found}, not {}.\nThe measurement of {} was \
             made from the image with sha256 {}. {}",
            self.file_name(),
            self.firmware,
            self.shown_dir(),
            self.sha256,
            self.library,
            self.sha256,
            self.advice()
        )
    }
}

/// `<store>/<platform>/firmware/<firmware>`: one firmware's modules, as the store lays them out
/// (atlas-project's `Store::firmware`, ps4-abi decision-32).
pub fn firmware_dir(store: &Path, platform: &str, firmware: &str) -> PathBuf {
    store.join(platform).join("firmware").join(firmware)
}

/// The bytes of the image `measured` was measured from, as they lie in the store at `store`, or ps4-abi doc-5 §4's
/// message saying why not, with `home` written `~`.
pub fn find(store: &Path, home: Option<&Path>, measured: &Value) -> Result<Vec<u8>, String> {
    let wanted = Wanted::of(store, home, measured)?;
    let raw = match std::fs::read(&wanted.path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(wanted.missing()),
        Err(e) => return Err(format!("{}: {e}", wanted.path.display())),
    };
    let found = atlas_shared::sha256(&raw);
    if found != wanted.sha256 {
        return Err(wanted.different(&found));
    }
    Ok(raw)
}

/// The image `measured` was measured from, read for listing; a SELF is unwrapped first.
pub fn open(store: &Path, home: Option<&Path>, measured: &Value) -> Result<Image, String> {
    let raw = find(store, home, measured)?;
    let path = Wanted::of(store, home, measured)?.path;
    Image::read(raw).map_err(|e| format!("{}: {e}", path.display()))
}

/// The console's library directories an image of a library nothing measures is looked for in, in
/// the order the inputs rank them.
pub const LIBRARY_DIRS: &[&str] = &["system/common/lib", "system/priv/lib"];

/// How the file name of a PS5 library's native build ends. PS5's libSceSysmodule loads that file for
/// a PS5 program, and the plain `<name>.sprx` for a PS4 program. PS4 has no such file.
pub const NATIVE: &str = ".native.sprx";

/// Which of `files`, the images of one directory by file name, is the image of `library`
/// (atl-107.91): `<library>.native.sprx`, else `<library>.sprx`, else the only `.native.sprx`,
/// each only where it `exports` the library. None where none of them does, or where several native
/// files do and none is named after the library. A native file may export the library under the
/// plain name or under a name of its own; `library` is always the name that the image exports.
/// `exports` is asked of as few files as decide it.
pub fn own_image<'a>(
    library: &str,
    files: &[&'a str],
    mut exports: impl FnMut(&str) -> bool,
) -> Option<&'a str> {
    for own in [format!("{library}{NATIVE}"), format!("{library}.sprx")] {
        if let Some(&file) = files.iter().find(|&&f| f == own) {
            if exports(file) {
                return Some(file);
            }
        }
    }
    let native: Vec<&str> = files
        .iter()
        .filter(|f| f.ends_with(NATIVE) && exports(f))
        .copied()
        .collect();
    match native[..] {
        [one] => Some(one),
        _ => None,
    }
}

/// The libraries that the image at `path` exports where it is laid out for `platform`, none where it
/// is another platform's; or why it does not read.
fn exported(path: &Path, platform: &str) -> Result<Vec<String>, String> {
    std::fs::read(path)
        .map_err(|e| e.to_string())
        .and_then(atlas_image::sce::unwrap_self)
        .and_then(|elf| atlas_image::sce::SceImage::parse(&elf).map_err(|e| e.to_string()))
        .map(|image| {
            if image.platform.name() == platform {
                image.libraries
            } else {
                Vec::new()
            }
        })
        .map_err(|why| format!("{}: {why}", path.display()))
}

/// The file names of the native files in `dir`, sorted; none where there is no such directory.
fn native_files(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(NATIVE))
        .collect();
    names.sort();
    names
}

/// The console path (`/system/common/lib/<file>`) of the image that the code of `library`, which
/// nothing measures, is read from, below `root`, a firmware's directory in the store: in the first
/// of [`LIBRARY_DIRS`] that holds one, [`own_image`], else the file named after the library. None
/// where the store holds none; an image that has to be asked and does not read is refused, never
/// passed over. `exports` is [`exported`], or what was kept of it.
fn image_of(
    root: &Path,
    library: &str,
    exports: &mut dyn FnMut(&Path) -> Result<Vec<String>, String>,
) -> Result<Option<String>, String> {
    let plain = format!("{library}.sprx");
    for dir in LIBRARY_DIRS {
        let at = root.join(dir);
        let mut files = native_files(&at);
        // A directory without a native file, as each of PS4's is, has nothing to choose from.
        let mut found = None;
        if !files.is_empty() {
            files.push(plain.clone());
            files.retain(|f| at.join(f).is_file());
            let files: Vec<&str> = files.iter().map(String::as_str).collect();
            let mut unread = None;
            let own = own_image(library, &files, |file| match exports(&at.join(file)) {
                Ok(libraries) => libraries.iter().any(|l| l == library),
                Err(why) => {
                    unread.get_or_insert(why);
                    false
                }
            });
            if let Some(why) = unread {
                return Err(why);
            }
            found = own.map(str::to_string);
        }
        let file = found.unwrap_or_else(|| plain.clone());
        if at.join(&file).is_file() {
            return Ok(Some(format!("/{dir}/{file}")));
        }
    }
    Ok(None)
}

/// The library name by which the code of each system image of one firmware opens, where one does
/// (atl-107.91): two files may export one library, and its name opens one of them alone.
#[derive(Debug, Clone)]
pub struct ImageNames {
    root: PathBuf,
    platform: String,
    /// The native files, once listed.
    natives: Option<Vec<PathBuf>>,
    exports: BTreeMap<PathBuf, Result<Vec<String>, String>>,
}

impl ImageNames {
    /// Of `platform` at `firmware` in the store at `store`; nothing is read before it is asked.
    pub fn new(store: &Path, platform: &str, firmware: &str) -> ImageNames {
        ImageNames {
            root: firmware_dir(store, platform, firmware),
            platform: platform.to_string(),
            natives: None,
            exports: BTreeMap::new(),
        }
    }

    fn exports(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let platform = &self.platform;
        self.exports
            .entry(path.to_path_buf())
            .or_insert_with(|| exported(path, platform))
            .clone()
    }

    /// The console path of the image at `path`, where it is one of this firmware's.
    pub fn console_path(&self, path: &Path) -> Option<String> {
        let below = path.strip_prefix(&self.root).ok()?.to_str()?;
        system_file(&format!("/{below}"))?;
        Some(format!("/{below}"))
    }

    /// The names a library may have whose image is the file at `path`: the file's own name without
    /// its extension, or, for a native file, each library that it exports, the one with the plain
    /// name first. A native file's name does not say what its library is called.
    pub fn libraries(&mut self, path: &Path) -> Vec<String> {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let stem = file.rsplit_once('.').map_or(&*file, |(stem, _)| stem);
        if let Some(plain) = file.strip_suffix(NATIVE) {
            let mut exports = self.exports(path).unwrap_or_default();
            exports.sort_by_key(|l| (l != plain, l != stem));
            if !exports.is_empty() {
                return exports;
            }
        }
        vec![stem.to_string()]
    }

    /// Whether the code of `library`, where nothing measures it, is read from the file at `path`:
    /// what [`unmeasured`] answers, without reading an image that cannot change the answer.
    pub fn opens(&mut self, library: &str, path: &Path) -> bool {
        let natives = self.natives.get_or_insert_with(|| {
            let dirs = LIBRARY_DIRS.iter().map(|dir| self.root.join(dir));
            dirs.flat_map(|dir| native_files(&dir).into_iter().map(move |f| dir.join(f)))
                .collect()
        });
        let natives = natives.clone();
        let exports_it = |names: &mut ImageNames, native: &PathBuf| {
            names
                .exports(native)
                .map_or(true, |l| l.iter().any(|l| l == library))
        };
        if !natives.iter().any(|n| exports_it(self, n)) {
            // No native file is this library's, so the first file named after it is.
            let plain = format!("{library}.sprx");
            let mut files = LIBRARY_DIRS.iter().map(|d| self.root.join(d).join(&plain));
            return files.find(|f| f.is_file()).as_deref() == Some(path);
        }
        let root = self.root.clone();
        let found = image_of(&root, library, &mut |p| self.exports(p));
        found.ok().flatten().is_some_and(|console| {
            console
                .strip_prefix('/')
                .is_some_and(|below| root.join(below) == path)
        })
    }
}

/// The file's name in `path`, a console path of an image in one of [`LIBRARY_DIRS`]; none for any
/// other path.
fn system_file(path: &str) -> Option<&str> {
    let below = path.strip_prefix('/')?;
    LIBRARY_DIRS.iter().find_map(|dir| {
        let file = below.strip_prefix(dir)?.strip_prefix('/')?;
        (!file.is_empty() && !file.contains('/') && file != "..").then_some(file)
    })
}

/// atl-107.91: the system image at the console path `path` (`/system/common/lib/<file>`), as the
/// store at `store` holds it for `platform` at `firmware`, in the shape [`unmeasured`] gives, named
/// `library`: a file whose library's name opens another one, or a measurement of another one. Its
/// code is read only, and nothing of it is written anywhere.
pub fn system_image(
    store: &Path,
    platform: &str,
    path: &str,
    library: &str,
    firmware: &str,
) -> Result<Value, String> {
    system_file(path).ok_or_else(|| format!("{path} is no image of a system library"))?;
    let file = firmware_dir(store, platform, firmware).join(path.trim_start_matches('/'));
    // Said without the store's own path: the id names the image, not where a person keeps it.
    let raw = std::fs::read(&file).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            format!("the store has no {path} for {platform} firmware {firmware}")
        }
        _ => format!("the store's {path} for {platform} firmware {firmware} does not read: {e}"),
    })?;
    Ok(shape(platform, library, firmware, path, &raw))
}

/// An image that nothing measures, in the shape a measured one's file has.
fn shape(platform: &str, library: &str, firmware: &str, path: &str, raw: &[u8]) -> Value {
    let mut found = serde_json::json!({
        "library": library,
        "image": {
            "firmware": firmware,
            "source_path": path,
            "sha256": atlas_shared::sha256(raw),
        },
        "functions": {},
        "unmeasured": true,
    });
    // As a measured file names it: absent for PS4 (ps4-abi decision-29 §6b).
    if platform != atlas_format::conventions::DEFAULT_PLATFORM {
        found["image"]["platform"] = platform.into();
    }
    found
}

/// What to say after `library` was not found below `root`, a platform's root in measured/, where its
/// native file is measured under a name of its own: a sentence with that name
/// (`libSceSaveData_native`, from `libSceSaveData.native.sprx`, for libSceSaveData). None where
/// `library` is measured, or no library of `root` whose name begins with it is of that file.
pub fn native_hint(root: &Path, library: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Core {
        image: Where,
    }
    #[derive(serde::Deserialize)]
    struct Where {
        source_path: String,
    }
    if atlas_format::layout::has_library(root, library) {
        return None;
    }
    let file = format!("{library}{NATIVE}");
    atlas_format::layout::libraries(root)
        .into_iter()
        .filter(|l| l.starts_with(library))
        .find_map(|l| {
            let core =
                atlas_format::layout::file(&atlas_format::layout::library_dir(root, &l), "core");
            let core: Core = serde_json::from_str(&std::fs::read_to_string(core).ok()?).ok()?;
            let path = core.image.source_path;
            (path.rsplit('/').next() == Some(file.as_str())).then(|| {
                format!("PS5 programs use the native library instead: {l}, measured from {path}")
            })
        })
}

/// `said`, a refusal that ends without a full stop, with [`native_hint`]'s sentence after it.
pub fn with_native_hint(said: String, root: &Path, library: &str) -> String {
    match native_hint(root, library) {
        Some(hint) => format!("{said}. {hint}"),
        None => said,
    }
}

/// Which image of `library`, a library nothing measures, the store at `store` holds for `platform` at
/// `firmware`
/// (ps4-abi ABI-136.22): `{"library", "image": {"firmware", "source_path", "sha256"}, "functions": {},
/// "unmeasured": true}`, in the shape [`open`] and the code read, its sha256 the file's own, since
/// no measurement records one; or why the store holds none. The image is [`own_image`]'s, as
/// `measure --library` takes it, else the file named after the library. It holds no measurement and
/// is never written anywhere.
pub fn unmeasured(
    store: &Path,
    home: Option<&Path>,
    platform: &str,
    library: &str,
    firmware: &str,
) -> Result<Value, String> {
    let cache = firmware_dir(store, platform, firmware);
    let file = format!("{library}.sprx");
    if let Some(path) = image_of(&cache, library, &mut |p| exported(p, platform))? {
        let at = cache.join(path.trim_start_matches('/'));
        let raw = std::fs::read(&at).map_err(|e| format!("{}: {e}", at.display()))?;
        return Ok(shape(platform, library, firmware, &path, &raw));
    }
    let wanted = Wanted {
        library: library.to_string(),
        platform: platform.to_string(),
        firmware: firmware.to_string(),
        source_path: format!("/{}/{file}", LIBRARY_DIRS[0]),
        sha256: String::new(),
        path: cache.join(LIBRARY_DIRS[0]).join(&file),
        home: home.map(Path::to_path_buf),
    };
    Err(format!(
        "No {file} for firmware {firmware} in {} or its system/priv/lib/.\n{library} is not \
         measured, so its code is read from the store's image of the firmware shown, and the store \
         holds none. Copy it from your own console, firmware {firmware}, then run:  atlas-cli store \
         add-firmware <dir> --platform {platform} --firmware {firmware}",
        wanted.shown_dir(),
    ))
}

/// Whether `measured` names an image of a library nothing measures ([`unmeasured`]), or of a
/// caller corpus ([`corpus_image`]).
pub fn is_unmeasured(measured: &Value) -> bool {
    measured["unmeasured"] == true
}

/// `<store>/<platform>/callers`: every caller corpus of a platform, as the store lays them out
/// (atlas-project's `Store::corpora`, ATL-66.2).
pub fn corpora_dir(store: &Path, platform: &str) -> PathBuf {
    store.join(platform).join("callers")
}

/// ATL-84: the image `image` of the caller corpus `corpus` of `platform`, as the store at `store`
/// holds it (`<store>/<platform>/callers/<corpus>/<image>`), in the shape [`open`] and the code
/// read a measured file's: `{"library", "image": {"firmware", "source_path", "sha256",
/// "corpus"}, "functions": {}, "unmeasured": true}`, its sha256 the file's own and `library` the
/// name given. A title's or Sony's application: it holds no measurement, nothing names it, and it
/// is never written anywhere; `firmware` is the one its imports are read at.
pub fn corpus_image(
    store: &Path,
    platform: &str,
    corpus: &str,
    image: &str,
    library: &str,
    firmware: &str,
) -> Result<Value, String> {
    if corpus.contains('/') || image.split('/').any(|p| p == ".." || p.is_empty()) {
        return Err(format!("{corpus}/{image} is no image below a corpus"));
    }
    let path = corpora_dir(store, platform).join(corpus).join(image);
    let sha256 = atlas_shared::sha256_file(&path).map_err(|e| {
        // Said without the store's own path, as [`system_image`]'s refusal is.
        let own = format!("{}: ", path.display());
        format!(
            "{image} of the corpus {corpus}: {}\nThe corpus {corpus} is read from the store: add \
             it with  atlas-cli store add-callers <dir> --id {corpus} --platform {platform}",
            e.strip_prefix(&own).unwrap_or(&e)
        )
    })?;
    let mut found = serde_json::json!({
        "library": library,
        "image": {
            "firmware": firmware,
            "source_path": image,
            "sha256": sha256,
            "corpus": corpus,
        },
        "functions": {},
        "unmeasured": true,
    });
    if platform != atlas_format::conventions::DEFAULT_PLATFORM {
        found["image"]["platform"] = platform.into();
    }
    Ok(found)
}

/// Whether `measured` names an image of a caller corpus ([`corpus_image`]).
pub fn is_corpus_image(measured: &Value) -> bool {
    measured["image"]["corpus"].is_string()
}

/// ATL-84: the code of the image at `path` (a decrypted SELF or a plain ELF): each executable
/// segment's `[start, end)` at load base 0, as the loader lays it out for the measurement and the
/// code view (`atlas_probe::Module`), the addresses a call site and a line of its code are given
/// at. Nothing of the image is kept.
pub fn image_code(path: &Path) -> Result<Vec<(u64, u64)>, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let elf = atlas_image::sce::unwrap_self(raw)?;
    let image = atlas_image::sce::SceImage::parse(&elf).map_err(|e| e.to_string())?;
    let module =
        atlas_probe::Module::parse_with(&elf, &image.load_spec()).map_err(|e| e.to_string())?;
    Ok(module
        .segments
        .iter()
        .filter(|s| s.executable)
        .map(|s| (s.vaddr, s.vaddr.saturating_add(s.memsz)))
        .collect())
}

/// ATL-84: every caller corpus of `platform` the store at `store` holds, by id, as the caller
/// sweep finds them ([`crate::xrefs::sources`]): each directory of `<store>/<platform>/callers`,
/// by name.
pub fn corpus_ids(store: &Path, platform: &str) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(corpora_dir(store, platform))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    ids.sort();
    ids
}

/// ATL-84: the images of the caller corpus `corpus` of `platform` in the store at `store`, each by
/// its path below the corpus's root, as the sweep lists them ([`crate::ceilings::Corpus::scan`]);
/// `None` where the store holds no such corpus.
pub fn corpus_images(store: &Path, platform: &str, corpus: &str) -> Option<Vec<String>> {
    if corpus.is_empty() || corpus.contains('/') || corpus == "." || corpus == ".." {
        return None;
    }
    let root = corpora_dir(store, platform).join(corpus);
    if !root.is_dir() {
        return None;
    }
    let scanned = crate::ceilings::Corpus::scan(&root, corpus).ok()?;
    Some(scanned.images.iter().map(|p| scanned.label(p)).collect())
}

#[cfg(test)]
mod tests {
    use super::own_image;

    /// `library`'s image where each of `images` is a file and the libraries it exports.
    fn image<'a>(library: &str, images: &[(&'a str, &[&str])]) -> Option<&'a str> {
        let files: Vec<&str> = images.iter().map(|(f, _)| *f).collect();
        own_image(library, &files, |file| {
            images
                .iter()
                .any(|(f, exports)| *f == file && exports.contains(&library))
        })
    }

    #[test]
    fn a_library_s_native_file_comes_before_the_plain_one_where_it_exports_it() {
        let (plain, native) = ("libSceInvented.sprx", "libSceInvented.native.sprx");
        let own: &[&str] = &["libSceInvented"];
        assert_eq!(
            Some(native),
            image("libSceInvented", &[(plain, own), (native, own)])
        );
        // The controls: no native file, and a native file that exports another name.
        assert_eq!(Some(plain), image("libSceInvented", &[(plain, own)]));
        let other: &[&str] = &["libSceInvented_native"];
        let both = [(plain, own), (native, other)];
        assert_eq!(Some(plain), image("libSceInvented", &both));

        // The other name is found by what the file exports; the control has two files that export it.
        assert_eq!(Some(native), image("libSceInvented_native", &both));
        let two = [both[0], both[1], ("libSceOther.native.sprx", other)];
        assert_eq!(None, image("libSceInvented_native", &two));
        // A name with a dot is the native file's own; the control is the plain name beside it.
        let dotted: &[&str] = &["libSceInvented.native"];
        let both = [(plain, own), (native, dotted)];
        assert_eq!(Some(native), image("libSceInvented.native", &both));
        assert_eq!(Some(plain), image("libSceInvented", &both));
        // The plain file comes before a native file named after another library.
        let both = [(plain, own), ("libSceOther.native.sprx", own)];
        assert_eq!(Some(plain), image("libSceInvented", &both));
        // An image that is no native file and has another name is left to the caller.
        assert_eq!(None, image("libSceInvented", &[("libSceOther.sprx", own)]));
    }

    #[test]
    fn an_image_is_asked_only_until_the_library_is_found() {
        let files = ["a.native.sprx", "a.sprx", "b.native.sprx"];
        let asked = |library: &str| {
            let mut asked = Vec::new();
            own_image(library, &files, |f| {
                asked.push(f.to_string());
                f == "a.sprx" || f == "b.native.sprx"
            });
            asked
        };
        assert_eq!(asked("a"), ["a.native.sprx", "a.sprx"]);
        // The control: a library that no file is named after is looked for in every native file.
        assert_eq!(asked("c"), ["a.native.sprx", "b.native.sprx"]);
    }
}
