// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The one cross-image signature exception: a function whose own code shows nothing of a choice,
//! and an import-bound caller. It is a measured thunk (ATL-107.47), or it passes the parameter on
//! unchanged to a system call (atl-107.92).

use super::*;
use std::path::Path;

#[cfg(test)]
thread_local! {
    pub(crate) static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static RESOLUTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The described function, its export and what names/ says of it.
pub(crate) struct Described<'a> {
    /// Its measurement, of the image that it is read in.
    pub(crate) owner: &'a Value,
    pub(crate) subject: Subject,
    pub(crate) nid: &'a str,
    pub(crate) params: Option<&'a [Value]>,
    /// The file that lists it, which says what the types of its parameters are.
    pub(crate) names: &'a serde_json::Map<String, Value>,
}

/// What a source of a signature choice is held to.
pub(crate) enum Caller {
    /// The caller's image, and the function that holds the cited instruction.
    Of(Arc<SourceMeasurement>, u64),
    /// No other image than the function's own, with why where one could be cited.
    Own(Option<String>),
    /// An image could not be read.
    Unread(String),
}

/// Why the function's own code leaves the choice to a caller, and so what of one is evidence.
enum Shown {
    /// Its code is one indirect jump: any instruction of a function that calls it.
    Thunk,
    /// It passes the parameter on: a call of it.
    PassedOn,
}

/// Return the caller's image and containing function only after proving both sides.
/// Failure grants no exception: callers retain the ordinary image-mismatch refusal.
pub(crate) fn signature_caller(
    code: &crate::code::Code,
    source: &Value,
    described: &Described,
    parts: Parts,
    root: Option<&Path>,
) -> Caller {
    let Described { owner, nid, .. } = *described;
    let Some(start) = described.subject.as_ref().ok().copied().flatten() else {
        return Caller::Own(None);
    };
    let Some(source_name) = foreign_image(source, owner["image"]["name"].as_str()) else {
        return Caller::Own(None);
    };
    let shown = code.reading_image(owner, |image, evidence| {
        let exported = image.exports().get(&start);
        if !exported.is_some_and(|nids| nids.iter().any(|n| n == nid)) {
            return Err(None);
        }
        if evidence.thunks.contains(&start) {
            return Ok(Shown::Thunk);
        }
        let Some(parameters) = parts.parameters() else {
            return Err(None);
        };
        let sizes = atlas_choices::names::structure_sizes(described.names, owner);
        for index in parameters {
            passed::register_of(described.params, index, &sizes)
                .ok_or_else(|| {
                    "it is in no integer register, or an earlier parameter is passed in a way \
                     that is not known"
                        .to_string()
                })
                .and_then(|register| passed::passes_on(image, &evidence.functions, start, register))
                .map_err(|why| {
                    Some(format!(
                        "the name and the type of a parameter may cite a call in another image \
                         only where the function passes the parameter on unchanged to a system \
                         call on every way through it, which is not so of parameter {index} \
                         (counted from 0): {why}"
                    ))
                })?;
        }
        Ok(Shown::PassedOn)
    });
    let shown = match shown {
        Ok(Ok(shown)) => shown,
        Ok(Err(why)) => return Caller::Own(why),
        Err(why) => return Caller::Unread(why),
    };
    let caller = match shown {
        Shown::Thunk => match code.source_measurement(owner, source_name, root) {
            Ok(caller) => caller,
            Err(_) => return Caller::Own(None),
        },
        // A system library calls it that nothing measures.
        Shown::PassedOn => match field::image_named(code, owner, source_name, root) {
            Ok(caller) => caller,
            Err(field::NoImage::NotThere(why)) => return Caller::Own(Some(why)),
            Err(field::NoImage::Unread(why)) => return Caller::Unread(why),
        },
    };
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
        return Caller::Own(None);
    }
    let (Some(address), Some(library)) = (
        source["at"].as_str().and_then(at),
        owner["library"].as_str(),
    ) else {
        return Caller::Own(None);
    };
    let function = code.reading_image(measured, |image, evidence| {
        evidence.listed(image, address).ok()??;
        let function = evidence.function_start(image, address)?;
        let calls = match shown {
            Shown::Thunk => evidence
                .import_callers
                .get(&(library.into(), nid.into()))?
                .contains(&function),
            Shown::PassedOn => evidence.import_sites.iter().any(|site| {
                let import = &image.imports()[site.import];
                site.at == address
                    && site.class != callsites::Class::Ref
                    && import.nid == nid
                    && import.library.as_deref() == Some(library)
            }),
        };
        calls.then_some(function)
    });
    match (function, shown) {
        (Ok(Some(function)), _) => Caller::Of(caller, function),
        (Ok(None), Shown::Thunk) => Caller::Own(None),
        (Ok(None), Shown::PassedOn) => Caller::Own(Some(format!(
            "the function passes the parameter on to a system call, so its name and its type may \
             cite a call of the function in another image, and {address:#x} of {source_name} is \
             no call of {nid} of {library}"
        ))),
        (Err(why), _) => Caller::Unread(why),
    }
}

/// The image that `source` is read in, where it is none of a corpus and not `own`.
pub(crate) fn foreign_image<'a>(source: &'a Value, own: Option<&str>) -> Option<&'a str> {
    let name = source_image(source).filter(|_| source.get("corpus").is_none())?;
    let canonical = crate::code::canonical_image;
    (Some(canonical(name)) != own.map(canonical)).then_some(name)
}
