//! The one cross-image signature exception: measured thunk code and an import-bound caller.

use super::*;
use std::path::Path;

/// Return the caller's measured image and containing function only after proving both sides.
/// Failure grants no exception: callers retain the ordinary image-mismatch refusal.
pub(crate) fn signature_caller(
    source: &Value,
    owner: &Value,
    described: &Subject,
    nid: &str,
    store: &Path,
    root: Option<&Path>,
) -> Option<(Value, u64)> {
    let start = described.as_ref().ok().copied().flatten()?;
    let source_name = source_image(source)?;
    if Some(crate::code::canonical_image(source_name))
        == owner["image"]["name"]
            .as_str()
            .map(crate::code::canonical_image)
    {
        return None;
    }
    if source.get("corpus").is_some() {
        return None;
    }
    let read = |measured: &Value| {
        let raw = atlas_measure::module_cache::find(store, None, measured).ok()?;
        atlas_image::sce::unwrap_self(raw).ok()
    };
    let own_elf = read(owner)?;
    let own = Image::read(own_elf.clone()).ok()?;
    let nids = own.exports().get(&start)?;
    if !nids.iter().any(|export| export == nid) {
        return None;
    }
    let instructions = own.decode(start, 2).ok()?;
    let [jump] = instructions.as_slice() else {
        return None;
    };
    if jump.mnemonic() != iced_x86::Mnemonic::Jmp
        || jump.flow_control() != iced_x86::FlowControl::IndirectBranch
    {
        return None;
    }
    // A terminating first instruction is insufficient if the measured function has more code.
    let parsed = callsites::Image::parse(&own_elf).ok()?;
    if parsed
        .functions()
        .iter()
        .any(|&(s, e)| s == start && e != jump.next_ip())
    {
        return None;
    }
    let caller = super::source_measurement(owner, source_name, root).ok()?;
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
    let elf = read(measured)?;
    let image = Image::read(elf.clone()).ok()?;
    let evidence = Evidence::read(&elf, &image).ok()?;
    let address = source["at"].as_str().and_then(at)?;
    let naming = Naming::default();
    // Alignment and ownership come from established function boundaries, not the claimed address.
    evidence.lines(&image, &naming, address).ok()??;
    let function = evidence.function_start(&image, &naming, address)?;
    let parsed = callsites::Image::parse(&elf).ok()?;
    let wanted = parsed
        .imports
        .iter()
        .enumerate()
        .filter_map(|(i, import)| {
            (import.nid == nid && import.library.as_deref() == owner["library"].as_str())
                .then_some(i)
        })
        .collect();
    parsed
        .sites(&wanted)
        .iter()
        .any(|site| {
            site.class != callsites::Class::Ref
                && evidence.function_start(&image, &naming, site.at) == Some(function)
        })
        .then(|| (measured.clone(), function))
}
