// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's `reach.json` (atl-107.87): its exports in the image it is measured from, read by
//! [`super::walk`], written as atlas-format's `reach` writes it, at the kind's digest.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use atlas_format::layout::Family;
use atlas_format::reach::{
    self as model, Access, Argument, Copied, Counts, Function, Handed, Length, OwnCopy, Reach,
};
use atlas_image::callsites;
use atlas_image::image::Image;
use atlas_image::sce::{self, SceImage};

use super::walk::{GivenOut, OwnReads, Reader, Summary, MAX_VARIANTS};
use super::{Ceilings, Code};

/// What the record was made by.
pub const TASK: &str = "atl-107.87";

/// How each access was found.
pub fn method() -> String {
    format!(
        "Each function the library exports from its image, bounded by .eh_frame, read as code and \
         never run: what every register and stack slot holds before each instruction is what all \
         the ways to it agree on (an argument and a constant, a multiple of an index's possible \
         steps beside it; a number; nothing). An access is written where its address is an \
         argument's, exactly or by such steps. A function called or jumped to by address is read \
         for the constants it is given, which decide its compares of two numbers, and what it \
         reaches is counted from what it is passed; for more than {MAX_VARIANTS} different \
         constants it is read once more for any. The same access by several calls is written with \
         the shortest way, the lowest addresses first. Every value names the arguments it may be \
         made from. Where one leaves the registers and the stack slots the function alone writes, \
         or an instruction with no rule takes it, that is named (lost), and so is each import the \
         pointer is given to (handed): an argument with neither was followed completely. An import \
         takes the registers below its measured ceiling (ceilings, from the core file of the library \
         that provides it), and every one where it has none; __stack_chk_fail \
         takes none, and strncpy and wcsncpy three at most. A \
         copy (copies) is the bytes that one straight run of code, with no jump and no call, loads \
         and stores unchanged, each piece as far from one other place as the next, without a gap \
         and with a piece wider than 8 bytes, at an index (steps) all by the same registers; or that \
         one string instruction, or one call of memcpy or memmove, moves by a constant count. A number (lengths) is a constant of the \
         code or of the image's constant data, all 8 bytes of it, that stands behind the pointer \
         in a pair in the function's frame whose address is in an argument register of a call, on \
         every way to the call that hands the pair on, and with nothing between that may write it. \
         A read of the library's own copy (own_copy) is one of at most 8 bytes that stand in a \
         stack slot, in an object the library holds or in the image's data, and that on every way \
         to it are the argument's: moved there unchanged from this place of it, by loads and \
         stores, a string instruction, memcpy or memmove, and written by nothing since. A store \
         whose place is not known ends every copy but one in a frame whose address has not gone \
         out, and so does a call of code of the image with a way that is not known. An argument \
         neither an access nor such a read was found of is not listed, and nothing is said of it."
    )
}

/// What each access assumes.
pub const ASSUMES: &str = "A function called is given the constants the reading saw; for more \
     different ones than it is read for, both ways of a compare are taken, so an access may be one \
     no caller of it makes. A jump is decided only by a compare or a test of two known numbers just \
     before it; of any other both ways are taken, also where they exclude each other, so an access \
     or a read may stand on a way that no run takes. A callee writes only inside the object it is given: at or above the \
     address passed, never below it. So a stack slot below every stack address the function takes \
     is written by the function alone, and holds what it stored there. A pointer moved by an index \
     stays inside the object it started in, and an index computed in 32 bits does not wrap. A \
     string instruction runs upwards as a function begins. A callee keeps rbx, rbp, rsp and r12 to \
     r15. What it leaves in another register but rax and rdx is nobody's until an instruction uses \
     it, or a callee reaches something through it: one that only hands such a register on, or \
     stores it, or a jump to code not read, is not named. What it finds in a register that passes \
     no argument is nobody's. An import takes no register past its measured ceiling: its callers \
     were compiled against its prototype, and a function of its library that it passes its \
     registers on to, and that no record describes, is not variadic. __stack_chk_fail takes no \
     argument by the platform's ABI: the compiler makes its calls. Flags, and a register taken from \
     itself, hold nothing of a pointer. An exception's handler is not read. strncpy and wcsncpy, \
     and no other function by its name, take the three arguments of the C standard's prototype. Of \
     a read of the library's own copy (own_copy) more is assumed, and none of it measured. The \
     image's constant data is one object where a pointer is moved by an index. A call of code not \
     read that is given no address of an object does not write that object, even where the address \
     is also in a variable of the image, or in another object that the call is not given. Given an \
     address behind the last byte a copy had when it was made, such a call does not write the \
     copy. Two more things are assumed: memset is the function of that name, as \
     memcpy is, and writes the bytes it is given and no address; and an import puts in an object \
     it is given no address but those this very call was given, so one that an earlier call was \
     given and its library kept is not seen there. A store to a variable of the image by the \
     variable's own address writes that variable alone. A function does not read bytes of its own \
     frame that nothing on the way there may have written, so a copy made there on one way of two \
     is what it reads. A pointer the export's caller passes, or puts in what it passes, is of no \
     object the library holds. That is not used of an object whose address the library is seen to \
     hand out, by the export itself or, in the image's data, by any: such an object, and any whose \
     address may be in it, is written too by a call that is given the caller's pointers. Not \
     seen as handed out is a variable that is exported itself, or whose address comes out of the \
     image's constant data or is given to a function of the caller's; nor the object that a pointer \
     kept in a variable points to, where an export returns that pointer, as a getter does. What \
     code not read returns is no address the export is seen to hand out, whatever that code was given. \
     A register an earlier call left as it is, is no argument of the next, as for the ceilings.";

/// The file of `library`, measured from the image at `path`, its imports held to `ceilings`.
pub fn library(path: &Path, library: &str, ceilings: &Ceilings) -> Result<String, String> {
    let at = |e: String| format!("{}: {e}", path.display());
    let bytes = std::fs::read(path).map_err(|e| at(e.to_string()))?;
    let name = path
        .file_name()
        .ok_or_else(|| at("no file name".into()))?
        .to_string_lossy();
    let record = record(bytes, &name, library, ceilings).map_err(at)?;
    let digest = crate::digests::kind_digest(Family::Library, model::KIND);
    model::render(library, &record, &digest).map_err(at)
}

/// The record of `library` in the image `raw` (a plain ELF or a decrypted SELF), named `name`: of
/// its [`reading`], the arguments an access was found through, or to the library's own copy of them.
pub fn record(
    raw: Vec<u8>,
    name: &str,
    library: &str,
    ceilings: &Ceilings,
) -> Result<Reach, String> {
    let mut record = reading(raw, name, library, ceilings)?;
    for f in &mut record.functions {
        f.arguments
            .retain(|a| !a.accesses.is_empty() || !a.own_copy.is_empty());
    }
    record.functions.retain(|f| !f.arguments.is_empty());
    Ok(record)
}

/// The whole reading of `library`, with the arguments nothing but `lost` or `handed` is known of: of
/// an argument of a function it lists, one it does not list is not used at all.
pub fn reading(
    raw: Vec<u8>,
    name: &str,
    library: &str,
    ceilings: &Ceilings,
) -> Result<Reach, String> {
    let sha256 = atlas_shared::sha256(&raw);
    let elf = sce::unwrap_self(raw)?;
    let sce_image = SceImage::parse(&elf).map_err(|e| e.to_string())?;
    let mut exports: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    for e in &sce_image.exports {
        if e.is_function && e.library == library {
            exports.entry(e.address).or_default().push(e.nid.clone());
        }
    }
    let extents = callsites::Image::parse(&elf)
        .map(|p| p.functions())
        .unwrap_or_default();
    let code = Code::of(&Image::read(elf)?, &extents)?.held_to(ceilings.clone());
    let mut reader = Reader::new(&code);
    // What the exports hand out takes the most reading, and only takes reads away.
    let listed = exports.keys().filter(|a| code.is_function(**a));
    let some = |a: &u64| !reader.own_reads(*a, &GivenOut::new()).is_empty();
    let with_own: BTreeSet<u64> = listed.copied().filter(some).collect();
    let given_out = if with_own.is_empty() {
        GivenOut::new()
    } else {
        // Of every library of the image: a caller has what any of them hands out.
        let all = sce_image.exports.iter().filter(|e| e.is_function);
        let all: BTreeSet<u64> = all.map(|e| e.address).collect();
        reader.given_out(all.into_iter().filter(|a| code.is_function(*a)))
    };
    let (mut functions, mut read) = (Vec::new(), 0);
    for (address, mut nids) in exports.clone() {
        if !code.is_function(address) {
            continue;
        }
        read += 1;
        let mut arguments = arguments(&reader.read(address));
        if with_own.contains(&address) {
            add_own_copies(&mut arguments, &reader.own_reads(address, &given_out));
        }
        if !arguments.is_empty() {
            nids.sort();
            nids.dedup();
            functions.push(Function {
                address,
                nids,
                arguments,
            });
        }
    }
    let exports = exports.len() as u64;
    Ok(Reach {
        image: name.to_string(),
        sha256,
        method: method(),
        assumes: ASSUMES.to_string(),
        task: TASK.to_string(),
        counts: Counts {
            exports,
            read,
            no_extent: exports - read,
        },
        ceilings: reader.ceilings,
        functions,
    })
}

/// The arguments `summary` has something of: an access, an import one is handed to, or what was
/// lost.
pub fn arguments(summary: &Summary) -> Vec<Argument> {
    let mut out = Vec::new();
    for arg in 0..model::ARGUMENTS {
        let mut accesses: Vec<Access> = summary
            .accesses
            .iter()
            .filter(|(p, _)| p.argument == arg)
            .map(|(p, (through, fill))| Access {
                offset: p.offset,
                width: p.width,
                access: p.direction,
                at: p.at,
                function: p.function,
                fill: *fill,
                steps: p.steps.list(),
                through: through.clone(),
            })
            .collect();
        accesses.sort();
        let mut handed: Vec<Handed> = summary
            .given
            .iter()
            .filter(|(g, _)| g.argument == arg)
            .map(|(g, through)| Handed {
                offset: g.offset,
                nid: g.nid.clone(),
                library: g.library.clone(),
                parameter: g.parameter,
                at: g.at,
                function: g.function,
                steps: g.steps.list(),
                through: through.clone(),
            })
            .collect();
        handed.sort();
        let mut copies: Vec<Copied> = summary
            .copies
            .iter()
            .filter(|(c, _)| c.argument == arg)
            .map(|(c, through)| Copied {
                offset: c.offset,
                bytes: c.bytes,
                access: c.direction,
                by: c.by,
                at: c.at.clone(),
                function: c.function,
                steps: c.steps.list(),
                through: through.clone(),
            })
            .collect();
        copies.sort();
        let mut lengths: Vec<Length> = summary
            .lengths
            .iter()
            .filter(|(l, _)| l.argument == arg && l.is_set())
            .map(|(l, through)| Length {
                offset: l.offset,
                bytes: l.bytes,
                parameter: l.parameter,
                set: l.set.iter().copied().collect(),
                data: l.data,
                at: l.at,
                function: l.function,
                through: through.clone(),
            })
            .collect();
        lengths.sort();
        let lost = &summary.lost[usize::from(arg)];
        if accesses.is_empty() && handed.is_empty() && lost.is_empty() && lengths.is_empty() {
            continue;
        }
        out.push(Argument {
            arg,
            lost: lost.iter().map(|w| w.to_string()).collect(),
            accesses,
            handed,
            copies,
            lengths,
            own_copy: Vec::new(),
        });
    }
    out
}

/// What the export reads of its own copies of `arguments` ([`Reader::own_reads`]).
pub fn add_own_copies(arguments: &mut [Argument], reads: &OwnReads) {
    for a in arguments {
        let own = reads.iter().filter(|(r, _)| r.argument == a.arg);
        a.own_copy = own
            .map(|(r, (through, copied))| OwnCopy {
                offset: r.offset,
                width: r.width,
                at: r.at,
                function: r.function,
                copied: copied.iter().copied().collect(),
                through: through.clone(),
            })
            .collect();
        a.own_copy.sort();
    }
}
