// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Syscalls and noreturn: what the runs issued and what never returns, as decomp's commands.

use super::*;

pub(super) fn syscalls(
    image: &Image,
    naming: &Naming,
    libraries: &[Library],
    written: &BinaryImage,
    out: &mut Facts,
) {
    let mut numbers = crate::listing::syscall_numbers(image);
    for lib in libraries {
        for (nid, record) in lib.measured["functions"].as_object().into_iter().flatten() {
            let here = hex(&record["address"])
                .and_then(|a| image.exports().get(&a))
                .is_some_and(|nids| nids.contains(nid));
            if !here {
                continue;
            }
            let issued = model::read::<Vec<model::Syscall>>(&record["syscalls"]);
            numbers.extend(issued.into_iter().flatten().map(|s| s.nr));
        }
    }
    let end = written.extern_base + 8 * image.imports().len() as u64;
    out.syscall_failed = ((end + 0xfff) & !0xfff) + 0x1000;
    out.syscall_base = out.syscall_failed + 0x1000;
    out.commands.push(format!(
        "fixup callother void syscall() {{ tgt:8 = {:#x} + RAX * 8; call [tgt]; CF = *:1 {:#x}:8; }}",
        out.syscall_base, out.syscall_failed
    ));
    out.commands.push(format!(
        "map addr r{:#x} bool syscall_failed",
        out.syscall_failed
    ));
    out.commands
        .push(format!("volatile r{:#x} 1", out.syscall_failed));
    // No parameter may be named as a type carried for a prototype is (ps4-abi ABI-159).
    let structs = out.types.clone();
    for nr in numbers {
        let address = out.syscall_base + 8 * nr;
        let (_, reused) = naming.syscall(nr);
        let mut fact = SyscallFact {
            name: format!("sys_{nr}"),
            address,
            prototype: None,
            source: None,
            reused,
        };
        if let Some((s, source, _)) = freebsd_row(naming, nr) {
            if let Some((name, line)) = syscall_prototype(&s.prototype, &structs) {
                fact.name = name;
                fact.prototype = Some(line);
                fact.source = Some(source);
            }
        }
        out.commands
            .push(format!("map fun r{address:#x} {} nocode", fact.name));
        if let Some(line) = &fact.prototype {
            out.commands.push(line.clone());
        }
        out.syscalls.insert(nr, fact);
    }
}

/// A syscalls.master prototype read into decomp's types: its name, return and parameters. A
/// spelling with no width decomp is told is `xunknown8`: FreeBSD reads each argument as a register.
pub(super) struct SyscallParts {
    name: String,
    returns: String,
    params: Vec<String>,
}

pub(super) fn syscall_parts(prototype: &str, structs: &BTreeSet<String>) -> Option<SyscallParts> {
    let open = prototype.find('(')?;
    let close = prototype.rfind(')')?;
    let head = split_param(&prototype[..open]);
    let name = head.name?;
    let ty = |s: &str| {
        decomp_type(s, structs)
            .map(|m| m.text)
            .unwrap_or_else(|_| "xunknown8".into())
    };
    let returns = ty(&head.ty);
    let inner = prototype[open + 1..close].trim();
    let mut params = Vec::new();
    if inner != "void" && !inner.is_empty() {
        for p in inner.split(',') {
            let p = split_param(p);
            let pname = p.name.filter(|n| usable_name(n, structs));
            params.push(declare(&ty(&p.ty), pname.as_deref()));
        }
    }
    if params.is_empty() {
        params.push("void".into());
    }
    Some(SyscallParts {
        name,
        returns,
        params,
    })
}

/// `int munmap(void *addr, size_t len);` as `sys_munmap` under the cspec's `syscall` model.
pub(super) fn syscall_prototype(
    prototype: &str,
    structs: &BTreeSet<String>,
) -> Option<(String, String)> {
    let SyscallParts {
        name,
        returns,
        params,
    } = syscall_parts(prototype, structs)?;
    let name = if name.starts_with("sys_") {
        name
    } else {
        format!("sys_{name}")
    };
    // The model is a specifier, before a returned pointer's stars.
    let base = returns.trim_end_matches(['*', ' ']);
    let stars = &returns[base.len()..].replace(' ', "");
    let line = format!(
        "parse line extern {base} syscall {stars}{name}({});",
        params.join(", ")
    );
    Some((name, line))
}

/// `option noreturn` for a forwarder of shape `call-ud2` (ps4-abi ABI-71) and for its callee: the only
/// measured evidence that a function never returns.
pub(super) fn noreturn(
    image: &Image,
    libraries: &[Library],
    nids_at: &BTreeMap<u64, Vec<String>>,
    ambiguous: &BTreeSet<String>,
    out: &mut Facts,
) {
    let mut marks: BTreeMap<u64, String> = BTreeMap::new();
    for lib in libraries {
        for (nid, record) in lib.measured["functions"].as_object().into_iter().flatten() {
            let Some(f) = model::read::<Forwarder>(&record["forwarder"])
                .filter(|f| f.shape.as_deref() == Some("call-ud2"))
            else {
                continue;
            };
            let at = hex(&record["address"]);
            let here = at
                .and_then(|a| image.exports().get(&a))
                .is_some_and(|nids| nids.contains(nid));
            let why = format!(
                "measured: {nid} is a forwarder of shape call-ud2 (ABI-71), `call` then `ud2`"
            );
            if here {
                if let Some(a) = at {
                    marks.entry(a).or_insert_with(|| why.clone());
                }
                if let Some(callee) = f.callee.as_deref().and_then(address) {
                    marks.entry(callee).or_insert_with(|| {
                        format!(
                            "measured: the callee of {nid}, a forwarder of shape call-ud2 (ABI-71)"
                        )
                    });
                }
            }
            // The same function imported by this image, at its PLT entry and its synthetic address.
            for (a, nids) in nids_at {
                if !image.exports().contains_key(a) && nids.iter().any(|n| n == nid) {
                    marks.entry(*a).or_insert_with(|| why.clone());
                }
            }
        }
    }
    let mut done = BTreeSet::new();
    for (at, why) in marks {
        let Some(f) = out
            .functions
            .get_mut(&at)
            .filter(|f| !ambiguous.contains(&f.name))
        else {
            continue;
        };
        f.noreturn = Some(why);
        if crate::decomp::one_word(&f.name) && done.insert(f.name.clone()) {
            out.commands.push(format!("option noreturn {}", f.name));
        }
    }
}
