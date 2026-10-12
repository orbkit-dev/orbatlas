//! Inputs the tests build, so what each command must copy, skip and refuse is known by
//! construction: an ELF header, a file with a SELF's magic, a param.sfo. Every scratch directory has
//! its own home, and every [`Locator`] is made here, so nothing reads the person's store.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use atlas_project::Locator;

pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("atlas-project-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(dir.join("home")).expect("a scratch directory");
        Scratch(std::fs::canonicalize(dir).expect("canonical"))
    }

    pub fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    pub fn store(&self) -> PathBuf {
        self.0.join("store")
    }

    /// A locator with HOME here and no ORBATLAS_STORE.
    pub fn locator(&self) -> Locator {
        Locator {
            home: Some(self.home()),
            store_var: None,
        }
    }

    /// A locator with HOME here and ORBATLAS_STORE naming `store`.
    pub fn locator_with(&self, store: &Path) -> Locator {
        Locator {
            home: Some(self.home()),
            store_var: Some(store.as_os_str().to_owned()),
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

pub fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("mkdir");
    std::fs::write(path, bytes).expect("written");
}

/// An ELF64 header for an x86-64 shared object with no segments: 64 bytes, laid out as the format
/// is, and the `tag` after it so two of them differ.
pub fn elf(tag: &[u8]) -> Vec<u8> {
    let mut b = vec![0x7f, b'E', b'L', b'F', 2, 1, 1, 9];
    b.resize(16, 0);
    b.extend_from_slice(&3u16.to_le_bytes()); // e_type: ET_DYN
    b.extend_from_slice(&62u16.to_le_bytes()); // e_machine: x86-64
    b.extend_from_slice(&1u32.to_le_bytes()); // e_version
    b.extend_from_slice(&[0; 24]); // e_entry, e_phoff, e_shoff
    b.extend_from_slice(&0u32.to_le_bytes()); // e_flags
    for half in [64u16, 56, 0, 64, 0, 0] {
        b.extend_from_slice(&half.to_le_bytes());
    }
    assert_eq!(64, b.len());
    b.extend_from_slice(tag);
    b
}

/// A file that starts with a SELF's magic, `len` bytes long.
pub fn self_file(len: usize) -> Vec<u8> {
    let mut b = vec![0x4f, 0x15, 0x3d, 0x1d];
    b.resize(len, 0x5a);
    b
}

/// A param.sfo holding CATEGORY and TITLE_ID, laid out as the format is: header, index, keys, data.
pub fn param_sfo(title: &str) -> Vec<u8> {
    let entries: [(&str, &[u8]); 2] = [("CATEGORY", b"gd\0\0"), ("TITLE_ID", title.as_bytes())];
    let (mut keys, mut data, mut index) = (Vec::new(), Vec::new(), Vec::new());
    for (key, value) in entries {
        let key_at = keys.len() as u16;
        keys.extend_from_slice(key.as_bytes());
        keys.push(0);
        let data_at = data.len() as u32;
        let mut v = value.to_vec();
        v.push(0);
        let max = v.len().next_multiple_of(4);
        index.extend_from_slice(&key_at.to_le_bytes());
        index.extend_from_slice(&0x0204u16.to_le_bytes());
        index.extend_from_slice(&(v.len() as u32).to_le_bytes());
        index.extend_from_slice(&(max as u32).to_le_bytes());
        index.extend_from_slice(&data_at.to_le_bytes());
        v.resize(max, 0);
        data.extend_from_slice(&v);
    }
    keys.resize(keys.len().next_multiple_of(4), 0);
    let keys_at = 20 + index.len();
    let data_at = keys_at + keys.len();
    let mut out = b"\0PSF".to_vec();
    out.extend_from_slice(&0x0101u32.to_le_bytes());
    out.extend_from_slice(&(keys_at as u32).to_le_bytes());
    out.extend_from_slice(&(data_at as u32).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    out.extend(index);
    out.extend(keys);
    out.extend(data);
    out
}

/// The manifest's paths, in order.
pub fn listed(store: &Path) -> Vec<String> {
    std::fs::read_to_string(store.join("MANIFEST.tsv"))
        .expect("a manifest")
        .lines()
        .skip(1)
        .map(|l| l.split('\t').next().unwrap_or("").to_string())
        .collect()
}

/// A dump's reader that says what it is told and reads nothing (atlas-app holds the real one, over
/// the images): `platform`, and `firmware` where given.
pub fn says(
    platform: &'static str,
    firmware: Option<&'static str>,
) -> impl Fn(&Path, &[PathBuf]) -> Result<atlas_project::Dumped, String> {
    move |_, _| {
        Ok(atlas_project::Dumped {
            platform: platform.into(),
            firmware: firmware.map(Into::into),
            notes: Vec::new(),
        })
    }
}

/// A title's reader that leaves nothing and says nothing (atlas-app holds the real one, over the
/// images, ATL-69).
pub fn as_is(_: &Path, _: &[PathBuf], _: &str) -> Result<atlas_project::Titled, String> {
    Ok(atlas_project::Titled::default())
}

/// A PS5 title's param.json naming `title`, with the other fields a title's holds invented.
pub fn param_json(title: &str) -> Vec<u8> {
    format!(
        "{{\"applicationCategoryType\": 0, \"contentId\": \"XX0000-{title}_00-INVENTEDTITLE000\", \
         \"contentVersion\": \"01.000.000\", \"sdkVersion\": \"0x0100000000000000\", \
         \"titleId\": \"{title}\"}}"
    )
    .into_bytes()
}
