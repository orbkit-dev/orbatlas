//! The one cross-image signature exception: measured thunk code and an import-bound caller.

use super::*;
use std::path::Path;

#[cfg(test)]
thread_local! {
    pub(crate) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static RESOLUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Return the caller's measured image and containing function only after proving both sides.
/// Failure grants no exception: callers retain the ordinary image-mismatch refusal.
pub(crate) fn signature_caller(
    code: &crate::code::Code,
    source: &Value,
    owner: &Value,
    described: &Subject,
    nid: &str,
    root: Option<&Path>,
) -> Option<(std::sync::Arc<Value>, u64)> {
    let start = described.as_ref().ok().copied().flatten()?;
    let source_name = source_image(source)?;
    if Some(crate::code::canonical_image(source_name))
        == owner["image"]["name"]
            .as_str()
            .map(crate::code::canonical_image)
        || source.get("corpus").is_some()
    {
        return None;
    }
    let thunk = code
        .reading_image(owner, |image, evidence| {
            evidence.thunks.contains(&start)
                && image
                    .exports()
                    .get(&start)
                    .is_some_and(|nids| nids.iter().any(|n| n == nid))
        })
        .ok()?;
    if !thunk {
        return None;
    }
    let caller = code.source_measurement(owner, source_name, root).ok()?;
    let measured = caller.selected.as_ref();
    let platform = |m: &Value| {
        m["image"]["platform"]
            .as_str()
            .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
            .to_string()
    };
    if platform(measured) != platform(owner)
        || measured["image"]["firmware"] != owner["image"]["firmware"]
    {
        return None;
    }
    let address = source["at"].as_str().and_then(at)?;
    let library = owner["library"].as_str()?;
    let function = code
        .reading_image(measured, |image, evidence| {
            let naming = Naming::default();
            evidence.lines(image, &naming, address).ok()??;
            let function = evidence.function_start(image, &naming, address)?;
            evidence
                .import_callers
                .get(&(library.into(), nid.into()))?
                .contains(&function)
                .then_some(function)
        })
        .ok()??;
    Some((std::sync::Arc::clone(&caller.selected), function))
}
