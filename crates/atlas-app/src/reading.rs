// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Evidence held to the image by the listing's decoder and formatter. The workbench and
//! `check` share this rule, including readings in caller corpora.

use std::collections::BTreeSet;
use std::sync::Arc;

use atlas_decomp::listing::{Decoded, Line, Naming};
use atlas_decomp::tables::Tables;
use atlas_image::{callsites, image::Image};
use atlas_measure::RelocKind;
use serde_json::Value;

use crate::corpus_source::Verdict;

pub(crate) mod caller;
pub(crate) mod field;
mod follow;
pub(crate) mod number;
mod passed;
mod ways;
pub(crate) use caller::{signature_caller, Caller, Described};

/// The image binding used by the evidence gate. A FreeBSD `at` is a file/line,
/// not an image address; the source schema is the single list of image-bearing kinds.
/// Even an incomplete image source remains image-bound and cannot cross platforms.
pub(crate) fn source_image(source: &Value) -> Option<&str> {
    let kind = source["kind"].as_str()?;
    atlas_choices::names::SOURCE_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .filter(|(_, fields)| fields.contains(&"image"))
        .map(|_| source["image"].as_str().unwrap_or(""))
}

/// Validate persisted evidence in its entry's image before attempting any binary lookup.
/// Missing binaries may leave evidence unverified; a contradictory image binding never does.
/// Editors use this binding through Code; persisted documents resolve their version scopes first.
pub(crate) fn persisted_source(
    source: &Value,
    image: Option<&str>,
    verify: impl FnOnce() -> Verdict,
) -> Verdict {
    if let Some(image) = image {
        if source_image(source).map(crate::code::canonical_image)
            != Some(crate::code::canonical_image(image))
        {
            return mismatch(source, image, None);
        }
    }
    verify()
}

/// The refusal of a source read in an image that is not the entry's, with `why` no caller there is
/// evidence either.
pub(crate) fn mismatch(source: &Value, image: &str, why: Option<&str>) -> Verdict {
    let why = why.map(|why| format!("; {why}")).unwrap_or_default();
    refused(
        "reading-image-mismatch",
        "image",
        format!(
            "the image {:?} is not the entry's image {image:?}{why}",
            source["image"].as_str().unwrap_or("?")
        ),
    )
}

/// No function for a set or global; an error when a described function cannot be located.
pub(crate) type Subject = Result<Option<u64>, String>;

/// A persisted source belongs to its entry's function, if any, never to the viewer's function.
/// Shared by the ordinary check and the submission gate.
pub(crate) fn subject(function: Option<&str>, measured: &Value) -> Subject {
    let address = function.and_then(|f| {
        at(f).or_else(|| {
            crate::code::resolve_identity(
                measured,
                measured,
                false,
                crate::code::IdentityTarget::Function(&atlas_shared::nid(f)),
                None,
            )
            .ok()
            .and_then(|identity| identity.start)
        })
    });
    match (function, address) {
        (Some(function), None) => Err(format!(
            "no measured address identifies the described function {function}"
        )),
        (_, address) => Ok(address),
    }
}

/// The subject the source backs. Data may be read at its bytes or at an instruction
/// accessing it; code must always be read at an instruction (owner, 2026-12-04).
#[derive(Clone, Copy)]
pub(crate) enum ReadingAbout {
    Code,
    /// A public return, arity, variadic or parameter choice, selected by its entry rather than its
    /// source.
    Signature(Parts),
    Data,
    /// Data that the described function or a direct callee of it refers to, quoted as what lies
    /// there: what a submission may cite for a constant's value. `check` holds it as [`Self::Data`].
    DataReferredTo,
}

/// The parts of a signature that one source backs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Parts {
    /// The parameters whose name or type it backs, a bit each by their place in the list.
    parameters: u64,
    /// It backs a return, an arity or the variadic mark too.
    others: bool,
}

impl Parts {
    /// The parameters, where the source backs nothing else.
    fn parameters(self) -> Option<impl Iterator<Item = usize>> {
        (!self.others).then(|| (0..64).filter(move |n| self.parameters >> n & 1 == 1))
    }
}

/// The editor and persisted-entry classifier share the same signature vocabulary.
pub(crate) fn signature_about<'a>(
    parts: impl IntoIterator<Item = (crate::Sourced, &'a str)>,
) -> ReadingAbout {
    let mut about = Parts::default();
    for (what, part) in parts {
        match (what, part) {
            (crate::Sourced::Function, "returns" | "variadic")
            | (crate::Sourced::Arity, "arity") => about.others = true,
            (crate::Sourced::Param(index @ 0..64), "name" | "type") => {
                about.parameters |= 1 << index
            }
            _ => return ReadingAbout::Code,
        }
    }
    if about == Parts::default() {
        ReadingAbout::Code
    } else {
        ReadingAbout::Signature(about)
    }
}

/// The same classification for editors, persisted choices and `check`.
pub(crate) fn entry_subject<'a>(
    section: &str,
    entry: &'a Value,
) -> (Option<&'a str>, ReadingAbout) {
    if section == "bindings" {
        if let Some(target) = entry
            .as_object()
            .and_then(|e| atlas_choices::constant_sets::target_of(e).ok())
        {
            let (_, about) = binding_subject(&target);
            return (entry["function"].as_str(), about);
        }
    }
    let about = match section {
        "globals" | "structures" | "objects" | "constants" => ReadingAbout::Data,
        "reading_open"
            if entry["item"]
                .as_str()
                .is_some_and(|s| s.starts_with("global:")) =>
        {
            ReadingAbout::Data
        }
        _ => ReadingAbout::Code,
    };
    let function = entry["function"].as_str().or_else(|| {
        (section == "functions")
            .then(|| entry["address"].as_str())
            .flatten()
    });
    (function, about)
}

pub(crate) struct Evidence {
    pub(crate) functions: Vec<(u64, u64)>,
    pub(crate) calls: Vec<callsites::Direct>,
    pub(crate) import_sites: Vec<callsites::Site>,
    thunks: BTreeSet<u64>,
    import_callers: std::collections::BTreeMap<(String, String), BTreeSet<u64>>,
    /// The image's jump tables, whose bytes are no instruction (atl-107.86).
    pub(crate) tables: Arc<Tables>,
    /// Each word that a loader fills, with the address that it puts there; `None` where that is
    /// not the image's own, or not known.
    relocated: std::collections::BTreeMap<u64, Option<u64>>,
}

/// The conditional jumps that leave a function for the start of another, or for an import's PLT
/// entry: tail calls on a condition. The call-site scan reports unconditional ones alone, and what
/// is measured rests on it, so these are read beside it, from the same linear decode. A jump
/// inside its function, back to its start included, or into the middle of another is a branch.
fn conditional_tails(
    image: &Image,
    functions: &[(u64, u64)],
    starts: &BTreeSet<u64>,
) -> (Vec<callsites::Site>, Vec<callsites::Direct>) {
    use iced_x86::{Decoder, DecoderOptions, FlowControl, Instruction};
    let slots: std::collections::BTreeMap<_, _> = image
        .imports()
        .iter()
        .enumerate()
        .map(|(i, import)| ((&import.nid, &import.library), i))
        .collect();
    let (mut to_imports, mut to_starts) = (Vec::new(), Vec::new());
    let mut insn = Instruction::default();
    for segment in image.module().segments.iter().filter(|s| s.executable) {
        let mut decoder = Decoder::with_ip(64, &segment.data, segment.vaddr, DecoderOptions::NONE);
        while decoder.can_decode() {
            decoder.decode_out(&mut insn);
            if insn.flow_control() != FlowControl::ConditionalBranch {
                continue;
            }
            let (at, target) = (insn.ip(), insn.near_branch_target());
            let import = image
                .plt()
                .get(&target)
                .and_then(|(nid, library)| slots.get(&(nid, library)));
            if import.is_none() && !starts.contains(&target) {
                continue;
            }
            let function = functions
                .partition_point(|f| f.0 <= at)
                .checked_sub(1)
                .map(|i| functions[i])
                .filter(|f| at < f.1);
            // Without unwind bounds a site belongs to the nearest start before it.
            let inside = match function {
                Some((start, end)) => (start..end).contains(&target),
                None => starts.range(..=at).next_back() == Some(&target),
            };
            if inside {
                continue;
            }
            let class = callsites::Class::Tail;
            match import {
                Some(&import) => to_imports.push(callsites::Site {
                    at,
                    class,
                    import,
                    function,
                }),
                None => to_starts.push(callsites::Direct {
                    at,
                    class,
                    target,
                    function,
                }),
            }
        }
    }
    (to_imports, to_starts)
}

impl Evidence {
    pub(crate) fn read(elf: &[u8], image: &Arc<Image>) -> Result<Self, String> {
        let parsed = callsites::Image::parse(elf)?;
        let functions = parsed.functions();
        let starts = functions
            .iter()
            .map(|f| f.0)
            .chain(image.exports().keys().copied())
            .collect();
        #[cfg(test)]
        caller::SCANS.with(|count| count.set(count.get() + 1));
        let (mut import_sites, mut calls) =
            parsed.sites_and_direct(&(0..parsed.imports.len()).collect(), &starts);
        let (to_imports, to_starts) = conditional_tails(image, &functions, &starts);
        import_sites.extend(to_imports);
        import_sites.sort_by_key(|s| (s.at, s.import));
        calls.extend(to_starts);
        calls.sort_by_key(|c| (c.at, c.target));
        let thunks = image
            .exports()
            .keys()
            .copied()
            .filter(|&start| {
                let first = functions.partition_point(|&(s, _)| s < start);
                let mut extents = functions[first..].iter().take_while(|&&(s, _)| s == start);
                let Some(&(_, end)) = extents.next() else {
                    return false;
                };
                if extents.any(|&(_, other_end)| other_end != end) {
                    return false;
                }
                // One x86 instruction is at most 15 bytes. Borrow only that proven extent:
                // Image::decode copies the rest of the segment, which is costly per export.
                let Some(size) = end.checked_sub(start).filter(|&size| size <= 15) else {
                    return false;
                };
                let Ok(segment) = image.module().segment_at(start) else {
                    return false;
                };
                let Ok(offset) = usize::try_from(start - segment.vaddr) else {
                    return false;
                };
                let Some(bytes) = segment
                    .data
                    .get(offset..)
                    .and_then(|bytes| bytes.get(..size as usize))
                else {
                    return false;
                };
                let mut decoder =
                    iced_x86::Decoder::with_ip(64, bytes, start, iced_x86::DecoderOptions::NONE);
                let jump = decoder.decode();
                let slot = if jump.is_ip_rel_memory_operand() {
                    Some(jump.ip_rel_memory_address())
                } else if jump.memory_base() == iced_x86::Register::None
                    && jump.memory_index() == iced_x86::Register::None
                {
                    Some(jump.memory_displacement64())
                } else {
                    None
                };
                jump.mnemonic() == iced_x86::Mnemonic::Jmp
                && jump.flow_control() == iced_x86::FlowControl::IndirectBranch
                && jump.op0_kind() == iced_x86::OpKind::Memory
                && slot.is_some_and(|slot| image.got().contains_key(&slot))
                // A terminating instruction proves no extent. Missing bounds refuse too.
                && end == jump.next_ip()
            })
            .collect();
        let own = |kind| match kind {
            RelocKind::Relative { addend } => Some(addend as u64),
            _ => None,
        };
        let words = image.module().relocations.iter();
        let mut evidence = Self {
            relocated: words.map(|r| (r.offset, own(r.kind))).collect(),
            tables: Arc::new(Tables::new(Arc::clone(image), &functions)),
            functions,
            calls,
            import_sites,
            thunks,
            import_callers: Default::default(),
        };
        for site in &evidence.import_sites {
            if site.class == callsites::Class::Ref {
                continue;
            }
            let import = &image.imports()[site.import];
            if let (Some(library), Some(function)) = (
                &import.library,
                site.function
                    .map(|(start, _)| start)
                    .or_else(|| evidence.function_start(image, site.at)),
            ) {
                evidence
                    .import_callers
                    .entry((library.clone(), import.nid.clone()))
                    .or_default()
                    .insert(function);
            }
        }
        Ok(evidence)
    }

    pub(crate) fn sites_to(&self, start: u64) -> impl Iterator<Item = &callsites::Direct> {
        self.calls.iter().filter(move |site| site.target == start)
    }

    /// Ownership is independent of the alignment anchor used for an unowned range.
    fn function_start(&self, image: &Image, address: u64) -> Option<u64> {
        if let Some(&(start, _)) = self
            .functions
            .iter()
            .rev()
            .find(|&&(s, e)| s <= address && address < e)
        {
            return Some(start);
        }
        for (&start, nids) in image.exports().range(..=address).rev() {
            if Decoded::export(image, &nids[0]).is_ok_and(|code| code.starts(address)) {
                return Some(start);
            }
        }
        None
    }

    /// The listing the instruction at `address` is read in, by the image alone; `None` where no
    /// listing has an instruction that starts there, as none has in a jump table that is read.
    pub(crate) fn listed(&self, image: &Image, address: u64) -> Result<Option<Decoded>, String> {
        let bounds = self
            .functions
            .iter()
            .rev()
            .find(|&&(start, end)| start <= address && address < end)
            .copied();
        if let Some((start, end)) = bounds {
            if let Ok(code) = Decoded::code(&self.tables, start, end, None) {
                if code.starts(address) {
                    return Ok(Some(code));
                }
            }
        }
        // Images without unwind bounds still have the listing of each export. Decode from
        // its established start, never from the address supplied by the reading.
        if bounds.is_none() {
            for (_, nids) in image.exports().range(..=address).rev() {
                if let Ok(code) = Decoded::export(image, &nids[0]) {
                    if code.starts(address) {
                        return Ok(Some(code));
                    }
                }
            }
        }
        // A shared tail stub may belong to no unwind range or export. Decode from an
        // established boundary, never from the proposed address, using the listing's path.
        let segment = image
            .module()
            .segment_at(address)
            .map_err(|e| e.to_string())?;
        if !segment.executable {
            return Ok(None);
        }
        let mut anchor = bounds.map(|f| f.0).unwrap_or_else(|| {
            self.functions
                .iter()
                .map(|f| f.1)
                .chain(image.exports().keys().copied())
                .filter(|&at| segment.vaddr <= at && at <= address)
                .max()
                .unwrap_or(segment.vaddr)
        });
        let end = bounds.map(|f| f.1).unwrap_or_else(|| {
            self.functions
                .iter()
                .map(|f| f.0)
                .chain(image.exports().keys().copied())
                .filter(|&at| at > address)
                .min()
                .unwrap_or(segment.vaddr.saturating_add(segment.memsz))
                .min(segment.vaddr.saturating_add(segment.memsz))
        });
        loop {
            let code = Decoded::code(&self.tables, anchor, end, Some(513))?;
            if code.starts(address) {
                return Ok(Some(code));
            }
            let Some((_, next)) = code.bounds() else {
                break;
            };
            if next <= anchor || next > address {
                break;
            }
            anchor = next;
        }
        Ok(None)
    }

    /// Whether the code listed at `own` calls or jumps to the function at `start` (ATL-107.66).
    fn calls_directly(&self, image: &Image, own: u64, start: u64) -> bool {
        self.listed(image, own)
            .ok()
            .flatten()
            .is_some_and(|code| self.callees(image, own, &code).contains(&start))
    }

    /// What `code`, the listing at `own`, calls or jumps to from the function at `own`.
    fn callees(&self, image: &Image, own: u64, code: &Decoded) -> BTreeSet<u64> {
        let Some((first, last)) = code.bounds() else {
            return BTreeSet::new();
        };
        // The sites are sorted by where they are.
        let from = self.calls.partition_point(|c| c.at < first);
        self.calls[from..]
            .iter()
            .take_while(|c| c.at <= last)
            .filter(|c| {
                c.class != callsites::Class::Ref
                    && code.starts(c.at)
                    && c.function.map(|f| f.0).or_else(|| {
                        // Without unwind bounds a site belongs to the nearest start before it.
                        let listed = self.functions.iter().map(|f| f.0).filter(|&s| s <= c.at);
                        let exports = image.exports().range(..=c.at).next_back();
                        listed.max().max(exports.map(|(&s, _)| s))
                    }) == Some(own)
            })
            .map(|c| c.target)
            .collect()
    }

    /// Whether `source` quotes the data at `address`, and the function at `described` or one it
    /// calls directly refers to that address. What the code cannot say is refused.
    fn referred_to(
        &self,
        image: &Image,
        source: &Value,
        described: Subject,
        address: u64,
    ) -> Verdict {
        let own = match described {
            Ok(Some(own)) => own,
            Ok(None) => {
                return refused(
                    "reading-outside-function",
                    "at",
                    format!("{address:#x} is data, and no function that refers to it is given"),
                )
            }
            Err(why) => return refused("reading-outside-function", "at", why),
        };
        let listed = |start| self.listed(image, start).ok().flatten();
        let refers = listed(own).is_some_and(|code| {
            code.refers_to(address)
                || self
                    .callees(image, own, &code)
                    .into_iter()
                    .filter_map(listed)
                    .any(|callee| callee.refers_to(address))
        });
        if !refers {
            return refused(
                "reading-outside-function",
                "at",
                format!(
                    "{address:#x} is data that no instruction of function {own:#x} or of its \
                     direct callees refers to"
                ),
            );
        }
        let quoted = source["insn"].as_str().unwrap_or("").trim();
        if !lies_at(image, address, quoted) {
            return refused(
                "reading-instruction-mismatch",
                "insn",
                format!(
                    "{address:#x} is data, and {quoted:?} is not what the image has there: quote \
                     its bytes from that address on (`01 00 00 00`)"
                ),
            );
        }
        Verdict::Holds
    }

    pub(crate) fn verify(
        &self,
        image: &Image,
        naming: &Naming,
        source: &Value,
        described: Subject,
        about: ReadingAbout,
    ) -> Verdict {
        let Some(address) = source["at"].as_str().and_then(at) else {
            return refused(
                "address-not-instruction",
                "at",
                "the address cannot be represented as an image address (u64)".into(),
            );
        };
        match image.module().segment_at(address) {
            Ok(segment) if segment.executable => {}
            Ok(_) if matches!(about, ReadingAbout::Data) => return Verdict::Holds,
            Ok(_) if matches!(about, ReadingAbout::DataReferredTo) => {
                return self.referred_to(image, source, described, address)
            }
            Ok(_) => {
                return refused(
                    "address-not-instruction",
                    "at",
                    format!("{address:#x} lies outside executable code"),
                )
            }
            Err(_) => {
                return refused(
                    match about {
                        ReadingAbout::Code | ReadingAbout::Signature(_) => {
                            "address-not-instruction"
                        }
                        ReadingAbout::Data | ReadingAbout::DataReferredTo => "address-not-mapped",
                    },
                    "at",
                    format!("{address:#x} lies outside every mapped segment"),
                )
            }
        }
        let found = match self.listed(image, address) {
            Ok(found) => found,
            Err(why) => return refused("address-not-instruction", "at", why),
        };
        let Some(code) = found else {
            return refused(
                "address-not-instruction",
                "at",
                format!("{address:#x} starts no instruction in the image's listing"),
            );
        };
        if source["kind"] == "model-reading" {
            let described = match described {
                Ok(address) => address,
                Err(why) => return refused("reading-outside-function", "at", why),
            };
            // Only code outside every measured function and export listing gains the
            // shared-tail exception. Owned instructions retain the original model scope.
            if let (Some(own), Some(start)) = (described, self.function_start(image, address)) {
                if start != own && !self.calls_directly(image, own, start) {
                    return refused(
                        "reading-outside-function",
                        "at",
                        format!("{address:#x} is outside function {own:#x} and its direct callees"),
                    );
                }
            }
            let listed = |code: &Decoded, naming: &Naming| {
                let text = code.text(image, naming, address)?;
                Some(normalize_instruction(&text))
            };
            let printed = listed(&code, naming).expect("the listing has the instruction");
            let quoted = source["insn"].as_str().map(normalize_instruction);
            let holds = quoted.is_some_and(|q| {
                if q == printed {
                    return true;
                }
                // Bounded ranges use stable target spellings rather than window-local labels.
                // Alignment was established above; this formats that same verified instruction.
                let end = image
                    .module()
                    .segment_at(address)
                    .map(|s| s.vaddr.saturating_add(s.memsz))
                    .unwrap_or(address);
                let alone = Decoded::range_prefix(image, address, end, 1).ok();
                // As a listing with no name and no label prints it: `fn_<address>`, a NID, or the
                // NIDs of one address. A reading quoted before its symbol had a name holds after it
                // (atl-107.85), and the image alone says which address that is.
                let bare = Naming {
                    image: Default::default(),
                    syscalls: naming.syscalls,
                    args: Vec::new(),
                    errno: naming.errno,
                    tables: None,
                };
                std::iter::once(&code).chain(&alone).any(|code| {
                    listed(code, naming).is_some_and(|p| same_instruction(&q, &p))
                        || listed(code, &bare).is_some_and(|p| p == q)
                })
            });
            if !holds {
                return refused(
                    "reading-instruction-mismatch",
                    "insn",
                    format!("{address:#x}: the listing prints {printed:?}"),
                );
            }
        }
        Verdict::Holds
    }
}

/// Whether the image's file has at `address` the bytes that `quoted` says, as pairs of
/// hexadecimal digits.
fn lies_at(image: &Image, address: u64, quoted: &str) -> bool {
    let data = image.module().segment_at(address).ok().and_then(|segment| {
        let offset = usize::try_from(address - segment.vaddr).ok()?;
        segment.data.get(offset..)
    });
    let Some(data) = data else {
        return false;
    };
    let bytes: Option<Vec<u8>> = quoted
        .split_whitespace()
        .map(|pair| {
            let digits = pair.len() == 2 && pair.bytes().all(|b| b.is_ascii_hexdigit());
            digits.then(|| u8::from_str_radix(pair, 16).ok()).flatten()
        })
        .collect();
    bytes.is_some_and(|bytes| !bytes.is_empty() && data.starts_with(&bytes))
}

fn refused(code: &'static str, field: &'static str, why: String) -> Verdict {
    Verdict::Refused { code, field, why }
}

pub(crate) fn at(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

/// Exactly the formatter's mnemonic and operands, excluding only the address prefix and notes.
pub fn instruction(line: &Line) -> String {
    instruction_text(
        line.address,
        line.note_at,
        line.spans.iter().map(|s| s.text.as_str()),
    )
}

/// One whitespace renderer for both quoted evidence and listing instructions.
/// Operand spelling and punctuation remain significant.
pub fn normalize_instruction(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether `quoted` is the instruction the listing prints, both normalised. A symbol quoted by its
/// NID holds where the listing prints a name that hashes to it, one of an address's two NIDs too: a
/// list of known names that comes later (atl-107.78) refuses no saved reading. A quoted name or
/// label the listing does not have stays refused, because it rests on a name that is not there.
fn same_instruction(quoted: &str, printed: &str) -> bool {
    let (q, p) = (quoted.split(' '), printed.split(' '));
    q.clone().count() == p.clone().count()
        && q.zip(p).all(|(q, p)| q == p || q == atlas_shared::nid(p))
}

/// The listing's exact instruction text, shared by evidence verification and API consumers.
/// API tokens preserve the decoder's spans one for one, including the leading address span
/// and the index where notes begin. No whitespace is trimmed or normalised.
pub fn instruction_text<'a>(
    address: Option<u64>,
    note_at: Option<usize>,
    spans: impl Iterator<Item = &'a str>,
) -> String {
    spans
        .take(note_at.unwrap_or(usize::MAX))
        .skip(usize::from(address.is_some()))
        .collect()
}

use atlas_choices::entries::SourceEntryKind as EntryKind;

/// One source in names/ or annotations/, with its enclosing function where there is one.
#[derive(Clone)]
pub(crate) struct Cited<'a> {
    pub place: String,
    pub function: Option<String>,
    pub source: &'a Value,
    pub about: ReadingAbout,
    pub entry: (&'a str, &'a Value),
    kind: EntryKind,
}

/// A binding backs its target: a field is data; a parameter or return describes its function.
pub(crate) fn binding_subject(
    target: &atlas_choices::constant_sets::Target,
) -> (Option<&str>, ReadingAbout) {
    use atlas_choices::constant_sets::Target;
    match target {
        Target::Param { function, .. }
        | Target::Returns { function }
        | Target::LibcParam { function, .. } => (Some(function), ReadingAbout::Code),
        Target::Field { .. } => (None, ReadingAbout::Data),
        Target::Type(_) => (None, ReadingAbout::Code),
    }
}

/// The index that `place` ends with, `functions.f.params[2]`.
fn place_in_list(place: &str) -> usize {
    let index = place.strip_suffix(']').and_then(|p| p.rsplit_once('['));
    index
        .and_then(|(_, n)| n.parse().ok())
        .unwrap_or(usize::MAX)
}

pub(crate) fn cited(doc: &serde_json::Map<String, Value>) -> Vec<Cited<'_>> {
    fn walk<'a>(
        value: &'a Value,
        place: &str,
        function: Option<&str>,
        about: ReadingAbout,
        entry: (&'a str, &'a Value),
        kind: EntryKind,
        out: &mut Vec<Cited<'a>>,
    ) {
        match value {
            Value::Object(map) => {
                let function = map.get("function").and_then(Value::as_str).or(function);
                for (key, value) in map {
                    if key == "sources" {
                        for (i, source) in value.as_array().into_iter().flatten().enumerate() {
                            out.push(Cited {
                                place: format!("{place}.sources[{i}]"),
                                function: function.map(str::to_string),
                                source,
                                about: match kind {
                                    EntryKind::Function
                                    | EntryKind::Parameter
                                    | EntryKind::Arity => {
                                        let what = match kind {
                                            EntryKind::Parameter => {
                                                crate::Sourced::Param(place_in_list(place))
                                            }
                                            EntryKind::Arity => crate::Sourced::Arity,
                                            _ => crate::Sourced::Function,
                                        };
                                        let parts = source["for"].as_array();
                                        let parts = parts.into_iter().flatten();
                                        signature_about(
                                            parts.filter_map(Value::as_str).map(|p| (what, p)),
                                        )
                                    }
                                    _ => about,
                                },
                                entry,
                                kind,
                            });
                        }
                    } else {
                        walk(
                            value,
                            &format!("{place}.{key}"),
                            function,
                            about,
                            entry,
                            kind.child(key),
                            out,
                        );
                    }
                }
            }
            Value::Array(values) => {
                for (i, value) in values.iter().enumerate() {
                    let function = value["function"].as_str().or(function);
                    let (subject, about) = if place.contains(['.', '[']) {
                        (None, about)
                    } else {
                        entry_subject(place, value)
                    };
                    let function = subject.or(function);
                    let identity = function.or_else(|| value["address"].as_str());
                    let here = match place {
                        "functions" => identity.map(|s| format!("{place}.{s}")),
                        "structures" => value["structure"].as_str().map(|s| format!("{place}.{s}")),
                        _ => None,
                    }
                    .unwrap_or_else(|| format!("{place}[{i}]"));
                    // Annotations key an internal function by address and a local by function.
                    let function = function.or_else(|| {
                        (place == "functions")
                            .then(|| value["address"].as_str())
                            .flatten()
                    });
                    let entry = if place == entry.0 {
                        (entry.0, value)
                    } else {
                        entry
                    };
                    walk(value, &here, function, about, entry, kind, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    let annotations = doc
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|s| atlas_format::schema::accepts(s, atlas_choices::annotations::SCHEMA));
    for (key, value) in doc {
        let Some(kind) = EntryKind::section(key, annotations) else {
            continue;
        };
        let (_, about) = entry_subject(key, &Value::Null);
        walk(value, key, None, about, (key, value), kind, &mut out);
    }
    out
}

/// A diagnostic retains the exact entry and source, even when variants share a display path.
pub(crate) struct SourceFault<'a> {
    pub fault: atlas_choices::names::Fault,
    pub cited: Cited<'a>,
}

enum EntryImages<'a> {
    Bound(Vec<&'a str>),
    Observed,
}

/// The measured images available for an API fact; this list does not confer ownership.
pub(crate) fn measured_images(complete: &Value) -> impl Iterator<Item = &str> {
    std::iter::once(crate::code::record_image(complete, &Value::Null)).chain(
        complete["other_images"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, _)| name.as_str()),
    )
}

/// Resolve owners from each entry kind. Only API facts observed at call sites may use
/// arbitrary measured images; no missing function, object or layout acquires the base image.
fn entry_images<'a>(
    cited: &Cited<'_>,
    doc: &'a serde_json::Map<String, Value>,
    complete: &'a Value,
    store: Option<&std::path::Path>,
) -> EntryImages<'a> {
    let default = crate::code::measurement_image(complete);
    let image_of = |record| {
        let owner = crate::code::measurement_owner(record, default);
        if owner == crate::code::record_image(complete, &Value::Null) {
            complete["image"]["name"].as_str().unwrap_or(owner)
        } else {
            complete["other_images"][owner]["name"]
                .as_str()
                .unwrap_or(owner)
        }
    };
    let function = || {
        cited
            .function
            .as_ref()
            .and_then(|f| complete["functions"].get(atlas_shared::nid(f)))
            .map(image_of)
            .into_iter()
            .collect()
    };
    let layout = |entry| {
        atlas_choices::names::bound_keys(entry)
            .into_iter()
            .filter_map(|key| complete["structures"].get(key))
            .map(image_of)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    };
    let annotation = || {
        doc.get("image")
            .and_then(|image| image["path"].as_str())
            .and_then(|path| std::path::Path::new(path).file_name())
            .and_then(|name| name.to_str())
            .into_iter()
            .collect()
    };
    EntryImages::Bound(match cited.kind {
        EntryKind::Function => function(),
        EntryKind::Parameter => function(),
        EntryKind::Arity => function(),
        EntryKind::Error => function(),
        EntryKind::Object => {
            let nid = cited.entry.1["nid"].as_str().unwrap_or("");
            let library = cited.entry.1["library"].as_str();
            let mut owners = BTreeSet::new();
            if library.is_none() {
                if let Some(record) = complete["objects"].get(nid) {
                    owners.insert(image_of(record));
                }
            }
            // Older measurements have no alternate object records or import records. The
            // entry's NID/library still identifies it in the measured binaries' SCE tables.
            if let Some(store) = store {
                for name in measured_images(complete) {
                    let Ok(measured) = crate::code::measured_image(complete, name) else {
                        continue;
                    };
                    let Ok(raw) = atlas_measure::module_cache::find(store, None, &measured) else {
                        continue;
                    };
                    let Ok(elf) = atlas_image::sce::unwrap_self(raw) else {
                        continue;
                    };
                    let Ok(image) = Image::read(elf.clone()) else {
                        continue;
                    };
                    let found = match library {
                        None => atlas_decomp::objects::exported(&elf, &image)
                            .iter()
                            .any(|o| o.nids.iter().any(|n| n == nid)),
                        Some(library) => image.imports().iter().any(|i| {
                            i.nid == nid
                                && i.library.as_deref() == Some(library)
                                && !i.data.is_empty()
                                && i.slots.is_empty()
                        }),
                    };
                    if found {
                        owners.insert(name);
                    }
                }
            }
            owners.into_iter().collect()
        }
        EntryKind::Structure => layout(cited.entry.1),
        EntryKind::Field => layout(cited.entry.1),
        EntryKind::ConstantSet => return EntryImages::Observed,
        EntryKind::ConstantValue => return EntryImages::Observed,
        EntryKind::Binding => {
            use atlas_choices::constant_sets::Target;
            match cited
                .entry
                .1
                .as_object()
                .and_then(|e| atlas_choices::constant_sets::target_of(e).ok())
            {
                Some(Target::Param { .. }) => function(),
                Some(Target::Returns { function: target }) => {
                    if doc
                        .get("functions")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .any(|entry| entry["function"].as_str() == Some(&target))
                    {
                        function()
                    } else {
                        // The checker permits returns of a pinned libc function without a
                        // public names entry. Its use is observed in callers, like libc params.
                        return EntryImages::Observed;
                    }
                }
                Some(Target::Field { structure, .. }) => doc
                    .get("structures")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter(|entry| {
                        entry["structure"].as_str() == Some(&structure)
                            && crate::versions::entry_at_firmware(
                                doc,
                                "structures",
                                entry,
                                complete,
                            )
                    })
                    .flat_map(layout)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                Some(Target::Type(_) | Target::LibcParam { .. }) => return EntryImages::Observed,
                None => Vec::new(),
            }
        }
        // Legacy names labels are rejected by the schema (label-in-names); they have no
        // image identity. Their replacement is an image-bound annotations function.
        EntryKind::LegacyLabel => Vec::new(),
        EntryKind::InternalFunction => annotation(),
        EntryKind::Local => annotation(),
        EntryKind::Global => annotation(),
        EntryKind::ImageStructure => annotation(),
        EntryKind::ImageField => annotation(),
        EntryKind::ReadingOpen => annotation(),
    })
}

pub(crate) struct SourceMeasurement {
    pub(crate) complete: std::sync::Arc<Value>,
    pub(crate) selected: std::sync::Arc<Value>,
}

/// Call-site facts may be read in another library of this platform and firmware. A source
/// names the image to verify, never a path to load unchecked bytes or another firmware.
/// Retain its complete measurement for the shared verification session's document resolver.
pub(crate) fn source_measurement(
    complete: &Value,
    image: &str,
    root: Option<&std::path::Path>,
) -> Result<SourceMeasurement, String> {
    #[cfg(test)]
    caller::RESOLUTIONS.with(|count| count.set(count.get() + 1));
    if let Ok(view) = crate::code::measured_image(complete, image) {
        return Ok(SourceMeasurement {
            complete: std::sync::Arc::new(complete.clone()),
            selected: std::sync::Arc::new(view.into_owned()),
        });
    }
    if let Some(root) = root {
        let platform = complete["image"]["platform"].as_str().unwrap_or("ps4");
        let firmware = complete["image"]["firmware"].as_str().unwrap_or("");
        let base = atlas_format::layout::root(&root.join("measured"), platform);
        for dir in [base.clone(), base.join("firmware").join(firmware)] {
            for library in atlas_format::layout::libraries(&dir) {
                if let Ok(measured) = atlas_choices::reach::read(&dir, &library) {
                    if measured["image"]["firmware"].as_str() == Some(firmware) {
                        if let Ok(view) = crate::code::measured_image(&measured, image) {
                            let selected = std::sync::Arc::new(view.into_owned());
                            return Ok(SourceMeasurement {
                                complete: std::sync::Arc::new(measured),
                                selected,
                            });
                        }
                    }
                }
            }
        }
    }
    Err(format!("no measurement identifies image {image:?}"))
}

fn plain_faults(
    (faults, pending): (Vec<SourceFault<'_>>, Vec<SourceFault<'_>>),
) -> (
    Vec<atlas_choices::names::Fault>,
    Vec<atlas_choices::names::Fault>,
) {
    (
        faults.into_iter().map(|f| f.fault).collect(),
        pending.into_iter().map(|f| f.fault).collect(),
    )
}

/// The library image readings of a file held to the images its measurements identify. Missing
/// images are reported separately, as ATL-84 reports corpus sources without a store.
pub fn faults(
    doc: &serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
) -> (
    Vec<atlas_choices::names::Fault>,
    Vec<atlas_choices::names::Fault>,
) {
    faults_at(doc, measurements, store, None)
}

/// The same rule with the project's symbol context, as the code view loads it.
pub(crate) fn faults_at(
    doc: &serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
) -> (
    Vec<atlas_choices::names::Fault>,
    Vec<atlas_choices::names::Fault>,
) {
    faults_in(doc, measurements, store, root, None)
}

/// The names and the supplied annotations reproduce the listing that a save will persist.
/// Refused annotations can be replaced with their disk contents without changing the session.
pub(crate) fn faults_in(
    doc: &serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
    context: Option<(&serde_json::Map<String, Value>, &[crate::annotations::File])>,
) -> (
    Vec<atlas_choices::names::Fault>,
    Vec<atlas_choices::names::Fault>,
) {
    plain_faults(source_faults_in(doc, measurements, store, root, context))
}

/// The same persisted-source validation, retaining attribution for submission refusals.
pub(crate) fn source_faults_in<'a>(
    doc: &'a serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
    context: Option<(&serde_json::Map<String, Value>, &[crate::annotations::File])>,
) -> (Vec<SourceFault<'a>>, Vec<SourceFault<'a>>) {
    source_faults_of(doc, measurements, store, root, context, |_| true)
}

/// The sets of `doc` with numbers that the instructions they cite do not show, a line for each
/// set, as check says them (atl-107.93).
pub(crate) fn numbers_not_shown(
    doc: &serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
    files: &[crate::annotations::File],
) -> Vec<String> {
    let values = |c: &Cited| c.kind == EntryKind::ConstantValue;
    let of = Some((doc, files));
    let (_, pending) = source_faults_of(doc, measurements, store, root, of, values);
    let shown = pending
        .into_iter()
        .filter(|p| p.fault.code == number::NOT_SHOWN);
    shown.map(|p| p.fault.message).collect()
}

/// [`source_faults_in`], of the readings that are `asked` for.
fn source_faults_of<'a>(
    doc: &'a serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
    context: Option<(&serde_json::Map<String, Value>, &[crate::annotations::File])>,
    asked: impl Fn(&Cited) -> bool,
) -> (Vec<SourceFault<'a>>, Vec<SourceFault<'a>>) {
    use atlas_choices::names::Fault;
    let platform = measurements
        .first()
        .and_then(|m| m["image"]["platform"].as_str())
        .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM);
    let (mut faults, mut pending) = corpus_source_faults(doc, store, platform);
    if let Some(root) = root.filter(|_| !measurements.is_empty()) {
        faults.extend(run_source_faults(doc, root, platform));
    }
    let mut scopes: Vec<_> = measurements
        .iter()
        .map(|measured| crate::versions::EntryScopes::new(doc, measured))
        .collect();
    let readings: Vec<_> = cited(doc)
        .into_iter()
        .filter(|c| {
            matches!(c.source["kind"].as_str(), Some("reading" | "model-reading"))
                && c.source.get("corpus").is_none()
                && asked(c)
        })
        .collect();
    if readings.is_empty() {
        return (faults, pending);
    }
    // Per version and image, what its readings are held to. Made for this check from the documents
    // given to it, and dropped with it: another check never reads names from before an edit.
    let mut read_in = std::collections::BTreeMap::new();
    let known = root
        .map(|root| root.join("external/ps4libdoc"))
        .filter(|external| external.is_dir())
        .map(|external| {
            atlas_external::known::known_names("", "", &external)
                .map(|known| known.into_iter().map(|(nid, k)| (nid, k.name)).collect())
        })
        .unwrap_or_else(|| Ok(Default::default()));
    let code = store.zip(measurements.first()).map(|(store, measured)| {
        crate::code::Code::open(store, measured).with_names(known.clone().unwrap_or_default())
    });
    let annotations = doc
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|s| atlas_format::schema::accepts(s, atlas_choices::annotations::SCHEMA));
    let mut numbers = Numbers::default();
    for c in readings {
        if measurements.is_empty() {
            pending.push(SourceFault {
                cited: c.clone(),
                fault: Fault {
                    arguments: None,
                    at: c.place.clone(),
                    code: "reading-not-verified",
                    message: format!(
                        "{} {}: no measurement in this check identifies image {:?}",
                        c.source["image"],
                        c.source["at"],
                        c.source["image"].as_str().unwrap_or("?")
                    ),
                },
            });
            continue;
        }
        // Each covered firmware supplies its own owner and binary. A successful quotation
        // at one version cannot make a contradictory quotation at another version valid.
        for (i, complete) in measurements.iter().enumerate() {
            if !scopes[i].contains(c.entry.0, c.entry.1) {
                continue;
            }
            if let Some(held) =
                value_elsewhere(&c, doc, complete, &mut scopes[i], code.as_ref(), root)
            {
                if let field::Held::NotFollowed(why) = &held {
                    pending.push(fault_of(&c, field::NOT_FOLLOWED, &not_verified(why)));
                } else {
                    said(held.into(), &c, &mut faults, &mut pending);
                }
                continue;
            }
            let ownership = entry_images(&c, doc, complete, store);
            let observed = matches!(ownership, EntryImages::Observed);
            let mut caller = Caller::Own(None);
            let (image, binding) = match ownership {
                EntryImages::Observed => (source_image(c.source).unwrap_or(""), Verdict::Holds),
                EntryImages::Bound(owners) => {
                    let image = owners
                        .iter()
                        .copied()
                        .find(|owner| {
                            source_image(c.source).map(crate::code::canonical_image)
                                == Some(crate::code::canonical_image(owner))
                        })
                        .or_else(|| owners.first().copied())
                        .unwrap_or("");
                    if let ReadingAbout::Signature(parts) = c.about {
                        caller = match &code {
                            Some(code) => code
                                .source_measurement(complete, image, root)
                                .ok()
                                .zip(c.function.as_deref())
                                .map_or(Caller::Own(None), |(owner, function)| {
                                    let owner = owner.selected.as_ref();
                                    let described = Described {
                                        owner,
                                        subject: subject(Some(function), owner),
                                        nid: &atlas_shared::nid(function),
                                        params: c.entry.1["params"].as_array().map(Vec::as_slice),
                                        names: doc,
                                    };
                                    signature_caller(code, c.source, &described, parts, root)
                                }),
                            // Whether it may cite a caller is read in the images.
                            None => caller::foreign_image(c.source, Some(image))
                                .map_or(Caller::Own(None), |_| Caller::Unread(NO_STORE.into())),
                        };
                    }
                    if owners.is_empty() {
                        let why = "no measured image identifies the entry owner";
                        (image, Verdict::Unverified(why.into()))
                    } else {
                        match &caller {
                            Caller::Of(..) => {
                                (source_image(c.source).unwrap_or(""), Verdict::Holds)
                            }
                            Caller::Unread(why) => (image, Verdict::Unverified(why.clone())),
                            Caller::Own(Some(why)) => (image, mismatch(c.source, image, Some(why))),
                            Caller::Own(None) => (
                                image,
                                persisted_source(c.source, Some(image), || Verdict::Holds),
                            ),
                        }
                    }
                }
            };
            let measured = match (&caller, &code) {
                (Caller::Of(measured, _), _) => Ok(Arc::clone(measured)),
                (_, Some(code)) => code.source_measurement(complete, image, root),
                (_, None) => source_measurement(complete, image, root).map(Arc::new),
            };
            let verdict = if !matches!(binding, Verdict::Holds) {
                binding
            } else if let Ok(measured) = &measured {
                let verification_complete = measured.complete.as_ref();
                let measured = measured.selected.as_ref();
                let key = (i, crate::code::canonical_image(image).to_string());
                let read = read_in.entry(key).or_insert_with(|| {
                let store = store.ok_or(NO_STORE)?;
                let library = measured["library"].as_str().unwrap_or("unknown");
                let mut names =
                    serde_json::json!({"schema": atlas_choices::names::SCHEMA, "library": library});
                if let Some((choices, _)) = context.filter(|(choices, _)| choices.get("library").and_then(Value::as_str) == Some(library)) {
                    names = Value::Object(choices.clone());
                } else if annotations || complete["library"] != measured["library"] {
                    if let Some(root) = root {
                        let platform = measured["image"]["platform"].as_str().unwrap_or("ps4");
                        let file = atlas_format::layout::root(&root.join("names"), platform)
                            .join(format!("{library}.yaml"));
                        if file.is_file() {
                            names = Value::Object(
                                atlas_choices::names::read(
                                    &std::fs::read_to_string(&file).map_err(|e| e.to_string())?,
                                )
                                .map_err(|e| e.to_string())?,
                            );
                        }
                    }
                } else {
                    names["functions"] = Value::Array(
                        atlas_choices::entries::Names::functions_of(doc)
                            .into_iter()
                            .map(|e| serde_json::json!({"function": e.function}))
                            .collect(),
                    );
                }
                // Only naming facts are needed to reproduce the listing, not the choices' types.
                let text = atlas_choices::names::write(names.as_object().unwrap(), "");
                let path = crate::NamesPath::new(
                    std::path::Path::new("names").join(format!("{library}.yaml")),
                )?;
                let mut session =
                    crate::Session::from_parts(path, verification_complete.clone(), Some(&text))?
                        .with_images(store.to_path_buf(), None);
                session.selection.platform = measured["image"]["platform"]
                    .as_str()
                    .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
                    .to_string();
                session.selection.firmware = measured["image"]["firmware"]
                    .as_str().unwrap_or(session.lib.declared()).to_string();
                session.lib.platform = measured["image"]["platform"]
                    .as_str()
                    .unwrap_or(atlas_format::conventions::DEFAULT_PLATFORM)
                    .to_string();
                known.as_ref().map_err(Clone::clone)?;
                if let Some((_, files)) = context {
                    session.register_annotations(files.to_vec());
                }
                if let Some(root) = root {
                    session =
                        session.with_annotations(&root.join(atlas_choices::annotations::DIR))?;
                    let external = root.join("external/ps4libdoc");
                    if external.is_dir() {
                        session = session.with_external(&external)?;
                    }
                }
                // Keep the full measurement for annotation ownership, while verification and
                // naming use exactly the resolved entry owner's image.
                session.editing_annotations = session.open_edit_annotations(measured)?;
                session.original_measurement = Some(verification_complete.clone());
                session.lib.measured = measured.clone();
                let labels = annotations.then(|| {
                    atlas_choices::annotations::for_image(
                        doc,
                        measured["image"]["sha256"].as_str().unwrap_or(""),
                    )
                    .map(|a| a.labels)
                    .unwrap_or_default()
                });
                let code = code.as_ref().expect("a store has its code");
                let quoted = code.quoted(&session, labels);
                let called = atlas_choices::entries::Names::functions_of(doc).into_iter();
                Ok::<_, String>(match &caller {
                    Caller::Of(..) => quoted.naming_also(called.map(|e| e.function)),
                    _ => quoted,
                })
            });
                match read {
                    Ok(quoted) => {
                        let described = match &caller {
                            Caller::Of(_, start) => Ok(Some(*start)),
                            _ => subject(c.function.as_deref().filter(|_| !observed), measured),
                        };
                        quoted.verdict(c.source, described, c.about)
                    }
                    Err(why) => Verdict::Unverified(why.clone()),
                }
            } else {
                Verdict::Unverified(format!(
                    "no measurement at {} identifies image {image:?}",
                    complete["image"]["firmware"]
                ))
            };
            let holds = matches!(verdict, Verdict::Holds);
            said(verdict, &c, &mut faults, &mut pending);
            if let (true, Ok(measured), Some(code)) = (holds, &measured, &code) {
                let files = context.map_or(&[][..], |(_, files)| files);
                let of = Version {
                    place: i,
                    complete,
                    read_in: &measured.selected,
                    files,
                };
                let applies = &mut |s: &Value| scopes[i].contains("structures", s);
                if let Some(why) = numbers.held(&c, doc, &of, code, applies) {
                    faults.push(fault_of(&c, number::MISMATCH, &why));
                }
            }
        }
    }
    pending.extend(numbers.pending());
    (faults, pending)
}

/// The version of the library and the image that a value is read in.
struct Version<'v> {
    place: usize,
    complete: &'v Value,
    read_in: &'v Value,
    files: &'v [crate::annotations::File],
}

/// The annotations of `files` that are of the image `measured` was measured from.
pub(crate) fn of_image<'f>(
    files: &'f [crate::annotations::File],
    measured: &Value,
) -> Vec<&'f serde_json::Map<String, Value>> {
    let sha = measured["image"]["sha256"].as_str();
    let docs = files.iter().map(|file| &*file.doc);
    docs.filter(|doc| sha.is_some() && atlas_choices::annotations::sha256_of(doc) == sha)
        .collect()
}

/// A value whose number the cited instruction does not show: its name, where it is read, why, and
/// whether a person read it.
type NotShown = (String, String, String, bool);

/// The numbers of the sets' values held to the instructions they cite (atl-107.93). Many values
/// cite one instruction, so each is read once.
#[derive(Default)]
struct Numbers<'a> {
    uses: std::collections::BTreeMap<(usize, String, String), (Vec<number::Use>, number::Base)>,
    read: std::collections::BTreeMap<(usize, String, String, u64), Result<number::Read, String>>,
    /// Of each set, the first value that is not shown and all of them.
    left: std::collections::BTreeMap<String, (Cited<'a>, std::collections::BTreeSet<NotShown>)>,
}

impl<'a> Numbers<'a> {
    /// Why the value that `c` backs is refused: its instruction names another number. What is not
    /// shown is kept for [`Self::pending`].
    fn held(
        &mut self,
        c: &Cited<'a>,
        doc: &serde_json::Map<String, Value>,
        of: &Version,
        code: &crate::code::Code,
        applies: &mut dyn FnMut(&Value) -> bool,
    ) -> Option<String> {
        use number::Answer;
        if c.kind != EntryKind::ConstantValue {
            return None;
        }
        let (set, value) = set_value(c)?;
        let address = c.source["at"].as_str().and_then(at)?;
        let image = of.read_in["image"]["name"].as_str().unwrap_or("");
        let key = (of.place, image.to_string(), set.to_string());
        let (uses, base) = self.uses.entry(key).or_insert_with(|| {
            let annotations = of_image(of.files, of.read_in);
            let uses = number::uses(doc, of.complete, set, &annotations, applies);
            (uses, number::base(doc, set))
        });
        let key = (of.place, image.to_string(), set.to_string(), address);
        let read = self.read.entry(key).or_insert_with(|| {
            code.reading_image(of.read_in, |image, evidence| {
                number::read(image, evidence, address, uses, *base, Ok(None))
            })
        });
        let person = c.source["kind"] == "reading";
        let (why, refused) = match read {
            Ok(read) => match read.of(value, c.source["insn"].as_str()) {
                Answer::Shown => return None,
                Answer::Mismatch(why) => (why, !person),
                Answer::Unfollowed(why) | Answer::Part(why) | Answer::Not(why) => (why, false),
            },
            Err(why) => (why.clone(), false),
        };
        if refused {
            return Some(format!(
                "{why}, and the value is {}",
                atlas_choices::constant_sets::value_words(value)
            ));
        }
        let values = c.entry.1["values"].as_array().into_iter().flatten();
        let mut named = values.filter(|v| v["value"].as_i64() == Some(value));
        let name = named.find_map(|v| v["name"].as_str()).unwrap_or("?");
        let read_at = format!("{} {}", c.source["image"], c.source["at"]);
        let left = self.left.entry(set.to_string());
        let (_, all) = left.or_insert_with(|| (c.clone(), Default::default()));
        all.insert((name.to_string(), read_at, why, person));
        None
    }

    /// What is not shown, one line for each set.
    fn pending(self) -> Vec<SourceFault<'a>> {
        /// How many reasons of a set are said.
        const SAID: usize = 3;
        let line = |set: &str, c: &Cited, all: &std::collections::BTreeSet<NotShown>| {
            let values = c.entry.1["values"].as_array().map_or(0, Vec::len);
            let names = |person: bool| -> std::collections::BTreeSet<&str> {
                let of = all.iter().filter(|(.., p)| *p == person);
                of.map(|(name, ..)| name.as_str()).collect()
            };
            let mut parts = Vec::new();
            for (person, words) in [
                (false, "are not shown by what they cite"),
                (true, "are a person's reading, not verified by this tool"),
            ] {
                let names = names(person);
                if !names.is_empty() {
                    parts.push(format!("{} of its {values} numbers {words}", names.len()));
                }
            }
            let mut reasons: std::collections::BTreeMap<(&str, &str), Vec<&str>> =
                Default::default();
            for (name, at, why, _) in all {
                reasons.entry((at, why)).or_default().push(name);
            }
            let more = reasons.len().saturating_sub(SAID);
            let mut said: Vec<String> = reasons
                .iter()
                .take(SAID)
                .map(|((at, why), names)| match names.len() {
                    1 => format!("{} ({at}): {why}", names[0]),
                    n => format!("{} and {} more ({at}): {why}", names[0], n - 1),
                })
                .collect();
            if more > 0 {
                said.push(format!("and {more} more reasons"));
            }
            format!("{set}: {}. {}", parts.join("; "), said.join("; "))
        };
        let of = |(set, (c, all)): (String, (Cited<'a>, _))| {
            let message = line(&set, &c, &all);
            SourceFault {
                fault: atlas_choices::names::Fault {
                    arguments: None,
                    at: c.place.split('.').next().unwrap_or("constants").to_string(),
                    code: number::NOT_SHOWN,
                    message,
                },
                cited: c,
            }
        };
        self.left.into_iter().map(of).collect()
    }
}

/// Why no reading is held to an image where no store is read.
const NO_STORE: &str = "no store is read (--store, ORBATLAS_STORE or the configuration's store)";

/// A value read in another image, held to the use of the field that its set is the type of
/// (atl-107.96); `None` for any other source. One of a set that a function uses too stays what it was
/// where the image is measured: a call site's fact.
fn value_elsewhere(
    c: &Cited<'_>,
    doc: &serde_json::Map<String, Value>,
    complete: &Value,
    scope: &mut crate::versions::EntryScopes<'_>,
    code: Option<&crate::code::Code>,
    root: Option<&std::path::Path>,
) -> Option<field::Held> {
    if c.kind != EntryKind::ConstantValue || !field::is_foreign(c.source, complete) {
        return None;
    }
    let (set, value) = set_value(c)?;
    let uses = field::field_uses(doc, complete, set, |s| scope.contains("structures", s));
    let image = source_image(c.source).unwrap_or("");
    let ours = !uses.is_empty()
        && (field::only_fields(doc, set)
            || code.is_some_and(|code| code.source_measurement(complete, image, root).is_err()));
    ours.then(|| match code {
        Some(code) => field::value_read(code, c.source, value, &uses, complete, root),
        None => field::Held::Unread(NO_STORE.into()),
    })
}

/// The values of `doc` that a person read at a field in another image and that this tool did not
/// verify, each with why: they are kept, and whoever takes them is told (atl-107.96).
pub(crate) fn values_not_verified(
    doc: &serde_json::Map<String, Value>,
    measurements: &[&Value],
    store: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
) -> Vec<String> {
    let of = |complete: &Value| {
        let cited = cited(doc).into_iter().filter(|c| {
            c.kind == EntryKind::ConstantValue
                && c.source["kind"] == "reading"
                && field::is_foreign(c.source, complete)
        });
        cited.collect::<Vec<_>>()
    };
    let mut out = Vec::new();
    for complete in measurements {
        let cited = of(complete);
        if cited.is_empty() {
            continue;
        }
        let code = store.map(|store| crate::code::Code::open(store, complete));
        let mut scope = crate::versions::EntryScopes::new(doc, complete);
        for c in cited {
            if !scope.contains(c.entry.0, c.entry.1) {
                continue;
            }
            let held = value_elsewhere(&c, doc, complete, &mut scope, code.as_ref(), root);
            if let Some(field::Held::NotFollowed(why) | field::Held::Unread(why)) = held {
                let values = c.entry.1["values"].as_array().into_iter().flatten();
                let number = set_value(&c).map(|(_, value)| value);
                let named = values
                    .filter(|v| v["value"].as_i64() == number)
                    .find_map(|v| v["name"].as_str());
                let name = named.unwrap_or(&c.place);
                let line = format!(
                    "{name}, read at {} of {}",
                    c.source["at"].as_str().unwrap_or("?"),
                    c.source["image"].as_str().unwrap_or("?")
                );
                out.push(format!("{line}, is {}", not_verified(&why)));
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

fn not_verified(why: &str) -> String {
    format!("not verified by this tool: {why}")
}

fn fault_of<'a>(c: &Cited<'a>, code: &'static str, why: &str) -> SourceFault<'a> {
    SourceFault {
        cited: c.clone(),
        fault: atlas_choices::names::Fault {
            arguments: None,
            at: c.place.clone(),
            code,
            message: format!("{} {}: {why}", c.source["image"], c.source["at"]),
        },
    }
}

/// Put what `verdict` says of the reading `c` with the refused or with those not verified.
fn said<'a>(
    verdict: Verdict,
    c: &Cited<'a>,
    faults: &mut Vec<SourceFault<'a>>,
    pending: &mut Vec<SourceFault<'a>>,
) {
    let (code, why, to) = match verdict {
        Verdict::Holds => return,
        Verdict::Refused { code, why, .. } => (code, why, faults),
        Verdict::Unverified(why) => ("reading-not-verified", why, pending),
    };
    to.push(fault_of(c, code, &why));
}

/// The set and the value that a value's source backs.
fn set_value<'a>(c: &Cited<'a>) -> Option<(&'a str, i64)> {
    let entry = c.entry.1;
    let sources = |v: &Value| {
        let mut all = v["sources"].as_array().into_iter().flatten();
        all.any(|s| std::ptr::eq(s, c.source))
    };
    let values = entry["values"].as_array()?;
    let value = values.iter().find(|v| sources(v))?;
    Some((entry["set"].as_str()?, value["value"].as_i64()?))
}

/// ATL-84: every source of `doc` read in a caller corpus held to the store at `store`
/// ([`crate::corpus_source`]): what it refuses (`unknown-corpus`, `image-not-in-corpus`,
/// `address-not-in-code`), and what is not verified (`corpus-source-not-verified`), every one of
/// them where no store is read: never passed unsaid, never refused for want of a store.
pub fn corpus_faults(
    doc: &serde_json::Map<String, Value>,
    store: Option<&std::path::Path>,
    platform: &str,
) -> (
    Vec<atlas_choices::names::Fault>,
    Vec<atlas_choices::names::Fault>,
) {
    plain_faults(corpus_source_faults(doc, store, platform))
}

/// A source that cites a console's run of another platform than `platform`'s, by the runs the
/// project at `root` records (atl-107.120). A run recorded nowhere is not judged here.
fn run_source_faults<'a>(
    doc: &'a serde_json::Map<String, Value>,
    root: &std::path::Path,
    platform: &str,
) -> Vec<SourceFault<'a>> {
    use atlas_choices::names::{cites_a_run, Fault};
    let cited = crate::reading::cited(doc);
    let cited: Vec<_> = cited
        .into_iter()
        .filter(|c| cites_a_run(c.source))
        .collect();
    if cited.is_empty() {
        return Vec::new();
    }
    let hardware = root.join("hardware");
    let others: Vec<(&str, Vec<String>)> = atlas_shared::platforms::PLATFORMS
        .iter()
        .filter(|p| **p != platform)
        .map(|p| (*p, atlas_format::runs::run_ids(&hardware, p)))
        .collect();
    let here = atlas_format::runs::run_ids(&hardware, platform);
    let mut out = Vec::new();
    for c in cited {
        let run = c.source["run"].as_str().unwrap_or("");
        let of = others
            .iter()
            .find(|(_, ids)| ids.iter().any(|id| id == run));
        let Some((other, _)) = of.filter(|_| !here.iter().any(|id| id == run)) else {
            continue;
        };
        let message = format!(
            "the run {run} is of {}, in {}, and the entry is {}'s: a run of one platform backs \
             nothing of the other",
            other.to_uppercase(),
            atlas_format::runs::shown_dir(other),
            platform.to_uppercase()
        );
        out.push(SourceFault {
            fault: Fault {
                arguments: None,
                at: c.place.clone(),
                code: atlas_choices::measured::ANOTHER_PLATFORM,
                message,
            },
            cited: c,
        });
    }
    out
}

fn corpus_source_faults<'a>(
    doc: &'a serde_json::Map<String, Value>,
    store: Option<&std::path::Path>,
    platform: &str,
) -> (Vec<SourceFault<'a>>, Vec<SourceFault<'a>>) {
    use crate::corpus_source::{Corpora, Verdict};
    use atlas_choices::names::{self, Fault};
    let cited = crate::reading::cited(doc);
    let (mut faults, mut unverified) = (Vec::new(), Vec::new());
    let mut corpora = store.map(|s| Corpora::of(s, platform));
    for c in cited {
        let Some(corpus) = c.source["corpus"].as_str() else {
            continue;
        };
        let kind = c.source["kind"].as_str().unwrap_or("");
        if !names::CORPUS_KINDS.contains(&kind) {
            continue;
        }
        let image = c.source["image"].as_str().unwrap_or("");
        let address = c.source["at"].as_str().and_then(crate::reading::at);
        let place = format!(
            "{} {} {}",
            corpus,
            image,
            address.map_or_else(|| "?".to_string(), |a| format!("{a:#x}"))
        );
        let verdict = match corpora.as_mut() {
            Some(read) if kind == "reading" => read.reading_about(corpus, image, c.source, c.about),
            Some(read) => read.verify(corpus, image, address),
            None => Verdict::Unverified(
                "no store is read (--store, ORBATLAS_STORE or the configuration's store), and a \
                 source in a caller corpus is held to the store's corpora"
                    .into(),
            ),
        };
        match verdict {
            Verdict::Holds => {}
            Verdict::Refused { code, why, .. } => faults.push(SourceFault {
                cited: c.clone(),
                fault: Fault {
                    arguments: None,
                    at: c.place.clone(),
                    code,
                    message: why,
                },
            }),
            Verdict::Unverified(why) => unverified.push(SourceFault {
                cited: c.clone(),
                fault: Fault {
                    arguments: None,
                    at: c.place.clone(),
                    code: names::CORPUS_NOT_VERIFIED,
                    message: format!("{place}: not verified: {why}"),
                },
            }),
        }
    }
    (faults, unverified)
}

#[cfg(test)]
#[path = "../tests/reading/owners.rs"]
mod source_owner_tests;
