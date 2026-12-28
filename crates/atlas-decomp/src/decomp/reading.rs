// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One reading of a function: decomp's C, the renames applied to it, and the values its
//! variables hold.

use super::*;

/// One reading of a function: what [`read`] gives.
pub(super) struct Reading {
    pub(super) name: String,
    pub(super) by_address: bool,
    pub(super) tokens: Vec<Token>,
    pub(super) warnings: Vec<String>,
    pub(super) locals: Vec<MapEntry>,
    pub(super) renamed: BTreeSet<String>,
    pub(super) retyped: BTreeSet<String>,
    pub(super) unapplied: Vec<String>,
    pub(super) values: Vec<Value>,
    /// The addresses of the instructions its p-code holds.
    pub(super) ops: BTreeSet<u64>,
    /// Whether the function is as it was before the reading. When not (decomp refused a part of the
    /// cleanup), the answer stands and the process is to be dropped.
    pub(super) clean: bool,
}

/// Each of `renames` given to the symbol `print map` lists at its storage, by `rename` and
/// `retype`, a register's then `isolate`d so that it takes no value merged with it (ps4-abi ABI-156); or,
/// for a register value with no symbol of its own, a symbol made at its usepoint by `type varnode`,
/// which splits it out of the variable decomp merged it into. Whether any command ran, and by name
/// decomp's own words for each it refused, or why none was sent. What stands is read from the map
/// and the C afterwards ([`outcome`]); a refusal is never a failure of the C.
pub(super) fn apply(
    p: &mut Process,
    locals: &[MapEntry],
    values: &[Value],
    renames: &[Rename],
    deadline: Deadline,
) -> Result<(bool, BTreeMap<String, String>), Failure> {
    let (mut ran, mut refused) = (false, BTreeMap::new());
    // `type varnode` invalidates generated symbols in the current map. Apply
    // every map-based rename first; the remaining splits use register/usepoint
    // identities and do not depend on those transient symbol names.
    let mapped = |r: &&Rename| locals.iter().any(|e| e.storage == Some(r.storage));
    for r in renames
        .iter()
        .filter(mapped)
        .chain(renames.iter().filter(|r| !mapped(r)))
    {
        let mut commands = Vec::new();
        match locals.iter().find(|e| e.storage == Some(r.storage)) {
            Some(e) => {
                if e.name != r.name {
                    commands.push(format!("rename {} {}", e.name, r.name));
                    if matches!(r.storage, Storage::Register { .. }) {
                        commands.push(format!("isolate {}", r.name));
                    }
                }
                if let Some(ty) = r.ty.as_ref().filter(|t| **t != e.ty) {
                    commands.push(format!("retype {} {ty}", r.name));
                }
            }
            None => match (r.storage, split_command(values, r)) {
                (_, Some(c)) => commands.push(c),
                (Storage::Register { .. }, None) => {
                    refused.insert(r.name.clone(), held(values, r.storage));
                }
                // ps4-abi ABI-166: never silent; a typed one was mapped before the first decompile.
                (Storage::Stack { .. }, None) => {
                    refused.insert(
                        r.name.clone(),
                        format!(
                            "print map lists no local at {}: give it a type, and it is mapped \
                             there before the function is decompiled",
                            r.storage
                        ),
                    );
                }
            },
        }
        for c in commands {
            ran = true;
            let out = p.run(&c, deadline)?;
            if out.lines().any(is_error) {
                refused.insert(
                    r.name.clone(),
                    format!("decomp refused `{c}`: {}", out.trim()),
                );
                break;
            }
        }
    }
    Ok((ran, refused))
}

/// `type varnode %<register>(r<usepoint>) <type> <name>` for the value of `values` keyed by `r`'s
/// storage: a type-locked, isolated symbol for it alone (ps4-abi ABI-155). With no type from the person,
/// `xunknownN` of its width, which is size-locked only: decomp still infers its type.
pub(super) fn split_command(values: &[Value], r: &Rename) -> Option<String> {
    let v = values.iter().find(|v| v.storage == Some(r.storage))?;
    let (register, size) = v.register.as_ref()?;
    let Storage::Register { at, .. } = r.storage else {
        return None;
    };
    let ty = r.ty.clone().unwrap_or_else(|| format!("xunknown{size}"));
    Some(format!(
        "type varnode %{register}(r{at:#x}) {ty} {}",
        r.name
    ))
}

/// Why no symbol is made for a register value at `storage`: `print high` lists no value there.
/// The values it does list, which are the keys a name for one value can take.
pub(super) fn held(values: &[Value], storage: Storage) -> String {
    let listed: Vec<String> = values
        .iter()
        .filter_map(|v| Some(format!("{} ({})", v.storage?, v.variable)))
        .collect();
    if listed.is_empty() {
        format!("print high lists no value in {storage}, and no variable merged from several")
    } else {
        format!(
            "print high lists no value in {storage}; the merged values are at {}",
            listed.join(", ")
        )
    }
}

/// What of `renames` stands in the map `locals` decomp keeps now and in the C `tokens`: the names
/// taken, those whose type was taken too, and why each other part did not apply. A name of a
/// register stands only where a token of the C holds a value of it: a symbol decomp took without
/// attaching it to any value is declared and never used (ps4-abi ABI-155), and names nothing.
pub(super) fn outcome(
    locals: &[MapEntry],
    renames: &[Rename],
    refused: &BTreeMap<String, String>,
    tokens: &[Token],
) -> (BTreeSet<String>, BTreeSet<String>, Vec<String>) {
    let (mut named, mut typed, mut unapplied) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    for r in renames {
        let why = |what: String| match refused.get(&r.name) {
            Some(words) => format!("{what}: {words}"),
            None => what,
        };
        let Some(e) = locals.iter().find(|e| e.storage == Some(r.storage)) else {
            unapplied.push(why(format!(
                "{}: decomp keeps no local at {} in this function",
                r.name, r.storage
            )));
            continue;
        };
        if e.name != r.name {
            unapplied.push(why(format!(
                "{}: decomp names the local at {} {}",
                r.name, r.storage, e.name
            )));
            continue;
        }
        if matches!(r.storage, Storage::Register { .. }) && !holds_a_value(tokens, &r.name) {
            unapplied.push(why(format!(
                "{}: decomp took the symbol at {} and attached it to no value: no token of the C \
                 holds it",
                r.name, r.storage
            )));
            continue;
        }
        named.insert(r.name.clone());
        match &r.ty {
            Some(ty) if *ty == e.ty => {
                typed.insert(r.name.clone());
            }
            Some(ty) => unapplied.push(why(format!(
                "the type of {}: decomp keeps its {} bytes as {}, not {ty}",
                r.name, e.size, e.ty
            ))),
            None => {}
        }
    }
    (named, typed, unapplied)
}

/// Whether a token of the C prints a value of the variable `name`: a use, not its declaration.
pub(super) fn holds_a_value(tokens: &[Token], name: &str) -> bool {
    tokens.iter().any(|t| t.text == name && t.varref.is_some())
}

/// One varnode of `print high`'s answer: its merge group, where it is kept as decomp prints it
/// (`EAX`, `u0x00009000:4`), the op defining it (address and sequence number; `None` for an
/// input), and the `create=` index the C's `varref` names it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HighVarnode {
    pub(super) group: u32,
    pub(super) space: String,
    pub(super) def: Option<(u64, u64)>,
    pub(super) create: Option<u64>,
}

/// `EAX(0x00000814:6)` or `u0x00009000:4(0x00000829:6f)`: where it is kept, and its defining op.
pub(super) fn varnode(text: &str) -> Option<(String, Option<(u64, u64)>)> {
    let open = text.rfind('(')?;
    let (space, def) = (&text[..open], text[open + 1..].strip_suffix(')')?);
    let def = def.split_once(':').and_then(|(a, s)| {
        Some((
            u64::from_str_radix(a.strip_prefix("0x")?, 16).ok()?,
            u64::from_str_radix(s, 16).ok()?,
        ))
    });
    Some((space.to_string(), def))
}

/// The varnodes of `print high <name>`'s answer: `<group>: <type> = <varnode> … (create=0x…)`.
pub(super) fn high_varnodes(out: &str) -> Vec<HighVarnode> {
    out.lines()
        .filter_map(|l| {
            let (group, rest) = l.split_once(": ")?;
            let group = group.trim().parse().ok()?;
            let (_, rest) = rest.split_once(" = ")?;
            let (space, def) = varnode(rest.split(' ').next()?)?;
            let create = rest
                .split("(create=0x")
                .nth(1)
                .and_then(|c| c.split(')').next())
                .and_then(|h| u64::from_str_radix(h, 16).ok());
            Some(HighVarnode {
                group,
                space,
                def,
                create,
            })
        })
        .collect()
}

/// A register a copy writes, as `print raw` lists the op: `<op>:\t<REG>(<def>) = <varnode>`. The
/// register, its defining op, and the defining op of the varnode copied.
pub(super) type Copy = (String, (u64, u64), (u64, u64));

pub(super) fn register_copies(out: &str) -> Vec<Copy> {
    out.lines()
        .filter_map(|l| {
            let (_, op) = l.split_once('\t')?;
            let (to, from) = op.trim().split_once(" = ")?;
            if from.contains(' ') {
                return None;
            }
            let (register, to) = varnode(to)?;
            let (_, from) = varnode(from)?;
            sub_register(&register)?;
            Some((register, to?, from?))
        })
        .collect()
}

/// A general-purpose register as decomp names it at any width (`RAX`, `EAX`, `AX`, `AL`, `R8D`):
/// the register a name is keyed by, and the width in bytes.
pub(super) fn sub_register(name: &str) -> Option<(Register, u64)> {
    let up = name.to_ascii_uppercase();
    if let Some(r) = Register::named(&up) {
        return Some((r, 8));
    }
    for (suffix, size) in [("D", 4), ("W", 2), ("B", 1)] {
        let numbered = up.strip_suffix(suffix).filter(|base| {
            base.len() > 1 && base.starts_with('R') && base[1..].bytes().all(|b| b.is_ascii_digit())
        });
        if let Some(base) = numbered {
            return Register::named(base).map(|r| (r, size));
        }
    }
    let wide = up
        .strip_prefix('E')
        .filter(|rest| rest.len() == 2)
        .and_then(|rest| Register::named(&format!("R{rest}")));
    if let Some(r) = wide {
        return Some((r, 4));
    }
    if up.len() == 2 {
        if let Some(r) = Register::named(&format!("R{up}")) {
            return Some((r, 2));
        }
    }
    let base = up.strip_suffix('L')?;
    let full = if base.len() == 1 {
        format!("R{base}X")
    } else {
        format!("R{base}")
    };
    Register::named(&full).map(|r| (r, 1))
}

/// The values of each variable of `locals` decomp merged from more than one (ps4-abi ABI-156): per merge
/// group of its `print high`, the register and usepoint a symbol for that value alone is keyed by
/// (a register varnode of the group, else a register `print raw` copies one of its varnodes to),
/// and where it is written.
pub(super) fn merged_values(
    p: &mut Process,
    locals: &[MapEntry],
    deadline: Deadline,
) -> Result<Vec<Value>, Failure> {
    let mut out = Vec::new();
    let mut copies: Option<Vec<Copy>> = None;
    for e in locals {
        if matches!(e.storage, Some(Storage::Stack { .. })) {
            continue;
        }
        let answer = p.run(&format!("print high {}", e.name), deadline)?;
        if answer.lines().any(is_error) {
            continue;
        }
        let varnodes = high_varnodes(&answer);
        let groups: BTreeSet<u32> = varnodes.iter().map(|v| v.group).collect();
        if groups.len() < 2 {
            continue;
        }
        for g in groups {
            let mine: Vec<&HighVarnode> = varnodes.iter().filter(|v| v.group == g).collect();
            let defs: BTreeSet<(u64, u64)> = mine.iter().filter_map(|v| v.def).collect();
            let mut key = mine
                .iter()
                .filter(|v| sub_register(&v.space).is_some())
                .filter_map(|v| Some((v.space.clone(), v.def?.0)))
                .min_by_key(|(_, at)| *at);
            if key.is_none() {
                if copies.is_none() {
                    let raw = check("print raw", p.run("print raw", deadline)?)?;
                    copies = Some(register_copies(&raw));
                }
                key = copies
                    .iter()
                    .flatten()
                    .filter(|(_, _, from)| defs.contains(from))
                    .map(|(r, to, _)| (r.clone(), to.0))
                    .min_by_key(|(_, at)| *at);
            }
            let held = key.as_ref().and_then(|(r, at)| {
                let (register, size) = sub_register(r)?;
                Some((Storage::Register { register, at: *at }, (r.clone(), size)))
            });
            out.push(Value {
                variable: e.name.clone(),
                storage: held.as_ref().map(|(s, _)| *s),
                register: held.map(|(_, r)| r),
                varrefs: mine.iter().filter_map(|v| v.create).collect(),
                writes: defs.iter().map(|(at, _)| *at).collect(),
            });
        }
    }
    Ok(out)
}

/// The functions `tokens` call, other than `own`, in order and with repeats.
pub(super) fn called<'a>(tokens: &'a [Token], own: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    tokens
        .iter()
        .filter(move |t| t.kind == TokenKind::Function && t.text != own)
        .map(|t| t.text.as_str())
}

/// The symbols of the function last loaded that decomp does not clear itself: its analysis is
/// cleared, then its map listed. No command only clears it; `type varnode` does before it adds its
/// symbol, which is taken away again.
pub(super) fn kept_symbols(
    p: &mut Process,
    address: u64,
    deadline: Deadline,
) -> Result<Vec<MapEntry>, Failure> {
    const MARK: &str = "atlas_clear_analysis";
    for c in [
        format!("type varnode %RAX(r{address:#x}) xunknown8 {MARK}"),
        format!("remove {MARK}"),
    ] {
        check(&c, p.run(&c, deadline)?)?;
    }
    Ok(map_entries(&check(
        "print map",
        p.run("print map", deadline)?,
    )?))
}

/// Takes a person's names off the function just read (ATL-107.54). decomp locks a local that was
/// mapped, renamed, retyped or split, and keeps it in every later reading of the function in the
/// same process: declared again, and its name taken from the ones decomp makes. Naming a parameter
/// locks the whole prototype too. So `told`, what the commands say of the function, is said again,
/// or its prototype unlocked where they give none (decomp then clears its parameters), and every
/// other symbol not in `before` is removed.
/// ⚠ A parameter is never removed: decomp dereferences the hole it leaves in the prototype.
fn forget_names(
    p: &mut Process,
    address: u64,
    told: &[String],
    mut before: Vec<MapEntry>,
    deadline: Deadline,
) -> Result<(), Failure> {
    if !gives_a_prototype(told) {
        let c = "prototype unlock";
        check(c, p.run(c, deadline)?)?;
    }
    tell(p, told, deadline)?;
    // A parameter the prototype does not name gets a new number each time it is given.
    let name = |e: &MapEntry| (!e.name.starts_with("$$undef")).then(|| e.name.clone());
    let mut left = BTreeSet::new();
    for e in kept_symbols(p, address, deadline)? {
        let own = before
            .iter()
            .position(|b| (b.storage, b.size, name(b)) == (e.storage, e.size, name(&e)));
        if let Some(i) = own {
            before.swap_remove(i);
        } else {
            left.insert(e.name);
        }
    }
    if !before.is_empty() {
        return Err(Failure::Unexpected {
            command: told.join("; "),
            output: format!("the prototype's parameters did not come back: {before:?}"),
        });
    }
    for name in left {
        let c = format!("remove {name}");
        check(&c, p.run(&c, deadline)?)?;
    }
    Ok(())
}

/// Whether `told` gives its function a prototype.
fn gives_a_prototype(told: &[String]) -> bool {
    told.iter().any(|c| c.starts_with(PROTOTYPE))
}

/// Says `told`, the commands about one function, again.
pub(super) fn tell(p: &mut Process, told: &[String], deadline: Deadline) -> Result<(), Failure> {
    for c in told {
        check(c, p.run(c, deadline)?)?;
    }
    Ok(())
}

/// Leaves no function loaded, as a refused `lo fu` does. decomp then looks a name up in the image
/// alone, and not first in the function.
fn load_none(p: &mut Process, deadline: Deadline) -> Result<(), Failure> {
    p.run("lo fu atlas_no_function", deadline).map(|_| ())
}

/// The function at `address` made anew, for one whose names decomp cannot take off: `remove` finds
/// a symbol by its name, which several values of one function may share (ATL-45).
fn made_anew(
    p: &mut Process,
    name: &str,
    address: u64,
    by_address: bool,
    told: &[String],
    deadline: Deadline,
) -> Result<(), Failure> {
    if !by_address {
        load_none(p, deadline)?;
        let c = format!("remove {name}");
        check(&c, p.run(&c, deadline)?)?;
    }
    // Callers find the function made last at an address.
    let c = format!("load addr r{address:#x} {name}");
    check(&c, p.run(&c, deadline)?)?;
    tell(p, told, deadline)
}

/// The functions the function last loaded calls, as `print raw` lists its p-code.
pub(super) fn raw_calls(p: &mut Process, deadline: Deadline) -> Result<BTreeSet<String>, Failure> {
    Ok(calls_in(&p.run("print raw", deadline)?))
}

/// The functions `raw`, an answer of `print raw`, calls.
fn calls_in(raw: &str) -> BTreeSet<String> {
    raw.lines()
        .filter_map(|l| Some(l.split_once("call f")?.1.split_once('(')?.0.to_string()))
        .collect()
}

/// Every function the function named `name` calls before decomp simplifies any call away: its
/// analysis cleared, its flow is followed again. `None` where decomp cannot load it.
/// With it the addresses of its instructions, as that flow is told `fix`.
pub(super) fn flow_calls(
    p: &mut Process,
    name: &str,
    fix: Option<&Fix>,
    deadline: Deadline,
) -> Result<Option<Flow>, Failure> {
    let load = format!("lo fu {name}");
    let out = p.run(&load, deadline)?;
    let Some(address) = loaded_at(&out).filter(|_| !out.lines().any(is_error)) else {
        return Ok(None);
    };
    kept_symbols(p, address, deadline)?;
    if let Some(fix) = fix {
        tell_jumps(p, &load, address, fix, deadline)?;
    }
    p.run(&load, deadline)?;
    let raw = p.run("print raw", deadline)?;
    Ok(Some(Flow {
        ops: op_addresses(&raw).into_values().collect(),
        calls: calls_in(&raw),
    }))
}

/// What a function's flow holds before decomp simplifies it.
pub(super) struct Flow {
    pub(super) ops: BTreeSet<u64>,
    pub(super) calls: BTreeSet<String>,
}

/// The declarations of the image's data decomp holds now, by the name they declare: two data may
/// have one.
pub(super) type Globals = BTreeMap<String, Vec<String>>;

pub(super) fn globals(p: &mut Process, deadline: Deadline) -> Result<Globals, Failure> {
    // Not checked for an error: a datum's own name may hold the word.
    let out = p.run("print C globals", deadline)?;
    let mut by_name = Globals::new();
    for l in out.lines().map(str::trim) {
        if let Some(name) = declared(l) {
            by_name.entry(name.into()).or_default().push(l.into());
        }
    }
    Ok(by_name)
}

/// The name a line of `print C globals` declares: the one decomp makes of an address (`pcRam` and
/// 16 digits), wherever it is in the declarator, else the last identifier before an array's count.
fn declared(line: &str) -> Option<&str> {
    let words = |text| {
        str::split(text, |c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty())
    };
    let made = |w: &&str| {
        w.split_once("Ram").is_some_and(|(_, at)| {
            at.get(..16)
                .is_some_and(|at| at.chars().all(|c| c.is_ascii_hexdigit()))
        })
    };
    words(line)
        .find(made)
        .or_else(|| words(line.split('[').next()?).next_back())
}

/// Puts the image's data back to `known`, what decomp was told of it (ATL-107.54). A decompile
/// declares each datum it was not told of, named and typed (`iRam…`, `xRam…`) by the first function
/// that touches it, for every later one: removed. And it gives a type to one told only its size
/// (`xunknown8`), for every later one too: told it again. Where anything was changed no function is
/// loaded after: a parameter may have a datum's name.
pub(super) fn forget_globals(
    p: &mut Process,
    known: &Globals,
    deadline: Deadline,
) -> Result<(), Failure> {
    let mut changed = globals(p, deadline)?;
    changed.retain(|name, now| known.get(name) != Some(now));
    if !changed.is_empty() {
        load_none(p, deadline)?;
    }
    for name in changed.into_keys() {
        // Where two data share the name decomp refuses either command.
        let c = match known.get(&name) {
            None => format!("remove {name}"),
            Some(told) => {
                let ty = told[0].strip_suffix(&format!("{name};")).unwrap_or("");
                format!("retype {name} {ty}")
            }
        };
        check(&c, p.run(&c, deadline)?)?;
    }
    Ok(())
}

/// Loads the function at `address`, by `symbol` when that name finds it, decompiles it and reads
/// its C: the name decomp gave it, whether it was loaded by address, its tokens and its warnings.
/// `told` is what the commands say of the function by its name. The names are taken off the function
/// again, so that its next reading starts as this one did (ATL-107.54); not where `clean` is false,
/// for a process that goes after it. `fix` is what it is told of its
/// jumps.
#[allow(clippy::too_many_arguments)]
pub(super) fn read(
    p: &mut Process,
    symbol: Option<&str>,
    address: u64,
    renames: &[Rename],
    told: &[String],
    fix: Option<&Fix>,
    clean: bool,
    deadline: Deadline,
) -> Result<Reading, Failure> {
    let name = symbol.map(str::to_string);
    let mut warnings = Vec::new();

    // By name when the name finds this address: commands on the name then apply.
    let mut loaded = None;
    if let Some(n) = &name {
        let command = format!("lo fu {n}");
        let out = p.run(&command, deadline)?;
        if !out.lines().any(is_error) && loaded_at(&out) == Some(address) {
            warnings.extend(warnings_in(&out));
            loaded = Some((n.clone(), false));
        }
    }
    let (name, by_address) = match loaded {
        Some(l) => l,
        None => {
            let command = match &name {
                Some(n) => format!("load addr {address:#x} {n}"),
                None => format!("load addr {address:#x}"),
            };
            let out = check(&command, p.run(&command, deadline)?)?;
            let Some(n) = loaded_name(&out) else {
                return Err(Failure::Unexpected {
                    command,
                    output: out,
                });
            };
            // Naming an address the XML already names is warned about; it is the point here.
            warnings.extend(
                warnings_in(&out).filter(|w| !w.starts_with("WARNING: Function  overlaps")),
            );
            (n, true)
        }
    };

    if let Some(fix) = fix {
        tell_jumps(p, &format!("lo fu {name}"), address, fix, deadline)?;
    }

    let decompile = |p: &mut Process, warnings: &mut Vec<String>| -> Result<(), Failure> {
        let out = check("decompile", p.run("decompile", deadline)?)?;
        if !out.contains("Decompilation complete") {
            return Err(Failure::Unexpected {
                command: "decompile".into(),
                output: out,
            });
        }
        warnings.extend(warnings_in(&out));
        Ok(())
    };
    // What is said by name does not reach a function loaded by its address.
    let told = if by_address { &[] } else { told };
    let untouched = if renames.is_empty() || !clean {
        None
    } else if gives_a_prototype(told) {
        Some(kept_symbols(p, address, deadline)?)
    } else {
        Some(Vec::new())
    };
    // ps4-abi ABI-166: a typed stack local is mapped before the first decompile; one decomp refuses is
    // said, and named as any other after.
    let mut mapped = BTreeSet::new();
    let mut map_refused = BTreeMap::new();
    for r in renames {
        let Some(c) = r.stack_map() else { continue };
        let out = p.run(&c, deadline)?;
        if out.lines().any(is_error) {
            map_refused.insert(
                r.name.clone(),
                format!("decomp refused `{c}`: {}", out.trim()),
            );
        } else {
            mapped.insert(r.name.clone());
        }
    }
    let rest: Vec<Rename> = renames
        .iter()
        .filter(|r| !mapped.contains(&r.name))
        .cloned()
        .collect();
    let loaded = warnings.len();
    decompile(p, &mut warnings)?;
    let mut locals = map_entries(&check("print map", p.run("print map", deadline)?)?);
    let mut values = merged_values(p, &locals, deadline)?;
    // Isolation can expose copies whose editor keys exist only in the next map. Retry
    // unresolved names against that map, without substituting another value's key. Each
    // productive pass removes at least one resolved request, so there are at most N passes.
    let mut pending = rest.clone();
    let mut refused = map_refused;
    while !pending.is_empty() {
        let resolved: BTreeSet<String> = pending
            .iter()
            .filter(|r| {
                locals.iter().any(|e| e.storage == Some(r.storage))
                    || split_command(&values, r).is_some()
            })
            .map(|r| r.name.clone())
            .collect();
        let (ran, next_refused) = apply(p, &locals, &values, &pending, deadline)?;
        for r in &pending {
            refused.remove(&r.name);
        }
        refused.extend(next_refused);
        pending.retain(|r| !resolved.contains(&r.name));
        if !ran {
            break;
        }
        warnings.truncate(loaded);
        decompile(p, &mut warnings)?;
        locals = map_entries(&check("print map", p.run("print map", deadline)?)?);
        values = merged_values(p, &locals, deadline)?;
    }
    // ATL-5.8: every op's instruction, so that each line of the C carries the addresses it prints.
    let raw = check("print raw", p.run("print raw", deadline)?)?;
    let out = p.run("print C xml", deadline)?;
    let tokens = tokens_of(&out, &raw).ok_or_else(|| Failure::Unexpected {
        command: "print C xml".into(),
        output: out.clone(),
    })?;
    let ops = op_addresses(&raw).into_values().collect();
    let (mut renamed, mut retyped, mut unapplied) = outcome(&locals, &rest, &refused, &tokens);
    for r in renames.iter().filter(|r| mapped.contains(&r.name)) {
        if locals.iter().any(|e| e.name == r.name) {
            renamed.insert(r.name.clone());
            retyped.insert(r.name.clone());
        } else {
            unapplied.push(format!(
                "{}: decomp took `map addr` at {} and keeps no local of that name",
                r.name, r.storage
            ));
        }
    }
    let clean = clean
        && match untouched {
            Some(before) => forget_names(p, address, told, before, deadline)
                .or_else(|_| made_anew(p, &name, address, by_address, told, deadline)),
            // A parameter told only its size keeps the type this reading gave it, for a caller to see.
            None => tell(p, told, deadline),
        }
        .is_ok();
    Ok(Reading {
        name,
        by_address,
        tokens,
        warnings,
        locals,
        renamed,
        retyped,
        unapplied,
        values,
        ops,
        clean,
    })
}

#[cfg(test)]
mod tests {
    use super::declared;

    /// The controls: a declarator with another identifier after the name, and a name decomp did
    /// not make.
    #[test]
    fn a_declaration_gives_the_name_it_declares() {
        for (line, name) in [
            ("int4 iRam0000000000401006;", "iRam0000000000401006"),
            (
                "xunknown1 axRam0000000000401006 [16];",
                "axRam0000000000401006",
            ),
            (
                "void (*pfRam0000000000401006)(int4);",
                "pfRam0000000000401006",
            ),
            ("int4 *state_8;", "state_8"),
            ("int4 (*paiState) [3];", "paiState"),
        ] {
            assert_eq!(Some(name), declared(line), "{line}");
        }
        assert_eq!(None, declared(";"));
    }
}
