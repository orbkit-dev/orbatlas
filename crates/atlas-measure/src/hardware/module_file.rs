// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The file a module was loaded from, as what a value in a dump was known from (atl-107.94): its
//! name, the sizes of its segments, how many it has, and the first bytes of its dynamic data. The
//! form of such a source is held where the runs are read; the file itself, which is the owner's and
//! never published, by [`verify_images`].

use atlas_format::hardware::known::{integer, text};
use atlas_shared::sce::{PT_SCE_DYNLIBDATA, PT_SCE_RELRO};

use super::*;

const PT_LOAD: u32 = 1;
/// A segment in memory takes whole pages of this many bytes.
const PAGE: u64 = 0x4000;

/// What a source of the form `image` reads of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reads {
    FileName,
    /// The size in memory of the segment of this number, in whole pages.
    SegmentSize(usize),
    SegmentCount,
    /// The first bytes of the data its dynamic section speaks of.
    DynamicData,
}

/// A source of the form `image`: the file a module was loaded from.
pub(super) struct Image<'a> {
    /// Its path on the console, as a target's `module`.
    path: &'a str,
    sha256: &'a str,
    pub(super) reads: Reads,
}

impl Image<'_> {
    pub(super) fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

pub(super) fn image_source(source: &Value) -> Result<Image<'_>, String> {
    let path = strings(&source["image"], "source.image")?;
    let normal = path.starts_with('/') && !path.split('/').any(|p| p == "." || p == "..");
    if !normal || path.ends_with('/') {
        return Err(format!(
            "source.image {path:?} is no path of a file on the console"
        ));
    }
    let sha256 = strings(&source["sha256"], "source.sha256")?;
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if sha256.len() != 64 || !sha256.bytes().all(hex) {
        return Err(format!("source.sha256 {sha256:?} is not a sha256"));
    }
    let reads = strings(&source["reads"], "source.reads")?;
    let segment = reads
        .strip_prefix("segment_size[")
        .and_then(|r| r.strip_suffix(']'))
        .and_then(|k| k.parse().ok());
    let reads = match (reads, segment) {
        (_, Some(k)) => Reads::SegmentSize(k),
        ("file_name", _) => Reads::FileName,
        ("segment_count", _) => Reads::SegmentCount,
        ("dynamic_data", _) => Reads::DynamicData,
        _ => {
            return Err(format!(
                "source.reads {reads:?} is none of file_name, segment_size[k], segment_count, \
                 dynamic_data"
            ))
        }
    };
    Ok(Image {
        path,
        sha256,
        reads,
    })
}

/// A program header, as far as it is read here.
struct Header {
    kind: u32,
    offset: u64,
    memory: u64,
}

fn headers(elf: &[u8]) -> Option<Vec<Header>> {
    let word = |at: usize| Some(u64::from_le_bytes(elf.get(at..at + 8)?.try_into().ok()?));
    let half = |at: usize| Some(u16::from_le_bytes(elf.get(at..at + 2)?.try_into().ok()?));
    let table = usize::try_from(word(0x20)?).ok()?;
    let (each, count) = (usize::from(half(0x36)?), usize::from(half(0x38)?));
    let header = |i: usize| {
        let at = table.checked_add(i * each)?;
        elf.get(at..at.checked_add(0x38)?)?;
        Some(Header {
            kind: word(at)? as u32,
            offset: word(at + 8)?,
            memory: word(at + 0x28)?,
        })
    };
    (0..count).map(header).collect()
}

/// The segments a module is loaded in, in the order the kernel lists them: those of the plain type,
/// then the ones made read only after the relocations. Each its size in memory.
fn segments(headers: &[Header]) -> Vec<u64> {
    let of = |kind: u32| headers.iter().filter(move |h| h.kind == kind);
    of(PT_LOAD)
        .chain(of(PT_SCE_RELRO))
        .map(|h| h.memory)
        .collect()
}

/// Whether the module file `raw` gives `bytes` where `image` reads it.
fn holds(image: &Image, raw: Vec<u8>, bytes: &[u8]) -> Result<bool, String> {
    let elf = atlas_image::sce::unwrap_self(raw)?;
    let headers = headers(&elf).ok_or("its program headers are cut short")?;
    let sizes = segments(&headers);
    Ok(match image.reads {
        Reads::FileName => text(bytes) == Some(image.name()),
        Reads::SegmentCount => integer(bytes) == Some(sizes.len() as u64),
        Reads::SegmentSize(k) => {
            let size = sizes.get(k).and_then(|s| s.checked_next_multiple_of(PAGE));
            size.is_some() && integer(bytes) == size
        }
        Reads::DynamicData => {
            let data = headers.iter().find(|h| h.kind == PT_SCE_DYNLIBDATA);
            let start = data.and_then(|h| usize::try_from(h.offset).ok());
            start
                .and_then(|s| elf.get(s..s.checked_add(bytes.len())?))
                .is_some_and(|d| d == bytes)
        }
    })
}

/// Every module file a run under `dir` knows a value from, held to its sha256 and to the value; the
/// files are below `store`, as `<platform>/firmware/<row>` keeps them. How many values.
pub fn verify_images(dir: &Path, store: &Path) -> Result<usize, String> {
    let mut checked = 0;
    for manifest in manifests(dir)? {
        let shown = manifest.path.display().to_string();
        let e = |what: String| format!("{shown}: {what}");
        let text = std::fs::read_to_string(&manifest.path).map_err(|x| e(x.to_string()))?;
        let doc: Value = serde_json::from_str(&text).map_err(|x| e(x.to_string()))?;
        for (i, c) in doc["corroboration"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .filter(|(_, c)| c["source"].get("image").is_some())
        {
            let e = |what: String| e(format!("corroboration[{i}]: {what}"));
            let image = image_source(&c["source"]).map_err(e)?;
            let row = atlas_format::firmware::row_of_record(
                atlas_format::firmware::ROWS,
                manifest.platform,
                doc["firmware"].as_str(),
            )
            .map_err(e)?;
            let file = store
                .join(row.platform)
                .join("firmware")
                .join(row.firmware)
                .join(image.path.trim_start_matches('/'));
            let raw = std::fs::read(&file)
                .map_err(|x| e(format!("{} is not in the store: {x}", image.path)))?;
            if atlas_shared::sha256(&raw) != image.sha256 {
                return Err(e(format!(
                    "the store's {} has another sha256 than {}",
                    image.path, image.sha256
                )));
            }
            let bytes = c["bytes"]
                .as_str()
                .and_then(atlas_format::hardware::parse_hex_string);
            let bytes = bytes.ok_or_else(|| e("bytes is hex bytes".into()))?;
            if !holds(&image, raw, &bytes).map_err(e)? {
                return Err(e(format!(
                    "{} does not give {} for {}",
                    image.path,
                    hex_string(&bytes),
                    c["source"]["reads"]
                )));
            }
            checked += 1;
        }
    }
    Ok(checked)
}
