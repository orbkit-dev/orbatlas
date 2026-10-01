// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The image a measured file was measured from, looked up in the store (ps4-abi ABI-46, doc-5 §4,
//! ps4-abi decision-32): `<store>/ps4/firmware/<firmware>/<console path>`, and only that image. Its sha256
//! must be the one `measured/` records; an image from another firmware, or another dump, is refused
//! with a message that says what to copy and from where. Nothing here writes a file.

use std::path::{Path, PathBuf};

use serde_json::Value;

use atlas_image::image::Image;

/// The image `measured` names, and where it has to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub library: String,
    pub firmware: String,
    /// The console path, `/system/common/lib/libkernel.sprx`.
    pub source_path: String,
    pub sha256: String,
    /// `<cache>/<firmware>/<console path>`.
    pub path: PathBuf,
    /// The home directory, written `~` where the path is under it.
    pub home: Option<PathBuf>,
}

impl Wanted {
    pub fn of(cache: &Path, home: Option<&Path>, measured: &Value) -> Result<Wanted, String> {
        let library = measured["library"].as_str().unwrap_or("?").to_string();
        let image: atlas_format::measured::Image =
            atlas_format::measured::read(&measured["image"]).unwrap_or_default();
        let field = |key: &str, value: Option<String>| {
            value.filter(|s| !s.is_empty()).ok_or_else(|| {
                format!("measured/{library}.json records no image {key}, so no image is looked for")
            })
        };
        let (firmware, source_path, sha256) = (
            field("firmware", image.firmware)?,
            field("source_path", image.source_path)?,
            field("sha256", image.sha256)?,
        );
        let path = cache
            .join(&firmware)
            .join(source_path.trim_start_matches('/'));
        Ok(Wanted {
            library,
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
             add-firmware <dir> --platform ps4 --firmware {fw}\nAn image from another firmware is not used: \
             its offsets differ, and its code is not what was measured.",
            fw = self.firmware
        )
    }

    /// ps4-abi doc-5 §4: no file where the image has to be.
    pub fn missing(&self) -> String {
        format!(
            "No {} for firmware {} in {}.\nmeasured/{}.json was measured from that image (sha256 \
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
            "The {} for firmware {} in {} has sha256 {found}, not {}.\nmeasured/{}.json was \
             measured from the image with sha256 {}. {}",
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

fn sha256_hex(bytes: &[u8]) -> String {
    atlas_shared::sha256(bytes)
}

/// The bytes of the image `measured` was measured from, as they lie in `cache`, or ps4-abi doc-5 §4's
/// message saying why not, with `home` written `~`.
pub fn find(cache: &Path, home: Option<&Path>, measured: &Value) -> Result<Vec<u8>, String> {
    let wanted = Wanted::of(cache, home, measured)?;
    let raw = match std::fs::read(&wanted.path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(wanted.missing()),
        Err(e) => return Err(format!("{}: {e}", wanted.path.display())),
    };
    let found = sha256_hex(&raw);
    if found != wanted.sha256 {
        return Err(wanted.different(&found));
    }
    Ok(raw)
}

/// The image `measured` was measured from, read for listing; a SELF is unwrapped first.
pub fn open(cache: &Path, home: Option<&Path>, measured: &Value) -> Result<Image, String> {
    let raw = find(cache, home, measured)?;
    let path = Wanted::of(cache, home, measured)?.path;
    Image::read(raw).map_err(|e| format!("{}: {e}", path.display()))
}

/// The console's library directories an image of a library nothing measures is looked for in, in
/// the order the inputs rank them.
pub const LIBRARY_DIRS: &[&str] = &["system/common/lib", "system/priv/lib"];

/// Which image of `library`, a library nothing measures, the store holds for `firmware`
/// (ps4-abi ABI-136.22): `{"library", "image": {"firmware", "source_path", "sha256"}, "functions": {},
/// "unmeasured": true}`, in the shape [`open`] and the code read, its sha256 the file's own, since
/// no measurement records one; or why the store holds none. It holds no measurement and is never
/// written anywhere.
pub fn unmeasured(
    cache: &Path,
    home: Option<&Path>,
    library: &str,
    firmware: &str,
) -> Result<Value, String> {
    let file = format!("{library}.sprx");
    for dir in LIBRARY_DIRS {
        let path = cache.join(firmware).join(dir).join(&file);
        let raw = match std::fs::read(&path) {
            Ok(raw) => raw,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        return Ok(serde_json::json!({
            "library": library,
            "image": {
                "firmware": firmware,
                "source_path": format!("/{dir}/{file}"),
                "sha256": sha256_hex(&raw),
            },
            "functions": {},
            "unmeasured": true,
        }));
    }
    let wanted = Wanted {
        library: library.to_string(),
        firmware: firmware.to_string(),
        source_path: format!("/{}/{file}", LIBRARY_DIRS[0]),
        sha256: String::new(),
        path: cache.join(firmware).join(LIBRARY_DIRS[0]).join(&file),
        home: home.map(Path::to_path_buf),
    };
    Err(format!(
        "No {file} for firmware {firmware} in {} or its system/priv/lib/.\n{library} is not \
         measured, so its code is read from the store's image of the firmware shown, and the store \
         holds none. Copy it from your own console, firmware {firmware}, then run:  atlas-cli store \
         add-firmware <dir> --platform ps4 --firmware {firmware}",
        wanted.shown_dir(),
    ))
}

/// Whether `measured` names an image of a library nothing measures ([`unmeasured`]).
pub fn is_unmeasured(measured: &Value) -> bool {
    measured["unmeasured"] == true
}
