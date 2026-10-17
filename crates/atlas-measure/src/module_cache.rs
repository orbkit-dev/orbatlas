// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The image a measured file was measured from, looked up in the store (ps4-abi ABI-46, doc-5 §4,
//! ps4-abi decision-32): `<store>/<platform>/firmware/<firmware>/<console path>`, the platform the
//! measured file's image names (absent: PS4), and only that image (ATL-66.2). Its sha256
//! must be the one `measured/` records; an image from another firmware, or another dump, is refused
//! with a message that says what to copy and from where. Nothing here writes a file.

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

/// Which image of `library`, a library nothing measures, the store at `store` holds for `platform` at
/// `firmware`
/// (ps4-abi ABI-136.22): `{"library", "image": {"firmware", "source_path", "sha256"}, "functions": {},
/// "unmeasured": true}`, in the shape [`open`] and the code read, its sha256 the file's own, since
/// no measurement records one; or why the store holds none. It holds no measurement and is never
/// written anywhere.
pub fn unmeasured(
    store: &Path,
    home: Option<&Path>,
    platform: &str,
    library: &str,
    firmware: &str,
) -> Result<Value, String> {
    let cache = firmware_dir(store, platform, firmware);
    let file = format!("{library}.sprx");
    for dir in LIBRARY_DIRS {
        let path = cache.join(dir).join(&file);
        let raw = match std::fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut found = serde_json::json!({
            "library": library,
            "image": {
                "firmware": firmware,
                "source_path": format!("/{dir}/{file}"),
                "sha256": atlas_shared::sha256(&raw),
            },
            "functions": {},
            "unmeasured": true,
        });
        // As a measured file names it: absent for PS4 (ps4-abi decision-29 §6b).
        if platform != atlas_format::conventions::DEFAULT_PLATFORM {
            found["image"]["platform"] = platform.into();
        }
        return Ok(found);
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
        format!(
            "{}: {e}\nThe corpus {corpus} is read from the store: add it with  atlas-cli store \
             add-callers <dir> --id {corpus} --platform {platform}",
            path.display()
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
