// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The function entries held to the measurement: the name's NID, the return, a chosen arity
//! and the parameter list.

use super::*;

/// Why a spelling with `restrict` is not sized, and how to spell it, where it has one: empty
/// otherwise. FreeBSD 11's pages spell `struct stat * restrict`; names/ never does
/// ([`atlas_shared::types::without_restrict`]).
pub fn restrict_hint(spelling: &str) -> String {
    if !atlas_shared::types::spells_restrict(spelling) {
        return String::new();
    }
    format!(
        ". `restrict` is C99's and no C++ keyword, and the headers are included from C++ too: \
         spell it {:?}, the pointer passed the same",
        atlas_shared::types::without_restrict(spelling)
    )
}

/// Type name → measured size, for the structures this file binds, so a parameter typed with a
/// structure by value can be sized.
pub fn structures_by_size(names: &Map<String, Value>, measured: &Value) -> BTreeMap<String, u64> {
    let sets = constant_set_sizes(names);
    items(names, "structures")
        .iter()
        .filter_map(|s| {
            let size = structure_size(s, measured, &sets)?;
            Some((s.get("structure")?.as_str()?.to_string(), size))
        })
        .collect()
}

/// The types this file declares, by name, with their sizes: each structure it binds by its
/// measured size ([`structures_by_size`]), and each constant set by the base it records
/// (decision-24, [`crate::constant_sets::base_of`]), so a parameter, a field or a return spelling
/// either can be sized.
pub fn structure_sizes(names: &Map<String, Value>, measured: &Value) -> Sizes {
    Sizes {
        structures: structures_by_size(names, measured),
        ..constant_set_sizes(names)
    }
}

/// The constant sets alone of [`structure_sizes`]: what sizes a structure's field, which holds no
/// structure by value.
pub fn constant_set_sizes(names: &Map<String, Value>) -> Sizes {
    let integers = crate::constant_sets::bases(names)
        .into_iter()
        .filter_map(|(set, base)| Some((set, crate::constant_sets::base_bits(&base)? / 8)))
        .collect();
    Sizes {
        structures: BTreeMap::new(),
        integers,
    }
}

/// The parameter of `params`, a list of `names`, that is integer argument `argument`
/// ([`place_of_argument`]). The structures are sized only where a type before it is no plain
/// integer or pointer: a chain of flows asks this of every callee.
pub fn param_of_argument<'a>(
    params: &'a [Value],
    argument: usize,
    names: &Map<String, Value>,
    measured: &Value,
) -> Option<&'a Value> {
    let plain = params.iter().take(argument + 1).all(|p| {
        let ty = p["type"].as_str().unwrap_or("");
        passing(ty, &BTreeMap::<String, u64>::new()) == Some(Passing::Integer)
    });
    if plain {
        return params.get(argument);
    }
    params.get(place_of_argument(
        params,
        argument,
        &structure_sizes(names, measured),
    ))
}

/// The codes of [`check`]'s faults that say a part of an entry is not given yet (its step is not
/// done), not that what is given contradicts the measurement: a return type, a parameter's type.
pub const NOT_GIVEN_YET: &[&str] = &["missing-returns", "missing-type"];

/// Whether a fault of `code` says only that a part is not given yet ([`NOT_GIVEN_YET`]).
pub fn not_given_yet(code: &str) -> bool {
    NOT_GIVEN_YET.contains(&code)
}

/// Why an entry needs a return type: it is a choice either way, and where the measurement
/// establishes the return's width (`record`), that width bounds the type chosen.
fn missing_returns(record: Option<&Function>) -> String {
    let held = record.map_or_else(
        || "no measurement here establishes its width".to_string(),
        super::types::held_return,
    );
    format!(
        "a return type is required. ⚠ The type is a choice, and the generated header says so; \
         {held}. Leaving it out would make the generator choose instead"
    )
}

pub(super) fn check_functions(
    f: &mut Faults,
    names: &Map<String, Value>,
    measured: &Value,
    sizes: &Sizes,
) {
    let mut seen = BTreeSet::new();
    for (i, whole) in items(names, "functions").iter().enumerate() {
        let (Some(entry), Some(name)) = (
            whole.as_object(),
            whole.get("function").and_then(Value::as_str),
        ) else {
            f.add(
                format!("functions[{i}]"),
                "bad-entry",
                "a function entry begins `- function: \"<name>\"`",
            );
            continue;
        };
        let at = format!("functions.{name}");
        f.unknown_keys(&at, entry, FUNCTION_KEYS, "a function entry");
        if !seen.insert(name) {
            f.add(&at, "duplicate", format!("{name} is named twice"));
        }
        if !is_ident(name) {
            f.add(&at, "bad-name", format!("{name:?} is not a C identifier"));
        }
        if !is_sony_api(name) && console_runs(entry).is_empty() {
            f.add(
                &at,
                "not-sce",
                format!(
                    "{name} has no sce prefix: a name FreeBSD's libc declares is declared by libc, \
                     not here (decision-17), and Sony's own is declared only after a console run, \
                     a console-run source for the function (decision-19)"
                ),
            );
        }
        // ⚠ The link between a name and a measurement is a hash, not a lookup. This is also what
        // makes `unmeasured: true` honest: it says "this NID is not in the measurements", not "I
        // could not find it".
        let nid = is_ident(name).then(|| nid(name));
        let record = nid
            .as_deref()
            .and_then(|n| measured["functions"].get(n))
            .filter(|r| r.is_object())
            .map(|r| r.function().into_owned());
        match entry.get("returns").and_then(Value::as_str) {
            Some(r) if !r.trim().is_empty() => {
                if prototype_type_size(r, sizes).is_none() && r.trim() != "void" {
                    f.add(
                        format!("{at}.returns"),
                        "unknown-type",
                        signature_fault(r).unwrap_or_else(|| {
                            format!(
                                "{r:?} is not a type this tool can size, so nothing can check it"
                            )
                        }),
                    );
                }
            }
            _ => f.add(
                format!("{at}.returns"),
                "missing-returns",
                missing_returns(record.as_ref()),
            ),
        }

        let shown = nid.as_deref().unwrap_or("no NID");
        if entry.get("unmeasured") == Some(&Value::Bool(true)) {
            if record.is_some() {
                f.add(
                    &at,
                    "unmeasured-but-measured",
                    format!(
                        "marked unmeasured, but {shown} is in the measurements: remove the mark, or \
                         the header will make no claim about a function that was in fact measured"
                    ),
                );
            }
            if entry.contains_key("params") {
                f.add(
                    format!("{at}.params"),
                    "params-without-arity",
                    "an unmeasured function may not carry parameters: the generated prototype is \
                     sceFoo(), which makes no claim about arguments at all",
                );
            }
            check_arity(f, &at, entry, None);
            continue;
        }
        let Some(record) = record else {
            f.add(
                &at,
                "not-measured",
                format!(
                    "nothing in the measurements is {shown}, the NID of this name. Either the name \
                     is misspelled, or it belongs to another library, or it is genuinely \
                     unmeasured and must say so with `unmeasured: true`"
                ),
            );
            continue;
        };
        // ps4-abi ABI-97: a return type is a choice only where nothing measured its width (ps4-abi decision-14).
        if let Some(why) = return_disagreement(whole, &record, sizes) {
            f.add(
                format!("{at}.returns"),
                "returns-not-the-measured-width",
                format!(
                    "{why}. A return type whose width the measurement establishes is held to \
                     it, as a declaration from the measurement alone is (decision-14)"
                ),
            );
        }
        check_arity(f, &at, entry, Some(&record));
        check_params(f, &at, entry, &record, sizes);
    }
}

/// A chosen arity (ps4-abi decision-39): `{value, sources}`, the value within what `record` measures, on a
/// fixed list. Its sources are [`check_provenance`]'s, and the list's length [`not_exact`]'s.
pub(super) fn check_arity(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    record: Option<&Function>,
) {
    let Some(arity) = entry.get("arity") else {
        return;
    };
    let here = format!("{at}.arity");
    let Some(obj) = arity.as_object() else {
        f.add(
            &here,
            "bad-arity",
            "arity is {\"value\": N, \"sources\": [...]}: a number a person chose, with its \
             source (decision-39)",
        );
        return;
    };
    f.unknown_keys(&here, obj, ARITY_KEYS, "a chosen arity");
    let Some(n) = obj.get("value").and_then(Value::as_u64) else {
        f.add(
            &here,
            "bad-arity",
            "arity's value is a whole number of integer arguments (decision-39)",
        );
        return;
    };
    if entry.get("variadic") == Some(&Value::Bool(true)) {
        f.add(&here, "arity-of-a-variadic", ARITY_OF_A_VARIADIC);
    }
    if !entry.contains_key("params") {
        f.add(
            &here,
            "arity-without-params",
            format!(
                "the arity {n} declares the list names/ gives, and this entry gives none: list \
                 its {n} parameter(s), or leave the arity out"
            ),
        );
    }
    let Some(record) = record else {
        f.add(
            &here,
            "arity-unmeasured",
            "nothing measured this function, so nothing bounds an arity chosen for it: a choice \
             is made within what is measured (decision-39)",
        );
        return;
    };
    let choices = arity_choices(record);
    if !choices.contains(&n) {
        f.add(
            &here,
            "arity-outside-the-bounds",
            format!(
                "{n} lies outside what is measured, {}{} (at most {MAX_INTEGER_ARITY} in \
                 registers): a bound believed wrong is a measurement to fix, not a choice to \
                 override (decision-39)",
                bounds_phrase_for(n, record),
                past_the_stack(n, record)
            ),
        );
        let bound = floor_of(record, "arity")
            .filter(|floor| n < *floor)
            .map(|floor| (floor, true))
            .or_else(|| {
                // A ceiling of six is the registers full: past it the stack's bound holds.
                ceiling_of(record, "arity")
                    .filter(|ceiling| *ceiling < MAX_INTEGER_ARITY && n > *ceiling)
                    .map(|ceiling| (ceiling, false))
            });
        // Past the registers it is the stack ceiling, where one is measured, that n contradicts.
        let stack = ceiling_of(record, "stack_arity")
            .filter(|ceiling| n > MAX_INTEGER_ARITY && stack_arguments(n, 0) > *ceiling);
        f.0.last_mut().expect("fault just added").arguments = bound
            .map(|(measured, minimum)| ArgumentConflict {
                class: "integer",
                entered: n,
                measured,
                minimum,
            })
            .or(stack.map(|measured| ArgumentConflict {
                class: "stack",
                entered: stack_arguments(n, 0),
                measured,
                minimum: false,
            }));
    }
}

/// Why an arity `n` past the registers is refused where no measured ceiling refuses it: it is past
/// what the measurement watches of the stack ([`MAX_STACK_ARITY`]). Said after
/// [`bounds_phrase_for`]; empty otherwise.
pub fn past_the_stack(n: u64, record: &impl FunctionRecord) -> String {
    if n > MAX_INTEGER_ARITY + MAX_STACK_ARITY
        && ceiling_of(&record.function(), "stack_arity").is_none()
    {
        format!(", of which the measurement can see {MAX_STACK_ARITY} at most")
    } else {
        String::new()
    }
}

/// Why `variadic: true` contradicts what `record` measures, as [`check`]'s code and sentence; `None`
/// where the function is measured variadic. The one rule for the check and for the edit that
/// declares it.
pub fn variadic_refusal(record: &Function) -> Option<(&'static str, &'static str)> {
    match record.variadic.as_ref().map(|v| v.value) {
        Some(true) => None,
        Some(false) => Some((
            "declared-variadic-measured-fixed",
            "the prologue does not spill all eight of xmm0..xmm7 behind a test of %al, so nothing \
             measured says this function is variadic",
        )),
        None => Some((
            "declared-variadic-unmeasured",
            "no verdict on variadic was measured for this function, so declaring the ellipsis is a \
             claim nothing supports. ABI-6 reads the prologue",
        )),
    }
}

/// Why a variadic function needs a fixed parameter: C writes the ellipsis after one, and the
/// generator would write an empty list as `(void)`.
const VARIADIC_WITHOUT_PARAMS: &str =
    "`variadic: true` says where the ellipsis goes, which needs the fixed parameters before it, at \
     least one. Without params the declaration is sceFoo(), which already claims nothing";

/// Why a function declared variadic takes no chosen arity.
pub const ARITY_OF_A_VARIADIC: &str =
    "a chosen arity fixes a list, and a variadic function's has no fixed number: its ceiling \
     counts the variable arguments too";

/// How many fixed parameters `entry` gives before the ellipsis, where it declares variadic a
/// function `record` measures so and lists one at least: the count its declaration writes. The
/// measured floor counts the register save area and the ceiling the variable arguments, so
/// neither says how many are fixed. `None` for every other entry.
pub fn fixed_before_ellipsis(entry: &Value, record: &impl FunctionRecord) -> Option<u64> {
    if entry["variadic"] != true || variadic_refusal(&record.function()).is_some() {
        return None;
    }
    let count = entry["params"].as_array()?.len() as u64;
    (count > 0).then_some(count)
}

pub(super) fn check_params(
    f: &mut Faults,
    at: &str,
    entry: &Map<String, Value>,
    record: &Function,
    sizes: &Sizes,
) {
    let measured_variadic = record.variadic.as_ref().map(|v| v.value);
    let declared_variadic = entry.get("variadic") == Some(&Value::Bool(true));
    let has_params = entry.contains_key("params");
    // ⚠ A variadic function declared as fixed, or the reverse, is an ABI mismatch no compiler
    // warning catches: the caller sets %al for one and not the other.
    if measured_variadic == Some(true) && has_params && !declared_variadic {
        f.add(
            format!("{at}.variadic"),
            "measured-variadic-declared-fixed",
            "the prologue spills all eight of xmm0..xmm7 behind a test of %al, so this function is \
             variadic. A fixed parameter list for it is an ABI mismatch nothing warns about; \
             declare `variadic: true` (the edit `variadic`) and the generator emits the ellipsis",
        );
    }
    if declared_variadic {
        if let Some((code, why)) = variadic_refusal(record) {
            f.add(format!("{at}.variadic"), code, why);
        }
        if !has_params || entry["params"].as_array().is_some_and(Vec::is_empty) {
            f.add(
                format!("{at}.variadic"),
                "variadic-without-params",
                VARIADIC_WITHOUT_PARAMS,
            );
        }
    }
    let floor = floor_of(record, "arity");
    let ceiling = ceiling_of(record, "arity");
    let Some(params) = entry.get("params") else {
        return;
    };
    let Some(params) = params.as_array() else {
        f.add(
            format!("{at}.params"),
            "bad-entry",
            "params is a list of {name, type}",
        );
        return;
    };
    // A variadic function's fixed parameters are a reading, each with its source: neither bound
    // says how many they are, so a measurement with none refuses no list (owner, 2026-12-29).
    if floor.is_none() && ceiling.is_none() && declared_variadic && measured_variadic != Some(true)
    {
        f.add(
            format!("{at}.params"),
            "params-without-arity",
            "this function's record establishes no arity in either direction, so any parameter \
             list is a claim nothing measured. Leave params out and the header declares sceFoo(), \
             which claims nothing",
        );
        return;
    }
    if declared_variadic {
        // ⚠ For a variadic function the callee-side floor counts the register save area, which
        // stores rsi..r9 whether they carry arguments or not, so it bounds nothing about the fixed
        // parameters, and its ceiling counts the variable arguments too: only the ceiling holds.
        // The ceiling counts registers, so what it holds is those named in one; the rest are on the
        // stack, held to the stack's ceiling.
        let count = integer_positions(params, sizes).iter().flatten().count() as u64;
        let registers = count.min(MAX_INTEGER_ARITY);
        if let Some(ceiling) = ceiling.filter(|c| registers > *c) {
            f.add(
                format!("{at}.params"),
                "more-than-the-ceiling",
                format!(
                    "{count} integer parameters named where the measured ceiling is {ceiling}: no \
                     caller was seen passing more"
                ),
            );
            f.0.last_mut().expect("fault just added").arguments = Some(ArgumentConflict {
                class: "integer",
                entered: count,
                measured: ceiling,
                minimum: false,
            });
        }
        let stack = stack_arguments(count, 0);
        if let Some(ceiling) = ceiling_of(record, "stack_arity").filter(|c| stack > *c) {
            f.add(
                format!("{at}.params"),
                "more-stack-than-the-ceiling",
                format!(
                    "{stack} stack argument(s) named where the measured stack ceiling is \
                     {ceiling}: no caller was seen passing more"
                ),
            );
            f.0.last_mut().expect("fault just added").arguments = Some(ArgumentConflict {
                class: "stack",
                entered: stack,
                measured: ceiling,
                minimum: false,
            });
        }
    } else {
        // ps4-abi ABI-97: a fixed list is emitted only where the measurement fixes it (ps4-abi decision-14). A type
        // this tool cannot size is reported below, beside the parameter.
        // Option D: a bound not yet measured leaves the entry pending, declared sceFoo(); a count
        // outside a measured bound is a contradiction.
        let chosen = entry
            .get("arity")
            .and_then(model::read::<ChosenArity>)
            .map(|a| a.value);
        for (code, why, arguments) in
            super::types::not_exact_with_facts(params, chosen, record, sizes)
        {
            if is_pending(code) {
                f.wait(format!("{at}.params"), code, why);
            } else if code != "unknown-type" {
                f.add(format!("{at}.params"), code, why);
                f.0.last_mut().expect("fault just added").arguments = arguments;
            }
        }
    }
    let widths: BTreeMap<u64, u64> = record
        .widths
        .iter()
        .flatten()
        .map(|w| (w.position, w.bits))
        .collect();
    let classes: BTreeMap<u64, &str> = record
        .classes
        .iter()
        .flatten()
        .map(|c| (c.position, c.class.as_str()))
        .collect();
    // `position` in widths[] and classes[] is the integer register, which a float parameter before
    // it does not take (ps4-abi ABI-97); a stack argument has a record in neither.
    let registers = integer_positions(params, sizes);
    for (position, param) in params.iter().enumerate() {
        let here = format!("{at}.params[{position}]");
        let Some(param) = param.as_object() else {
            f.add(
                &here,
                "bad-entry",
                "a parameter is {\"name\": ..., \"type\": ...}",
            );
            continue;
        };
        f.unknown_keys(&here, param, PARAM_KEYS, "a parameter");
        // A parameter may go unnamed: C needs its type, not its name, and a name without a clean
        // source is left out rather than invented (ps4-abi decision-18).
        if let Some(name) = param
            .get("name")
            .filter(|n| !n.as_str().is_some_and(is_ident))
        {
            f.add(&here, "bad-name", format!("{name} is not a C identifier"));
        }
        let Some(spelling) = param
            .get("type")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        else {
            f.add(&here, "missing-type", "a parameter needs a type");
            continue;
        };
        let Some(size) = prototype_type_size(spelling, sizes) else {
            f.add(
                format!("{here}.type"),
                "unknown-type",
                signature_fault(spelling).unwrap_or_else(|| {
                    format!(
                        "{spelling:?} is not a type this tool can size, so it cannot be checked \
                         against the measured width. Spell it as a pointer, a standard type, or a \
                         structure this file declares{}",
                        restrict_hint(spelling)
                    )
                }),
            );
            continue;
        };
        let Some(register) = registers.get(position).copied().flatten() else {
            continue;
        };
        if let Some(&bits) = widths.get(&register) {
            if size.saturating_mul(8) < bits {
                f.add(
                    format!("{here}.type"),
                    "type-narrower-than-the-measured-width",
                    format!(
                        "{spelling:?} is {size} byte(s) and the measurement saw {bits} bits of this \
                         argument used. A use cannot be wider than the object it reads"
                    ),
                );
            }
        }
        match classes.get(&register).copied() {
            Some("pointer") if !is_address(spelling) => f.add(
                format!("{here}.type"),
                "type-not-a-pointer",
                format!(
                    "the measurement saw this argument used as an address, and {spelling:?} is not \
                     a pointer"
                ),
            ),
            Some("int") if is_address(spelling) => f.add(
                format!("{here}.type"),
                "type-is-a-pointer",
                format!(
                    "the measurement saw this argument used at a width narrower than its \
                     register, not as an address, and {spelling:?} is a pointer"
                ),
            ),
            _ => {}
        }
    }
}
