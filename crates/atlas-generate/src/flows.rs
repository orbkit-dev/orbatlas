// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Where an argument goes, followed through every hop (ps4-abi ABI-53, ABI-72, ABI-143), and what that makes
//! of it: the one walk the workbench's name and type proposals, progress's not-applicable items
//! (ps4-abi ABI-142), the site and serve read. docs/progress.md, docs/names-schema.md.
//!
//! A hop is one `flows` edge of the function's own measurement, taken only where the value is an
//! argument there (ps4-abi ABI-72: moved, or below the floor or the callers' ceiling). The walk continues
//! into a function callee through a whole pass only: a hop that arrives narrowed ends the chain.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use atlas_choices::names;
use atlas_external::freebsd::Syscall;
use atlas_external::freebsd_compare;
use atlas_external::freebsd_man::Prototype;
use atlas_format::measured::{
    self as model, Bounds, CallConstants, Edge, Flows, IoctlFields, Wrapper,
};

/// How many hops a chain may have.
pub const DEPTH: usize = 8;

/// How many chains one argument may have; a walk past it stops rather than grow without bound.
const CHAINS: usize = 256;

/// One library as a chain reads it.
pub struct View<'a> {
    pub library: &'a str,
    /// The measurement as the generator reads it (corpora laid over it).
    pub measured: &'a Value,
    pub names: &'a Map<String, Value>,
    /// ps4libdoc's name of an export, hash-checked (ps4-abi decision-8).
    pub known: &'a dyn Fn(&str) -> Option<String>,
}

/// The libraries a chain may reach. `with` is never called from inside another `with`.
pub trait Libraries {
    /// `f` over `library`'s view; not called when it cannot be opened.
    fn with(&self, library: &str, f: &mut dyn FnMut(&View));

    /// ps4libdoc's name for `nid` of `library` where `library` cannot be opened, because nothing
    /// measures it: libc's own (ps4-abi ABI-163), hash-checked (ps4-abi decision-8). None by default.
    fn known(&self, _library: &str, _nid: &str) -> Option<String> {
        None
    }
}

/// No library: what a checklist reads beside its own where no other can be opened.
pub struct Nothing;

impl Libraries for Nothing {
    fn with(&self, _: &str, _: &mut dyn FnMut(&View)) {}
}

/// The library in hand, and the others from `others`.
pub struct Around<'a> {
    pub current: View<'a>,
    pub others: &'a dyn Libraries,
}

impl Libraries for Around<'_> {
    fn with(&self, library: &str, f: &mut dyn FnMut(&View)) {
        if library == self.current.library {
            f(&self.current)
        } else {
            self.others.with(library, f)
        }
    }

    fn known(&self, library: &str, nid: &str) -> Option<String> {
        self.others.known(library, nid)
    }
}

/// `f` over `library`'s view, its result; `None` when it cannot be opened.
pub fn read<R>(libs: &dyn Libraries, library: &str, f: impl FnOnce(&View) -> R) -> Option<R> {
    let mut f = Some(f);
    let mut out = None;
    libs.with(library, &mut |v| {
        if let Some(f) = f.take() {
            out = Some(f(v));
        }
    });
    out
}

/// What names a callee parameter beyond the libraries: FreeBSD's pages and its syscall table.
#[derive(Clone, Copy, Default)]
pub struct Sources<'a> {
    pub pages: &'a [(String, BTreeMap<String, Vec<Prototype>>)],
    /// The first pinned tree's `syscalls.master`, with its commit.
    pub syscalls: Option<(&'a str, &'a BTreeMap<u64, Syscall>)>,
}

/// Where a hop arrives.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    Syscall(u64),
    Function { library: String, nid: String },
}

/// The targets of a `flows` edge (ps4-abi ABI-53) or a `field_flows` edge (ps4-abi ABI-77) of a function of
/// `library`: a syscall, an import, or each export at an internal call's target.
pub fn targets(edge: &Value, library: &str) -> Vec<Target> {
    model::read::<Edge>(edge).map_or_else(Vec::new, |e| edge_targets(&e, library))
}

/// [`targets`] of an edge read into its model.
pub fn edge_targets(edge: &Edge, library: &str) -> Vec<Target> {
    match edge.to.as_deref() {
        Some("syscall") => edge.nr.map(Target::Syscall).into_iter().collect(),
        Some("import") => match (&edge.nid, &edge.library) {
            (Some(nid), Some(lib)) => vec![Target::Function {
                library: lib.clone(),
                nid: nid.clone(),
            }],
            _ => Vec::new(),
        },
        Some("internal") => edge
            .nids
            .iter()
            .flatten()
            .map(|n| Target::Function {
                library: library.to_string(),
                nid: n.clone(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// One hop: argument `position` of the function `nid` of `library` reaching parameter
/// `callee_position` of `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    pub library: String,
    pub nid: String,
    /// The function as the chain names it.
    pub shown: String,
    pub position: usize,
    pub to: Target,
    /// The callee as the chain names it.
    pub callee: String,
    pub callee_position: usize,
    pub at: String,
    /// How many low bits arrive; `None` where the edge records none (a syscall's arrive whole).
    pub bits: Option<u64>,
    pub moved: bool,
    /// Why an unmoved value is an argument here (ps4-abi ABI-72); empty for a moved one.
    pub argument: String,
}

impl Hop {
    /// The value arrives whole: not narrowed on the way.
    pub fn whole(&self) -> bool {
        self.bits.is_none_or(|b| b >= 64)
    }

    pub fn text(&self) -> String {
        let how = if self.whole() {
            "whole".to_string()
        } else {
            format!("its low {} bits", self.bits.unwrap_or(0))
        };
        format!(
            "argument {} of {} reaches parameter {} of {}, {how}, at {}{} (measured: {}/core.json flows, \
             ABI-53)",
            self.position,
            self.shown,
            self.callee_position,
            self.callee,
            self.at,
            self.argument,
            self.library
        )
    }
}

/// A chain of hops, each arriving where the next leaves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub hops: Vec<Hop>,
}

impl Chain {
    /// Every hop whole: the value that arrives is the argument itself.
    pub fn whole(&self) -> bool {
        self.hops.iter().all(Hop::whole)
    }

    pub fn last(&self) -> &Hop {
        // A chain is never built empty.
        &self.hops[self.hops.len() - 1]
    }

    /// Every hop, in order.
    pub fn text(&self) -> String {
        self.hops
            .iter()
            .map(Hop::text)
            .collect::<Vec<_>>()
            .join("; then ")
    }
}

fn function_entry<'n>(names: &'n Map<String, Value>, nid: &str) -> Option<&'n Value> {
    names.get("functions")?.as_array()?.iter().find(|e| {
        e["function"]
            .as_str()
            .is_some_and(|n| atlas_shared::nid(n) == nid)
    })
}

/// A function as a chain names it: its name in names/, else ps4libdoc's, else its NID.
pub fn shown(view: &View, nid: &str) -> String {
    function_entry(view.names, nid)
        .and_then(|e| e["function"].as_str())
        .map(str::to_string)
        .or_else(|| (view.known)(nid))
        .unwrap_or_else(|| nid.to_string())
}

/// Why an unmoved value at `position` of `record` is an argument (ps4-abi ABI-72): below the floor the
/// generator treats as exact (ps4-abi ABI-98, decision-28) or below the callers' ceiling. `None` where it
/// is neither, and so not an argument; empty for a moved value, which the function passed.
pub fn argument(arity: Option<&Bounds>, position: usize, moved: bool) -> Option<String> {
    if moved {
        return Some(String::new());
    }
    let floor = atlas_choices::measured::corroborated(arity.and_then(|a| a.floor.as_ref()))
        .unwrap_or(0) as usize;
    let ceiling = arity.and_then(|a| a.ceiling.as_ref());
    let callers = ceiling.map_or(0, |c| c.callers.len());
    let source = ceiling.and_then(|c| c.basis.source.as_deref());
    let ceiling = ceiling.map_or(0, |c| c.value) as usize;
    if position < floor {
        return Some(format!(
            ", unmoved, an argument because it is below the measured floor {floor}"
        ));
    }
    if position >= ceiling {
        return None;
    }
    let corpus = source
        .and_then(|s| {
            let at = s[..s.find("/callers/")?].rfind("measured/")?;
            Some(&s[at..])
        })
        .map_or(String::new(), |f| {
            format!(", from {}", f.trim_end_matches(')'))
        });
    Some(format!(
        ", unmoved, an argument because it is below the callers' ceiling {ceiling} ({callers} \
         caller(s){corpus})"
    ))
}

/// The hops leaving argument `position` of `nid` in `view`, without the callee's name.
fn hops_of(view: &View, nid: &str, position: usize) -> Vec<Hop> {
    let record = &view.measured["functions"][nid];
    let flows = model::read::<Flows>(&record["flows"]).unwrap_or_default();
    let arity = model::read::<Bounds>(&record["arity"]);
    let this = shown(view, nid);
    let mut out = Vec::new();
    for edge in &flows.edges {
        if edge.position != Some(position as u64) {
            continue;
        }
        let moved = edge.moved == Some(true);
        let Some(why) = argument(arity.as_ref(), position, moved) else {
            continue;
        };
        for to in edge_targets(edge, view.library) {
            out.push(Hop {
                library: view.library.to_string(),
                nid: nid.to_string(),
                shown: this.clone(),
                position,
                callee: match &to {
                    Target::Syscall(nr) => format!("syscall {nr}"),
                    Target::Function { nid, .. } => nid.clone(),
                },
                to,
                callee_position: edge.callee_position.unwrap_or(0) as usize,
                at: edge.at.clone().unwrap_or_default(),
                bits: edge.bits,
                moved,
                argument: why.clone(),
            });
        }
    }
    out
}

/// Every chain leaving argument `position` of `nid` in `library`, each prefix its own chain,
/// shortest first along each path: through whole passes into function callees, up to [`DEPTH`] hops,
/// never through a function and argument already on the path.
pub fn chains(libs: &dyn Libraries, library: &str, nid: &str, position: usize) -> Vec<Chain> {
    let mut out = Vec::new();
    let mut path = Vec::new();
    walk(libs, library, nid, position, &mut path, &mut out);
    out
}

fn walk(
    libs: &dyn Libraries,
    library: &str,
    nid: &str,
    position: usize,
    path: &mut Vec<Hop>,
    out: &mut Vec<Chain>,
) {
    let Some(hops) = read(libs, library, |v| hops_of(v, nid, position)) else {
        return;
    };
    for mut hop in hops {
        if out.len() >= CHAINS {
            return;
        }
        if let Target::Function {
            library: lib,
            nid: callee,
        } = &hop.to
        {
            if let Some(name) =
                read(libs, lib, |v| shown(v, callee)).or_else(|| libs.known(lib, callee))
            {
                hop.callee = name;
            }
        }
        let next = match &hop.to {
            Target::Function {
                library: lib,
                nid: callee,
            } if hop.whole() => Some((lib.clone(), callee.clone(), hop.callee_position)),
            _ => None,
        };
        path.push(hop);
        out.push(Chain { hops: path.clone() });
        if let Some((lib, callee, j)) = next {
            let seen = path
                .iter()
                .any(|h| h.library == lib && h.nid == callee && h.position == j);
            if path.len() < DEPTH && !seen {
                walk(libs, &lib, &callee, j, path, out);
            }
        }
        path.pop();
    }
}

/// Where a callee parameter's name came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Whence {
    /// FreeBSD's `syscalls.master`.
    Syscall,
    /// The callee's FreeBSD page, agreeing with its measurement.
    Page,
    /// The callee's names entry, with a source.
    Names,
    /// The FreeBSD page of an import from libc itself, which nothing measures, so nothing checks
    /// the page against it (ps4-abi ABI-163): proposed only through whole passes.
    PageUnchecked,
    /// ioctl's third argument, its size and direction decoded from the command the call site
    /// passes (ps4-abi ABI-165's sys/sys/ioccom.h rule), named by syscalls.master (ps4-abi ABI-163).
    Ioctl,
}

/// A name, and perhaps a type, a callee's parameter has with a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    /// The type the same source gives, where it gives one.
    pub ty: Option<String>,
    /// The callee as the source names it.
    pub callee: String,
    /// What the name came from, in words.
    pub whence: String,
    pub origin: Whence,
}

/// The sourced names of parameter `j` of `to`: a syscall's from `syscalls.master`; a function's from
/// its names entry, where a source backs the name, or from its FreeBSD page, where the page agrees
/// with its measurement. A type rides along only where the same source gives one.
pub fn param_names(libs: &dyn Libraries, sources: &Sources, to: &Target, j: usize) -> Vec<Named> {
    match to {
        Target::Syscall(nr) => {
            let Some((commit, table)) = sources.syscalls else {
                return Vec::new();
            };
            let Some(s) = table.get(nr) else {
                return Vec::new();
            };
            s.param_name(j)
                .map(|name| Named {
                    name,
                    ty: None,
                    callee: format!("syscall {nr}"),
                    whence: format!("FreeBSD's sys/kern/syscalls.master:{} at {commit}", s.line),
                    origin: Whence::Syscall,
                })
                .into_iter()
                .collect()
        }
        Target::Function { library, nid } => {
            read(libs, library, |v| function_param_names(v, sources, nid, j))
                .unwrap_or_else(|| unmeasured_param_names(libs, sources, library, nid, j))
        }
    }
}

/// The page's name and type of parameter `j` of `nid`, an import from libc itself that nothing
/// measures (ps4-abi ABI-163): named by ps4libdoc where the name hashes to the NID (ps4-abi decision-8), its page
/// the first pinned tree's that has it, unchecked, since nothing measures it.
fn unmeasured_param_names(
    libs: &dyn Libraries,
    sources: &Sources,
    library: &str,
    nid: &str,
    j: usize,
) -> Vec<Named> {
    if !crate::libc_report::LIBC_LIBRARIES.contains(&library) {
        return Vec::new();
    }
    let Some(known) = libs
        .known(library, nid)
        .filter(|n| atlas_shared::nid(n) == nid)
    else {
        return Vec::new();
    };
    let pages = sources.pages.iter().map(|(_, p)| p);
    let Some((i, proto)) = atlas_choices::libc::libc_page(pages, &known) else {
        return Vec::new();
    };
    let tree = &sources.pages[i].0;
    let param = freebsd_compare::integer_index(proto.params.iter().map(|p| p.ty.as_str()), j)
        .and_then(|i| proto.params.get(i));
    param
        .and_then(|p| Some((p.name.clone()?, p.ty.clone())))
        .map(|(name, ty)| Named {
            name,
            ty: Some(ty),
            callee: known.clone(),
            whence: format!(
                "FreeBSD's {}:{} at {tree}, for an import from {library}, which nothing measures: \
                 not checked against a measurement (ABI-163)",
                proto.page, proto.line
            ),
            origin: Whence::PageUnchecked,
        })
        .into_iter()
        .collect()
}

fn function_param_names(view: &View, sources: &Sources, callee: &str, j: usize) -> Vec<Named> {
    let mut out = Vec::new();
    if let Some(entry) = function_entry(view.names, callee) {
        // `j` is a register, not a place in the list: a float before it takes none.
        let param = entry["params"]
            .as_array()
            .and_then(|l| names::param_of_argument(l, j, view.names, view.measured))
            .unwrap_or(&Value::Null);
        let sourced = |part: &str| {
            names::describe_published_sources(param)
                .into_iter()
                .find(|s| s.split(':').next().is_some_and(|f| f.contains(part)))
        };
        if let (Some(name), Some(s)) = (param["name"].as_str(), sourced("name")) {
            out.push(Named {
                name: name.to_string(),
                ty: param["type"]
                    .as_str()
                    .filter(|_| sourced("type").is_some())
                    .map(str::to_string),
                callee: entry["function"].as_str().unwrap_or(callee).to_string(),
                whence: format!("its names entry, whose {s}"),
                origin: Whence::Names,
            });
        }
    }
    if let Some(known) = (view.known)(callee) {
        let plain = known.trim_start_matches('_');
        for (tree, pages) in sources.pages {
            let Some(proto) = pages.get(plain).and_then(|p| p.first()) else {
                continue;
            };
            if !freebsd_compare::disagreements(proto, &view.measured["functions"][callee])
                .is_empty()
            {
                continue;
            }
            let param =
                freebsd_compare::integer_index(proto.params.iter().map(|p| p.ty.as_str()), j)
                    .and_then(|i| proto.params.get(i));
            if let Some((name, ty)) = param.and_then(|p| Some((p.name.clone()?, p.ty.clone()))) {
                out.push(Named {
                    name,
                    ty: Some(ty),
                    callee: known.clone(),
                    whence: format!(
                        "FreeBSD's {}:{} at {tree}, agreeing with its measurement",
                        proto.page, proto.line
                    ),
                    origin: Whence::Page,
                });
            }
        }
    }
    out
}

/// A name proposed for an argument by one chain: the name the last hop's parameter has, with the
/// chain written out as its `argument-flow` source; the type too where every hop is whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    /// Structured callees, independent of the human-readable chain.
    pub callees: Vec<String>,
    pub name: String,
    pub ty: Option<String>,
    pub origin: Whence,
    pub chain: String,
}

impl Proposal {
    /// The source taking it writes (ps4-abi decision-18): for the name, and the type where it gives one.
    pub fn source(&self) -> Value {
        let parts = if self.ty.is_some() {
            serde_json::json!(["name", "type"])
        } else {
            serde_json::json!(["name"])
        };
        let named = match self.origin {
            Whence::Syscall | Whence::Ioctl => "FreeBSD syscall table",
            Whence::Page | Whence::PageUnchecked => "FreeBSD page",
            Whence::Names => "names",
        };
        serde_json::json!({"for": parts, "kind": "argument-flow", "chain": self.chain,
    "flow": {"callees": self.callees, "named": named}})
    }
}

/// A proposal's chain as its `argument-flow` source holds it: the hops, then the name the last
/// hop's parameter has and where that name came from.
pub fn proposal_chain(hops: &str, name: &str, whence: &str) -> String {
    format!("{hops}; that parameter is {name} from {whence}")
}

/// What `hop` proposes where it reaches ioctl's third argument (ps4-abi ABI-163): a pointer to the size
/// the command at its call site encodes, with its direction, by sys/sys/ioccom.h (ps4-abi ABI-165), named
/// as syscalls.master names ioctl's third parameter. The command is what the callers measured pass
/// at that site (`call_constants`, ps4-abi ABI-160); one that encodes no size proposes nothing.
fn ioctl_data(libs: &dyn Libraries, sources: &Sources, hop: &Hop) -> Vec<Named> {
    let Target::Function { library, nid } = &hop.to else {
        return Vec::new();
    };
    if hop.callee_position != 2 || hop.callee != "ioctl" {
        return Vec::new();
    }
    let site = format!(":{}", hop.at);
    let commands: Vec<u64> = read(libs, library, |v| {
        let constants =
            model::read::<CallConstants>(&v.measured["functions"][nid.as_str()]["call_constants"])
                .unwrap_or_default();
        constants
            .arguments
            .iter()
            .filter(|a| a.position == 1)
            .flat_map(|a| &a.values)
            .filter(|value| {
                value.sites.iter().any(|s| {
                    s.internal == Some(true) && s.id.as_ref().is_some_and(|id| id.ends_with(&site))
                })
            })
            .filter_map(|value| u64::from_str_radix(value.value.trim_start_matches("0x"), 16).ok())
            .collect()
    })
    .unwrap_or_default();
    // One command at the site, or the argument's size is not one thing.
    let [command] = commands[..] else {
        return Vec::new();
    };
    let Some(ioctl) = atlas_shared::ioccom::decode(command).filter(|i| i.length > 0) else {
        return Vec::new();
    };
    let Some((commit, table)) = sources.syscalls else {
        return Vec::new();
    };
    let Some(s) = table.values().find(|s| s.name() == Some("ioctl")) else {
        return Vec::new();
    };
    let Some(name) = s.param_name(2) else {
        return Vec::new();
    };
    vec![Named {
        name,
        ty: Some("void *".to_string()),
        callee: "ioctl".to_string(),
        whence: format!(
            "FreeBSD's sys/kern/syscalls.master:{} at {commit}, and the command {command:#x} at \
             the call, {}: a pointer to {} byte(s) that {} (sys/sys/ioccom.h, ABI-163)",
            s.line,
            ioctl.text(),
            ioctl.length,
            match ioctl.direction {
                atlas_shared::ioccom::Direction::Out => "the kernel writes",
                atlas_shared::ioccom::Direction::In => "the kernel reads",
                atlas_shared::ioccom::Direction::InOut => "the kernel reads and writes",
                atlas_shared::ioccom::Direction::Void => "no pointer carries",
            }
        ),
        origin: Whence::Ioctl,
    }]
}

/// Every proposal for argument `position` of `nid` in `library`, one per chain and callee name.
pub fn proposals(
    libs: &dyn Libraries,
    sources: &Sources,
    library: &str,
    nid: &str,
    position: usize,
) -> Vec<Proposal> {
    let mut out: Vec<Proposal> = Vec::new();
    for chain in chains(libs, library, nid, position) {
        let last = chain.last();
        let mut named_all = param_names(libs, sources, &last.to, last.callee_position);
        named_all.extend(ioctl_data(libs, sources, last));
        for named in named_all {
            // ps4-abi ABI-163: an unchecked page, or an ioctl command, proposes only for the argument
            // itself, arriving whole.
            if matches!(named.origin, Whence::PageUnchecked | Whence::Ioctl) && !chain.whole() {
                continue;
            }
            let p = Proposal {
                callees: chain.hops.iter().map(|h| h.callee.clone()).collect(),
                chain: proposal_chain(&chain.text(), &named.name, &named.whence),
                ty: named.ty.filter(|_| chain.whole()),
                name: named.name,
                origin: named.origin,
            };
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// Why argument `position` of `record` has no class or width a measurement of user code could
/// give (ps4-abi ABI-142): the function is a proven thin wrapper (ps4-abi ABI-5) and the argument reaches its
/// syscall unmoved, as one the kernel reads; only the kernel uses it.
pub fn wrapper_not_applicable(record: &Value, position: usize) -> Option<String> {
    let nr = model::read::<Wrapper>(&record["wrapper"])?.wrapped()?;
    let syscalls: Vec<model::Syscall> = model::read(&record["syscalls"])?;
    let arity = syscalls
        .iter()
        .find(|s| s.nr == nr)?
        .kernel_arity
        .flatten()?;
    if position as u64 >= arity {
        return None;
    }
    let flows = model::read::<Flows>(&record["flows"])?;
    let unmoved = flows.edges.iter().any(|e| {
        e.to.as_deref() == Some("syscall")
            && e.nr == Some(nr)
            && e.position == Some(position as u64)
            && e.callee_position == Some(position as u64)
            && e.moved == Some(false)
    });
    unmoved.then(|| format!("passed unmoved to syscall {nr}"))
}

/// Why argument `position` of `nid` in `library` is not applicable, where it is: the function's own
/// verdict ([`wrapper_not_applicable`]), else the first chain of whole passes that reaches a
/// parameter that is, with that chain as the reason (ps4-abi ABI-143).
pub fn not_applicable(
    libs: &dyn Libraries,
    library: &str,
    nid: &str,
    position: usize,
) -> Option<String> {
    let own = read(libs, library, |v| {
        wrapper_not_applicable(&v.measured["functions"][nid], position)
    })
    .flatten();
    if own.is_some() {
        return own;
    }
    chains(libs, library, nid, position)
        .into_iter()
        .filter(Chain::whole)
        .find_map(|chain| {
            let last = chain.last();
            let Target::Function {
                library: lib,
                nid: callee,
            } = &last.to
            else {
                return None;
            };
            let why = read(libs, lib, |v| {
                wrapper_not_applicable(&v.measured["functions"][callee], last.callee_position)
            })
            .flatten()?;
            Some(format!("{}; there, {why}", chain.text()))
        })
}

/// What argument `position` of `nid` in `library` reaches after arithmetic (ps4-abi ABI-144): for each
/// `derived_flows` edge, the callee parameter it reaches, with the name and type that parameter has
/// with a source. Class context, weaker than an unmoved flow, and never a name for the argument.
pub fn derived(
    libs: &dyn Libraries,
    sources: &Sources,
    library: &str,
    nid: &str,
    position: usize,
) -> Vec<String> {
    let Some(edges) = read(libs, library, |v| {
        model::read::<Flows>(&v.measured["functions"][nid]["derived_flows"])
            .map(|f| f.edges)
            .unwrap_or_default()
    }) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for edge in edges.iter().filter(|e| e.position == Some(position as u64)) {
        let j = edge.callee_position.unwrap_or(0) as usize;
        let via: Vec<&str> = edge.via.iter().flatten().map(String::as_str).collect();
        let args: Vec<String> = edge.args.iter().flatten().map(u64::to_string).collect();
        for to in edge_targets(edge, library) {
            let callee = match &to {
                Target::Syscall(nr) => format!("syscall {nr}"),
                Target::Function {
                    library: lib,
                    nid: n,
                } => read(libs, lib, |v| shown(v, n)).unwrap_or_else(|| n.clone()),
            };
            let named = param_names(libs, sources, &to, j)
                .into_iter()
                .next()
                .map_or(String::new(), |n| match n.ty {
                    Some(ty) => format!(" {} {ty}", n.name),
                    None => format!(" {}", n.name),
                });
            let line = format!(
                "reaches {callee} parameter {j}{named} after arithmetic at {}, derived from \
                 argument(s) {} by {}{} (measured: {library}/core.json derived_flows, ABI-144; weaker \
                 than an unmoved flow)",
                edge.at.as_deref().unwrap_or("?"),
                args.join(", "),
                via.join(", "),
                if edge.more == Some(true) {
                    " and more"
                } else {
                    ""
                },
            );
            if !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}

/// Where argument `position` of `nid` in `library` was stored into the structure an ioctl call
/// passed (ps4-abi ABI-144): for each `ioctl_fields` field, a field of a structure of the command's length
/// at its offset, with the direction. A proposal for that structure, never a name for the argument.
pub fn ioctl_fields(
    libs: &dyn Libraries,
    library: &str,
    nid: &str,
    position: usize,
) -> Vec<String> {
    let Some(fields) = read(libs, library, |v| {
        model::read::<IoctlFields>(&v.measured["functions"][nid]["ioctl_fields"])
            .map(|f| f.fields)
            .unwrap_or_default()
    }) else {
        return Vec::new();
    };
    let number = |n: Option<u64>| n.map_or_else(|| "null".to_string(), |n| n.to_string());
    let mut out: Vec<String> = Vec::new();
    for f in fields
        .iter()
        .filter(|f| f.position == Some(position as u64))
    {
        let Some(command) = f
            .command
            .as_deref()
            .and_then(|c| u64::from_str_radix(c.trim_start_matches("0x"), 16).ok())
            .and_then(atlas_shared::ioccom::decode)
        else {
            continue;
        };
        let line = format!(
            "a field at offset {} ({} bits) of the {}-byte structure ioctl command {} = {} passes at \
             {}; {} (measured: {library}/core.json ioctl_fields, ABI-144; a field of that structure, not a \
             name)",
            number(f.offset),
            number(f.bits),
            command.length,
            f.command.as_deref().unwrap_or("?"),
            command.text(),
            f.call.as_deref().unwrap_or("?"),
            command.words(),
        );
        if !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod provenance_tests {
    use super::*;
    /// Changing prose cannot change provenance; changing a callee does.
    #[test]
    fn source_carries_structured_provenance() {
        let mut proposal = Proposal {
            name: "mode".into(),
            ty: None,
            origin: Whence::Names,
            chain: "first prose".into(),
            callees: vec!["syntheticCallee".into()],
        };
        let first = proposal.source();
        proposal.chain = "completely different prose".into();
        assert_eq!(first["flow"], proposal.source()["flow"]);
        proposal.callees.clear();
        assert_ne!(first["flow"], proposal.source()["flow"]);
    }
}
