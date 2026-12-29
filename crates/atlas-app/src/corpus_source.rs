// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: a source read in a caller corpus (`{"kind": "reading", "corpus": "cusa-05952", "image":
//! "eboot.bin", "at": "0xa64c8a"}`) held to the store: the corpus one the store holds, as the caller
//! sweep finds corpora (a directory of `<store>/<platform>/callers`), the image one of its images
//! (as the sweep lists them, its path below the corpus's root), and the address in that image's
//! code (an executable segment). One reading for `check` and for the source form's check of a
//! pick. Readings must also start an instruction in atlas-decomp's listing. The parsed image
//! and its instruction evidence are kept in memory; nothing is written anywhere.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use atlas_choices::names::{self, ADDRESS_NOT_IN_CODE, IMAGE_NOT_IN_CORPUS, UNKNOWN_CORPUS};
use atlas_measure::module_cache;

/// What the store says of a corpus source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The store holds the corpus and its image, and the address lies in its code.
    Holds,
    /// Refused: the check's code, the source's key it is about (`corpus`, `image`, `at`), and why.
    Refused {
        code: &'static str,
        field: &'static str,
        why: String,
    },
    /// The store could not say (the image does not read): neither passed nor refused.
    Unverified(String),
}

/// An image's code, each executable segment's `[start, end)`, or why it does not read.
type Code = Result<Vec<(u64, u64)>, String>;
type Instructions = Result<
    (
        std::sync::Arc<atlas_image::image::Image>,
        crate::reading::Evidence,
    ),
    String,
>;

/// The caller corpora of one platform of a store, `<store>/<platform>/callers`, each corpus's
/// images and each image's code read once.
pub struct Corpora {
    store: PathBuf,
    platform: String,
    images: BTreeMap<String, Option<Vec<String>>>,
    code: BTreeMap<(String, String), Code>,
    instructions: BTreeMap<(String, String), Instructions>,
}

impl Corpora {
    /// The corpora of `platform` of the store at `store`.
    pub fn of(store: &Path, platform: &str) -> Corpora {
        Corpora {
            store: store.to_path_buf(),
            platform: platform.to_string(),
            images: BTreeMap::new(),
            code: BTreeMap::new(),
            instructions: BTreeMap::new(),
        }
    }

    /// The images of `corpus`, by their paths below its root; `None` where the store holds no
    /// such corpus.
    fn images(&mut self, corpus: &str) -> Option<&[String]> {
        let (store, platform) = (&self.store, &self.platform);
        self.images
            .entry(corpus.to_string())
            .or_insert_with(|| {
                names::is_corpus_id(corpus)
                    .then(|| module_cache::corpus_images(store, platform, corpus))
                    .flatten()
            })
            .as_deref()
    }

    /// The code of `image` of `corpus`: each executable segment's `[start, end)`.
    fn code(&mut self, corpus: &str, image: &str) -> &Code {
        let path = module_cache::corpora_dir(&self.store, &self.platform)
            .join(corpus)
            .join(image);
        self.code
            .entry((corpus.to_string(), image.to_string()))
            .or_insert_with(|| module_cache::image_code(&path))
    }

    /// What the store says of a source in `corpus`'s `image` at `at`.
    pub fn verify(&mut self, corpus: &str, image: &str, at: Option<u64>) -> Verdict {
        let Some(images) = self.images(corpus) else {
            let ids = module_cache::corpus_ids(&self.store, &self.platform);
            return Verdict::Refused {
                code: UNKNOWN_CORPUS,
                field: "corpus",
                why: format!(
                    "the store holds no corpus {corpus}: {}",
                    if ids.is_empty() {
                        "it holds none (atlas-cli store add-callers)".to_string()
                    } else {
                        format!("it holds {}", ids.join(", "))
                    }
                ),
            };
        };
        if !images.iter().any(|i| i == image) {
            let some: Vec<&str> = images.iter().take(5).map(String::as_str).collect();
            return Verdict::Refused {
                code: IMAGE_NOT_IN_CORPUS,
                field: "image",
                why: format!(
                    "{image} is no image of the corpus {corpus}: its images are {}{}",
                    some.join(", "),
                    if images.len() > some.len() {
                        format!(" and {} more", images.len() - some.len())
                    } else {
                        String::new()
                    }
                ),
            };
        }
        let Some(at) = at else {
            // An address that does not read is the file's own check's (`bad-source`).
            return Verdict::Holds;
        };
        match self.code(corpus, image) {
            Err(e) => Verdict::Unverified(format!("{image} of {corpus} does not read: {e}")),
            Ok(ranges) if ranges.iter().any(|(s, e)| *s <= at && at < *e) => Verdict::Holds,
            Ok(ranges) => Verdict::Refused {
                code: ADDRESS_NOT_IN_CODE,
                field: "at",
                why: format!(
                    "{at:#x} lies in no code of {image} of {corpus}: its code is {}",
                    ranges
                        .iter()
                        .map(|(s, e)| format!("{s:#x}..{e:#x}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            },
        }
    }

    /// A reading, after ATL-84's corpus and image checks, held to instruction starts too.
    pub fn reading(&mut self, corpus: &str, image: &str, source: &serde_json::Value) -> Verdict {
        self.reading_about(corpus, image, source, crate::reading::ReadingAbout::Code)
    }

    pub(crate) fn reading_about(
        &mut self,
        corpus: &str,
        image: &str,
        source: &serde_json::Value,
        about: crate::reading::ReadingAbout,
    ) -> Verdict {
        let verdict = self.verify(corpus, image, None);
        if verdict != Verdict::Holds {
            return verdict;
        }
        let path = module_cache::corpora_dir(&self.store, &self.platform)
            .join(corpus)
            .join(image);
        let read = self
            .instructions
            .entry((corpus.into(), image.into()))
            .or_insert_with(|| {
                let raw = std::fs::read(&path).map_err(|e| e.to_string())?;
                let elf = atlas_image::sce::unwrap_self(raw)?;
                let image = std::sync::Arc::new(atlas_image::image::Image::read(elf.clone())?);
                let evidence = crate::reading::Evidence::read(&elf, &image)?;
                Ok((image, evidence))
            });
        match read {
            Ok((image, evidence)) => {
                evidence.verify(image, &Default::default(), source, Ok(None), about)
            }
            Err(why) => Verdict::Unverified(why.clone()),
        }
    }
}
