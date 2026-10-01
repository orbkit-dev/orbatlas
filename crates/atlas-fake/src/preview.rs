//! ATL-17's answers: each library's headers, each page of the site and each function's address in
//! it, as generated from the recording's names.

use atlas_api::{FunctionId, HeaderPreview, PreviewFile, Refusal};
use serde::{Deserialize, Serialize};

use crate::Recording;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Previews {
    pub headers: Vec<(String, Result<HeaderPreview, Refusal>)>,
    pub pages: Vec<(String, Result<PreviewFile, Refusal>)>,
    pub urls: Vec<(FunctionId, Result<String, Refusal>)>,
}

/// What is not recorded for `name`: a refusal, never a guess.
pub(crate) fn unrecorded<T>(what: &str, name: &str) -> Result<T, Refusal> {
    Err(Refusal::NotFound {
        why: format!("no {what} {name} is recorded"),
    })
}

impl Previews {
    pub fn header(&self, library: &str) -> Result<HeaderPreview, Refusal> {
        self.headers
            .iter()
            .find(|(l, _)| l == library)
            .map_or_else(|| unrecorded("header of", library), |(_, h)| h.clone())
    }

    pub fn page(&self, path: &str) -> Result<PreviewFile, Refusal> {
        self.pages
            .iter()
            .find(|(p, _)| p == path)
            .map_or_else(|| unrecorded("page", path), |(_, f)| f.clone())
    }

    pub fn url(&self, function: &FunctionId) -> Result<String, Refusal> {
        self.urls.iter().find(|(f, _)| f == function).map_or_else(
            || unrecorded("address of", &function.function),
            |(_, u)| u.clone(),
        )
    }

    /// Each function recorded whole and measured without an address, each address without its
    /// page, and each of their libraries without its headers.
    pub fn gaps(r: &Recording, gaps: &mut Vec<String>) {
        let p = &r.previews;
        for c in &r.c {
            if c.banner.is_some() || c.function.function.starts_with("fn_") {
                continue;
            }
            match p.urls.iter().find(|(f, _)| *f == c.function) {
                None => gaps.push(format!("no preview address of {}", c.name)),
                Some((_, Ok(url))) if !p.pages.iter().any(|(u, _)| u == url) => {
                    gaps.push(format!("no preview page {url}"))
                }
                _ => {}
            }
            if !p.headers.iter().any(|(l, _)| *l == c.function.library) {
                gaps.push(format!("no headers of {}", c.function.library));
            }
        }
    }
}
