// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-29: names proposed for a global from what the code does with it, each with the fact it
//! rests on, read from the instructions alone ([`atlas_decomp::effects`]), never from the C:
//!
//! - an exported function returns it: the name from the export's (`direct_memory_size` from
//!   `sceKernelGetDirectMemorySize`);
//! - it is written with a named function's result: `<path>_fd` for `open` given a path (`dmem_fd`
//!   from `open` on the path `snprintf` writes from `"/dev/dmem%d"`), else `<function>_result`;
//! - contiguous cells of one width, each written with the result of the same function in one
//!   function: an array of n, laid as a structure over them (`dmem_fds`).
//!
//! Proposals only: nothing is written until a person takes one (Take, as ATL-22), one edit.

use std::collections::BTreeMap;

use atlas_decomp::effects::{self, Effects, Value};
use atlas_decomp::listing::{Jump, Naming};
use atlas_image::image::Image;
use serde::Serialize;

use super::{Shown, Workbench};
use crate::globals::{Access, Proposal};

/// A name proposed for a global, the fact it rests on, and what taking it writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameProposal {
    pub name: String,
    pub fact: String,
    /// The image and the instruction the fact rests on: the reading of the image it is taken with.
    pub image: String,
    pub at: u64,
    pub takes: Takes,
}

/// What taking a proposal writes, as one edit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Takes {
    /// The variable at `at`, `size` bytes, named in annotations/.
    Scalar { at: u64, size: u64 },
    /// The type of the variable a person named at `at`, `size` bytes, in annotations/ (ATL-48):
    /// the proposal's `name` is the type.
    ScalarType { at: u64, size: u64 },
    /// The field at `offset` of the person's structure at `at`, named in annotations/.
    Field { at: u64, offset: u64, size: u64 },
    /// The data object the image exports (`library` `None`) or imports, named in names/ by its
    /// NID, its type kept.
    Object {
        nid: String,
        library: Option<String>,
        ty: Option<String>,
    },
    /// A structure laid over `[at, at + size)`, the cells of an array.
    Structure { at: u64, size: u64 },
    /// An instance at `at` of the structure `structure` of the file, `count` of them (ATL-40).
    Instance {
        at: u64,
        structure: String,
        count: u64,
    },
}

impl NameProposal {
    /// Its menu item's label: `Take <name>`, or `Take the type <type>`.
    pub fn label(&self) -> String {
        match self.takes {
            Takes::ScalarType { .. } => format!("Take the type {}", self.name),
            _ => format!("Take {}", self.name),
        }
    }
}

/// A global's address given to a call in an argument register (ATL-48): where, in which
/// function, to what, at which position, and for pthread_once's once control the function it
/// runs once.
#[derive(Debug, Clone)]
struct PassedTo {
    call: u64,
    function: u64,
    jump: Jump,
    callee: String,
    position: usize,
    init: Option<String>,
}

/// The type a parameter declared `T *` points to, `T`: `None` for no pointer, `void *` and
/// `const` data.
pub fn pointee(ty: &str) -> Option<String> {
    let t = ty.trim().strip_suffix('*')?.trim();
    (!t.is_empty() && t != "void" && !t.starts_with("const ")).then(|| t.to_string())
}

/// The functions whose result is a file descriptor for the path they are given, and the position
/// of the path.
const OPENS: &[(&str, usize)] = &[("open", 0), ("_open", 0), ("openat", 1), ("_openat", 1)];

/// The functions that write a string into the buffer they are given first, and the position of
/// the format or the source they write it from.
const WRITERS: &[(&str, usize)] = &[
    ("snprintf", 2),
    ("vsnprintf", 2),
    ("sprintf", 1),
    ("vsprintf", 1),
    ("strcpy", 1),
    ("strlcpy", 1),
    ("strncpy", 1),
];

/// A name for code, from a name a program spells: its words joined by `_`, lower case.
pub fn snake(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, c) in chars.iter().enumerate() {
        if c.is_ascii_uppercase() {
            let prev = i.checked_sub(1).map(|p| chars[p]);
            let next = chars.get(i + 1);
            let boundary = prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(|p| p.is_ascii_uppercase())
                    && next.is_some_and(|n| n.is_ascii_lowercase()));
            if boundary && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(*c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

/// The name an export's returning a global proposes for it: the export's own words without the
/// SDK's prefix (`sce` and its library's word) and a leading `Get`: `direct_memory_size` from
/// `sceKernelGetDirectMemorySize`. `None` where nothing is left.
pub fn from_export(export: &str) -> Option<String> {
    let mut rest = export;
    if let Some(after) = rest
        .strip_prefix("sce")
        .filter(|r| r.starts_with(char::is_uppercase))
    {
        // The library's word: `Kernel`, `Pthread`, up to the next capital.
        let word = after[1..]
            .find(|c: char| c.is_ascii_uppercase())
            .map_or(after.len(), |i| i + 1);
        rest = &after[word..];
    }
    for get in ["Get", "get_", "get"] {
        if let Some(r) = rest.strip_prefix(get) {
            rest = r;
            break;
        }
    }
    let name = snake(rest);
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit())).then_some(name)
}

/// The base of a path a descriptor is opened on: its last part with printf's conversions left
/// out, as a name: `dmem` from `/dev/dmem%d`. `None` where nothing is left.
pub fn path_base(path: &str) -> Option<String> {
    let last = path.trim_end_matches('/').rsplit('/').next()?;
    let mut plain = String::new();
    let mut chars = last.chars();
    while let Some(c) = chars.next() {
        if c == '%' {
            // Flags, width, precision and length, then the conversion itself.
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() && !"hlLqjzt".contains(d) {
                    break;
                }
            }
            continue;
        }
        plain.push(c);
    }
    let name = snake(plain.split('.').next().unwrap_or(""));
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit())).then_some(name)
}

/// A function's name as the code calls it, where it has one: a names/ or ps4libdoc name of an
/// export or an import, a person's label of an unexported start. `None` for a NID or an address.
pub fn callee_name(jump: Option<&Jump>, naming: &Naming) -> Option<String> {
    match jump? {
        Jump::Export { nids, .. } => nids.iter().find_map(|n| naming.name(n)),
        Jump::Import { nid, .. } => naming.name(nid),
        Jump::Function { address, .. } => naming.labels.get(address).cloned(),
        _ => None,
    }
}

/// The path the call at `call` opens, where it is a call of `open` or its kin given a string, or
/// a buffer a writer wrote from a string before it: the path, the function called and the words
/// of the fact.
pub(crate) fn opened(
    effects: &Effects,
    call: u64,
    naming: &Naming,
) -> Option<(String, String, String)> {
    let c = effects.call(call)?;
    let callee = callee_name(c.jump.as_ref(), naming)?;
    let (_, position) = OPENS.iter().find(|(n, _)| *n == callee)?;
    let (path, words) = match c.args.get(*position)? {
        Value::String { text, .. } => Some((text.clone(), format!("{callee} is given \"{text}\""))),
        frame @ Value::Frame(slot) => effects
            .calls
            .iter()
            .rfind(|x| x.at < c.at && x.args.first() == Some(frame))
            .and_then(|x| {
                let writer = callee_name(x.jump.as_ref(), naming)?;
                let (_, from) = WRITERS.iter().find(|(n, _)| *n == writer)?;
                match x.args.get(*from)? {
                    Value::String { text, .. } => Some((
                        text.clone(),
                        format!(
                            "{callee} is given {slot}, the path {writer} writes from \
                             \"{text}\" at {:#x}",
                            x.at
                        ),
                    )),
                    _ => None,
                }
            }),
        _ => None,
    }?;
    Some((path, callee, words))
}

/// What a store of `call`'s result proposes: the name and the words of the fact past the call.
fn result_name(effects: &Effects, call: u64, naming: &Naming) -> Option<(String, String, String)> {
    let c = effects.call(call)?;
    let callee = callee_name(c.jump.as_ref(), naming)?;
    if let Some((path, _, words)) = opened(effects, call, naming) {
        if let Some(base) = path_base(&path) {
            return Some((format!("{base}_fd"), callee, words));
        }
    }
    let name = snake(&callee);
    (!name.is_empty()).then(|| (format!("{name}_result"), callee, String::new()))
}

/// One store of a call's result to a cell: where, in which function, and what it proposes.
#[derive(Debug, Clone)]
struct ResultStore {
    store: u64,
    function: u64,
    width: u64,
    name: String,
    callee: String,
    words: String,
}

/// The function a name of the code is shown by: its export's, its label, or `fn_<address>`.
fn function_name(image: &Image, naming: &Naming, start: u64) -> String {
    image
        .exports()
        .get(&start)
        .and_then(|nids| nids.iter().find_map(|n| naming.name(n)))
        .unwrap_or_else(|| naming.unexported(start))
}

/// Every write measured at `cell`, and what each that stores a call's result proposes; `None` for
/// a write of anything else.
fn cell_writes(
    image: &Image,
    naming: &Naming,
    effects: &mut BTreeMap<u64, Option<Effects>>,
    accesses: &[Access],
    cell: u64,
) -> Vec<Option<ResultStore>> {
    accesses
        .iter()
        .filter(|a| a.address == cell && a.access == "write")
        .map(|a| {
            let e = effects
                .entry(a.function)
                .or_insert_with(|| effects::of(image, a.function).ok())
                .as_ref()?;
            let s = e.stores.iter().find(|s| s.at == a.at && s.global == cell)?;
            let Value::Result { call } = s.value else {
                return None;
            };
            let (name, callee, words) = result_name(e, call, naming)?;
            Some(ResultStore {
                store: a.at,
                function: a.function,
                width: s.width,
                name,
                callee,
                words,
            })
        })
        .collect()
}

/// The pattern of a cell written only with results of one name, in one function, of one width.
fn pattern(writes: &[Option<ResultStore>]) -> Option<(String, u64, u64)> {
    let first = writes.first()?.as_ref()?;
    writes
        .iter()
        .all(|w| {
            w.as_ref().is_some_and(|w| {
                w.name == first.name && w.function == first.function && w.width == first.width
            })
        })
        .then(|| (first.name.clone(), first.function, first.width))
}

impl Workbench {
    /// The names proposed for the global `p` is of, each with its fact (see the module). None for
    /// a library nothing measures, whose names are not this session's, or where the image cannot
    /// be read.
    pub fn global_names(&self, shown: &Shown, p: &Proposal) -> Vec<NameProposal> {
        if let Shown::Unmeasured(_) = shown {
            return Vec::new();
        }
        let (Some(code), Ok(measured)) = (self.code.as_ref(), self.session.shown_measured()) else {
            return Vec::new();
        };
        let Some(image_name) = measured["image"]["name"].as_str().map(String::from) else {
            return Vec::new();
        };
        let address = p.address;
        // The cells around it, for an array: 32 of the widest access.
        let reach = 32 * p.width.max(1);
        let accesses = self.session.accesses_in(
            measured,
            address.saturating_sub(reach),
            address.saturating_add(reach),
        );
        // Where a name is written: the object's NID, the person's structure's field, or the
        // variable at the address.
        let takes = match (&p.object, &p.structure) {
            (Some(o), _) => Takes::Object {
                nid: o.nid.clone(),
                library: o.imported_from.clone(),
                ty: o.ty.clone().filter(|_| o.person),
            },
            (None, Some(_)) => Takes::Field {
                at: p.start,
                offset: p.offset,
                size: p.width,
            },
            (None, None) => Takes::Scalar {
                at: address,
                size: p.width,
            },
        };
        let now = p
            .object
            .as_ref()
            .filter(|o| o.person)
            .map(|o| o.name.clone())
            .or_else(|| p.field.clone())
            .or_else(|| p.scalar.as_ref().map(|(n, _)| n.clone()));
        // ATL-40: an instance of a structure the file has, where the accesses fit it.
        let instances = if p.object.is_none()
            && p.structure.is_none()
            && p.scalar.is_none()
            && p.pointer.is_empty()
        {
            code.pointer_accesses(&self.session)
                .map(|pointers| {
                    self.session
                        .instance_proposals(measured, address, &pointers, &image_name)
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let found = code.instructions(&self.session, measured, |image, naming| {
            let mut effects: BTreeMap<u64, Option<Effects>> = BTreeMap::new();
            let mut out: Vec<NameProposal> = Vec::new();
            let offer = |out: &mut Vec<NameProposal>, n: NameProposal| {
                if Some(&n.name) != now.as_ref() && !out.iter().any(|x| x.name == n.name) {
                    out.push(n);
                }
            };
            // An exported function returns it.
            for a in accesses
                .iter()
                .filter(|a| a.address == address && a.access == "read")
            {
                if !image.exports().contains_key(&a.function) {
                    continue;
                }
                let Some(e) = effects
                    .entry(a.function)
                    .or_insert_with(|| effects::of(image, a.function).ok())
                else {
                    continue;
                };
                let Some(ret) = e.returns.iter().find(|r| {
                    r.written_at == Some(a.at)
                        && matches!(r.value, Value::Global { at, .. } if at == address)
                }) else {
                    continue;
                };
                let export = function_name(image, naming, a.function);
                let Some(name) = from_export(&export) else {
                    continue;
                };
                offer(
                    &mut out,
                    NameProposal {
                        fact: format!(
                            "{export} returns it: its read at {:#x} reaches its return at {:#x} \
                             unchanged",
                            a.at, ret.at
                        ),
                        name,
                        image: image_name.clone(),
                        at: a.at,
                        takes: takes.clone(),
                    },
                );
            }
            // It is written with a named function's result.
            let writes = cell_writes(image, naming, &mut effects, &accesses, address);
            let total = writes.len();
            let mut by_name: BTreeMap<String, Vec<&ResultStore>> = BTreeMap::new();
            for w in writes.iter().flatten() {
                by_name.entry(w.name.clone()).or_default().push(w);
            }
            for (name, ws) in &by_name {
                let w = ws[0];
                let of = if total == 1 {
                    "its one write stores".to_string()
                } else {
                    format!("{} of its {total} writes store", ws.len())
                };
                let mut fact = format!(
                    "{of} {}'s result, the first at {:#x} in {}",
                    w.callee,
                    w.store,
                    function_name(image, naming, w.function)
                );
                if !w.words.is_empty() {
                    fact.push_str(&format!("; {}", w.words));
                }
                offer(
                    &mut out,
                    NameProposal {
                        name: name.clone(),
                        fact,
                        image: image_name.clone(),
                        at: w.store,
                        takes: takes.clone(),
                    },
                );
            }
            // Contiguous cells written in one pattern: an array.
            if let (Some((name, function, width)), None, None, true) = (
                pattern(&writes),
                &p.object,
                &p.structure,
                p.pointer.is_empty(),
            ) {
                let same = |cell: u64, effects: &mut BTreeMap<u64, Option<Effects>>| {
                    pattern(&cell_writes(image, naming, effects, &accesses, cell))
                        == Some((name.clone(), function, width))
                };
                let mut first = address;
                while first >= width && same(first - width, &mut effects) {
                    first -= width;
                }
                let mut end = address + width;
                while same(end, &mut effects) {
                    end += width;
                }
                let n = (end - first) / width;
                if n >= 2 {
                    let stores: Vec<String> = (0..n)
                        .filter_map(|k| {
                            cell_writes(image, naming, &mut effects, &accesses, first + k * width)
                                .first()
                                .cloned()
                                .flatten()
                                .map(|w| format!("{:#x}", w.store))
                        })
                        .collect();
                    let w = writes.iter().flatten().next().map(|w| w.callee.clone());
                    offer(
                        &mut out,
                        NameProposal {
                            name: format!("{name}s"),
                            fact: format!(
                                "{n} cells of {width} bytes from {first:#x}, each written with \
                                 {}'s result in {} (at {}): an array of {n}, a structure laid \
                                 over [{first:#x}, {end:#x})",
                                w.unwrap_or_default(),
                                function_name(image, naming, function),
                                stores.join(", ")
                            ),
                            image: image_name.clone(),
                            at: first,
                            takes: Takes::Structure {
                                at: first,
                                size: end - first,
                            },
                        },
                    );
                }
            }
            // ATL-48: its address given to a call, read where the code takes it.
            let mut passed: Vec<PassedTo> = Vec::new();
            for a in accesses
                .iter()
                .filter(|a| a.address == address && a.access == "address")
            {
                let Some(e) = effects
                    .entry(a.function)
                    .or_insert_with(|| effects::of(image, a.function).ok())
                else {
                    continue;
                };
                for c in &e.calls {
                    let (Some(jump), Some(callee)) =
                        (c.jump.as_ref(), callee_name(c.jump.as_ref(), naming))
                    else {
                        continue;
                    };
                    for (position, v) in c.args.iter().enumerate() {
                        if *v != Value::Address(address) {
                            continue;
                        }
                        if passed
                            .iter()
                            .any(|x| x.callee == callee && x.position == position)
                        {
                            continue;
                        }
                        let init = match (callee.as_str(), position, c.args.get(1)) {
                            ("pthread_once", 0, Some(Value::Address(f))) => {
                                Some(function_name(image, naming, *f))
                            }
                            _ => None,
                        };
                        passed.push(PassedTo {
                            call: c.at,
                            function: a.function,
                            jump: jump.clone(),
                            callee: callee.clone(),
                            position,
                            init,
                        });
                    }
                }
            }
            let passed: Vec<(PassedTo, String)> = passed
                .into_iter()
                .map(|x| {
                    let caller = function_name(image, naming, x.function);
                    (x, caller)
                })
                .collect();
            Ok((out, passed))
        });
        let (mut found, passed) = found.unwrap_or_default();
        if p.object.is_none() && p.structure.is_none() {
            found.extend(self.passed_names(shown, measured, p, &image_name, &now, &passed));
        }
        instances.into_iter().chain(found).collect()
    }

    /// What a global's address given to a call proposes (ATL-48): for pthread_once's once
    /// control `<the function it runs once>_once`; the parameter's own name where the callee's
    /// prototype is declared; and, once a person named it, the type its parameter points to.
    fn passed_names(
        &self,
        shown: &Shown,
        measured: &serde_json::Value,
        p: &Proposal,
        image_name: &str,
        now: &Option<String>,
        passed: &[(PassedTo, String)],
    ) -> Vec<NameProposal> {
        let Some(code) = self.code.as_ref() else {
            return Vec::new();
        };
        let address = p.address;
        let mut out: Vec<NameProposal> = Vec::new();
        let mut types: Vec<NameProposal> = Vec::new();
        for (x, caller) in passed {
            let param = code
                .function_at(&self.session, measured, &x.jump)
                .ok()
                .flatten()
                .and_then(|f| f.prototype.signature())
                .and_then(|s| s.params)
                .and_then(|ps| ps.get(x.position).cloned());
            let ty = param.as_ref().and_then(|(t, _)| pointee(t));
            let size = ty
                .as_ref()
                .and_then(|t| {
                    atlas_choices::described::card(t, |n| self.type_described(shown, n)).ok()
                })
                .and_then(|c| c.size)
                .filter(|s| *s > 0);
            let declared = param.as_ref().map_or_else(String::new, |(t, n)| {
                format!(
                    ", declared {}{}",
                    t.trim(),
                    n.as_ref().map_or_else(String::new, |n| format!(" {n}"))
                )
            });
            let given = format!(
                "passed to {} as its argument {} at {:#x} in {caller}{declared}",
                x.callee,
                x.position + 1,
                x.call
            );
            // A variable a person laid keeps its size where it is renamed; a new one is named at
            // its widest access (decomp has a word of no type only for 1, 2, 4 or 8 bytes), and
            // its type gives it the type's size.
            let laid = p.scalar.as_ref().map(|_| p.size);
            let name_size = laid.unwrap_or(p.width.max(1));
            let size = size.or(laid).unwrap_or(p.width.max(1));
            let mut offer = |n: NameProposal| {
                let shown_now = match n.takes {
                    Takes::ScalarType { .. } => p.scalar.as_ref().and_then(|(_, t)| t.as_ref()),
                    _ => now.as_ref(),
                };
                let list = if matches!(n.takes, Takes::ScalarType { .. }) {
                    &mut types
                } else {
                    &mut out
                };
                if Some(&n.name) != shown_now && !list.iter().any(|y| y.name == n.name) {
                    list.push(n);
                }
            };
            if let Some(init) = &x.init {
                offer(NameProposal {
                    name: format!("{init}_once"),
                    fact: format!("{given}: the once control of {init}, which it runs once"),
                    image: image_name.to_string(),
                    at: x.call,
                    takes: Takes::Scalar {
                        at: address,
                        size: name_size,
                    },
                });
            }
            if let Some(name) = param.as_ref().and_then(|(_, n)| n.as_deref()).map(snake) {
                if !name.is_empty() {
                    offer(NameProposal {
                        name,
                        fact: format!("{given}: the parameter's own name"),
                        image: image_name.to_string(),
                        at: x.call,
                        takes: Takes::Scalar {
                            at: address,
                            size: name_size,
                        },
                    });
                }
            }
            // A type is given to a named scalar.
            if let (Some(ty), Some(_)) = (&ty, &p.scalar) {
                offer(NameProposal {
                    name: ty.clone(),
                    fact: format!("{given}: it points to a {ty}"),
                    image: image_name.to_string(),
                    at: x.call,
                    takes: Takes::ScalarType { at: address, size },
                });
            }
        }
        out.extend(types);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An export's words without the SDK's prefix and `Get`, in snake case. The controls: a name
    /// of nothing but the prefix proposes none, and a name with no prefix keeps its words.
    #[test]
    fn an_export_proposes_its_words() {
        assert_eq!(
            Some("direct_memory_size".to_string()),
            from_export("sceKernelGetDirectMemorySize")
        );
        assert_eq!(
            Some("cpu_mode".to_string()),
            from_export("sceKernelGetCPUMode")
        );
        assert_eq!(Some("pagesize".to_string()), from_export("getpagesize"));
        assert_eq!(None, from_export("sceKernelGet"));
        assert_eq!(
            Some("is_neo_mode".to_string()),
            from_export("sceKernelIsNeoMode")
        );
    }

    /// ATL-48: a parameter declared `T *` proposes `T` for what is passed to it. The controls: no
    /// pointer, `void *` and `const` data propose no type.
    #[test]
    fn a_pointer_parameter_proposes_what_it_points_to() {
        assert_eq!(
            Some("pthread_once_t".to_string()),
            pointee("pthread_once_t *")
        );
        assert_eq!(Some("char *".to_string()), pointee("char **"));
        assert_eq!(None, pointee("pthread_once_t"));
        assert_eq!(None, pointee("void *"));
        assert_eq!(None, pointee("const char *"));
    }

    /// A path's last part, printf's conversions left out. The control: a path of nothing but a
    /// conversion proposes none.
    #[test]
    fn a_path_proposes_its_last_part() {
        assert_eq!(Some("dmem".to_string()), path_base("/dev/dmem%d"));
        assert_eq!(Some("gc".to_string()), path_base("/dev/gc"));
        assert_eq!(Some("tiny".to_string()), path_base("/dev/tiny%02u"));
        assert_eq!(None, path_base("/dev/%d"));
    }
}
