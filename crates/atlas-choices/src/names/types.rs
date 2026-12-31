// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Types: how a spelling is passed and sized, and what a fixed parameter list claims of the
//! measurement (ps4-abi decision-14, decision-39, ABI-97).

use super::*;
use crate::described::has_signature;

/// A choice's storage size, including the target scalar typedefs told to decomp.
/// Arrays, qualifiers, pointers and file-defined types retain the shared sizing rules.
pub fn type_size(spelling: &str, sizes: &(impl TypeSizes + ?Sized)) -> Option<u64> {
    let text = collapse(&without_qualifiers(spelling));
    if let Some((base, count)) = array(&text) {
        return type_size(base, sizes)?.checked_mul(count);
    }
    crate::described::scalar_size(&text).or_else(|| atlas_shared::types::type_size(spelling, sizes))
}

/// Whether a prototype's type is an address: a pointer, or a function pointer, which only a
/// prototype may spell (atl-107.71): a field, an object and a global are sized by [`type_size`],
/// which knows none.
pub fn is_address(spelling: &str) -> bool {
    if has_signature(spelling) {
        // Read whole: a signature cut short can end in a star of its own.
        crate::described::FunctionPointer::read(spelling).is_ok()
    } else {
        is_pointer(spelling)
    }
}

/// [`type_size`] of a type of a prototype, a function pointer's 8 bytes included.
pub fn prototype_type_size(spelling: &str, sizes: &(impl TypeSizes + ?Sized)) -> Option<u64> {
    if is_address(spelling) {
        Some(8)
    } else if has_signature(spelling) {
        None
    } else {
        type_size(spelling, sizes)
    }
}

/// Why a spelling with a signature is not sized; `None` for any other.
pub(super) fn signature_fault(spelling: &str) -> Option<String> {
    if !has_signature(spelling) {
        return None;
    }
    let why = crate::described::FunctionPointer::read(spelling).err()?;
    Some(format!("{spelling:?} is no function pointer: {why}"))
}

/// Whether `s` is a C identifier, as every name in a names file must be.
pub fn is_c_identifier(s: &str) -> bool {
    is_ident(s)
}

pub(super) fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// How the x86-64 System V ABI passes a parameter: in an integer register, in a vector register, or
/// as an aggregate, whose registers depend on its members' classes (ps4-abi ABI-97).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passing {
    /// A pointer or an integer: one of rdi..r9, then one stack eightbyte.
    Integer,
    /// A `float` or a `double`: one of xmm0..xmm7, then one stack eightbyte.
    Vector,
    /// A structure or an array passed by value. ⚠ Nothing here classifies its members, so nothing can
    /// say which registers it takes.
    Aggregate,
}

/// How a parameter of this spelling is passed, or `None` for a type this tool cannot size.
pub fn passing(spelling: &str, structures: &(impl TypeSizes + ?Sized)) -> Option<Passing> {
    if is_address(spelling) {
        return Some(Passing::Integer);
    }
    if has_signature(spelling) {
        return None;
    }
    let text = collapse(&without_qualifiers(spelling));
    if array(&text).is_some() {
        return type_size(&text, structures).map(|_| Passing::Aggregate);
    }
    if is_vector(&text) {
        return Some(Passing::Vector);
    }
    match SIZES.iter().find(|(name, _)| *name == text) {
        Some((_, None)) => None,
        Some(_) => Some(Passing::Integer),
        // decision-24: a constant set is a typedef of its base, an integer.
        None if crate::described::scalar_size(&text).is_some()
            || structures.integer(&text).is_some() =>
        {
            Some(Passing::Integer)
        }
        None => structures.structure(&text).map(|_| Passing::Aggregate),
    }
}

/// Whether a spelling is passed in a vector register: a `float` or a `double`, not through a
/// pointer. The one rule for a names entry ([`passing`]) and for a FreeBSD page's parameters
/// (`freebsd_compare::integer_index`), so a float takes no integer position on either side.
pub fn is_vector(spelling: &str) -> bool {
    atlas_external::freebsd_compare::is_float(spelling)
}

/// Where [`passing`] puts a spelling, in the terms of the one integer-position rule
/// (`freebsd_compare::integer_index_of`, ps4-abi ABI-111): an aggregate or a type this tool cannot size has no
/// known place, and nothing after it has one either.
pub(super) fn place(
    spelling: &str,
    structures: &(impl TypeSizes + ?Sized),
) -> atlas_external::freebsd_compare::Place {
    use atlas_external::freebsd_compare::Place;
    match passing(spelling, structures) {
        Some(Passing::Integer) => Place::Integer,
        Some(Passing::Vector) => Place::Vector,
        Some(Passing::Aggregate) | None => Place::Unknown,
    }
}

/// The integer argument `position` is, as an index into `types`, a parameter list's types in order,
/// by the rule a FreeBSD page is read by too: the integer-class parameters counted alone, a vector
/// one taking no integer position, and none known from an aggregate on.
pub fn integer_index<'t>(
    types: impl IntoIterator<Item = &'t str>,
    position: usize,
    structures: &(impl TypeSizes + ?Sized),
) -> Option<usize> {
    atlas_external::freebsd_compare::integer_index_of(
        types.into_iter().map(|t| place(t, structures)),
        position,
    )
}

/// A pending code of [`not_exact`] as a few words naming the bound it waits for, with the numbers
/// `record` holds: `no float ceiling`, `integer floor 2 ≠ ceiling 3`.
pub fn pending_phrase(code: &str, record: &impl FunctionRecord) -> String {
    let record = record.function();
    let record = record.as_ref();
    let shown = |v: Option<u64>| v.map_or_else(|| "none".to_string(), |v| v.to_string());
    let open = |key: &str, what: &str| {
        let floor = floor_of(record, key);
        let table = table_floor(record).filter(|_| key == "arity");
        format!(
            "{what} floor {}{} ≠ ceiling {}",
            shown(table.or(floor)),
            if table.is_some() {
                format!(
                    " (uncorroborated, {} without FreeBSD's table)",
                    shown(floor)
                )
            } else {
                String::new()
            },
            shown(ceiling_of(record, key))
        )
    };
    match code {
        "no-arity-ceiling" => "no integer ceiling".into(),
        "no-float-ceiling" => "no float ceiling".into(),
        "no-stack-ceiling" => "no stack ceiling".into(),
        "arity-not-exact" => open("arity", "integer"),
        "float-arity-not-exact" => open("float_arity", "float"),
        "stack-arity-not-exact" => open("stack_arity", "stack"),
        "variadic-not-measured" => "no variadic verdict".into(),
        other => other.into(),
    }
}

/// Whether a code of [`not_exact`] says the measurement has not yet fixed a list, rather than that
/// it contradicts it: the entry is pending, waiting for exact arity (ps4-abi ABI-97, option D).
pub fn is_pending(code: &str) -> bool {
    matches!(
        code,
        "no-arity-ceiling"
            | "no-float-ceiling"
            | "no-stack-ceiling"
            | "arity-not-exact"
            | "float-arity-not-exact"
            | "stack-arity-not-exact"
            | "variadic-not-measured"
    )
}

/// The integer arity a person chose for a function entry (ps4-abi decision-39): its `arity.value`, whether
/// or not [`check`] accepts it.
pub fn chosen_arity(entry: &Value) -> Option<u64> {
    model::read::<ChosenArity>(&entry["arity"]).map(|a| a.value)
}

/// The bounds `record` measures of `key`: `arity`, `float_arity` or `stack_arity`.
pub fn bounds_of<'r>(record: &'r Function, key: &str) -> Option<&'r Bounds> {
    match key {
        "arity" => record.arity.as_ref(),
        "float_arity" => record.float_arity.as_ref(),
        "stack_arity" => record.stack_arity.as_ref(),
        _ => None,
    }
}

/// The floor of `key` a choice is held to (decision-8), the one rule for what is offered, refused
/// and declared (atl-107.82): the floor `record` measures, and of the integer arguments only as much
/// of it as the function's own code or a corroborated syscall number gives
/// ([`crate::measured::corroborated_floor`], ps4-abi decision-28). What only FreeBSD's row for the
/// same number gives is [`table_floor`].
pub fn floor_of(record: &Function, key: &str) -> Option<u64> {
    if key == "arity" {
        return crate::measured::corroborated_floor(record);
    }
    bounds_of(record, key)?.floor.as_ref().map(|f| f.value)
}

/// The recorded integer floor where it is higher than the one that holds ([`floor_of`]): FreeBSD's
/// syscall table gives it for a number the function uses and nothing corroborates that the number
/// is the same call here (ps4-abi decision-28).
pub fn table_floor(record: &Function) -> Option<u64> {
    let recorded = record.arity.as_ref()?.floor.as_ref()?.value;
    (floor_of(record, "arity") < Some(recorded)).then_some(recorded)
}

/// What a reader is told beside the integer bounds of a floor that does not hold
/// ([`table_floor`]), in brackets; empty where there is none.
pub fn table_floor_words(record: &Function) -> String {
    table_floor(record).map_or_else(String::new, |n| {
        format!(
            " (FreeBSD's syscall table gives {n} for the same syscall number, and nothing \
             corroborates it)"
        )
    })
}

/// The ceiling `record` measures of `key`, as [`floor_of`] reads a floor: a separate fact, on its
/// own basis, never folded into the floor.
pub(super) fn ceiling_of(record: &Function, key: &str) -> Option<u64> {
    bounds_of(record, key)?.ceiling.as_ref().map(|c| c.value)
}

/// How many arguments go on the stack where `integers` are of the integer class and `vectors` are
/// floats: each class past its own registers, one eightbyte each. A float takes no integer
/// register, so it never moves an integer argument to the stack.
pub fn stack_arguments(integers: u64, vectors: u64) -> u64 {
    integers.saturating_sub(MAX_INTEGER_ARITY) + vectors.saturating_sub(MAX_FLOAT_ARITY)
}

/// The integer arities a person may choose for the function `record` measures (ps4-abi decision-39): its
/// floor to its ceiling, 0 where no floor was measured. The floor is [`floor_of`]'s, which
/// `fewer-than-the-floor` reads too: never one only FreeBSD's syscall table gives (atl-107.82).
/// Those two count registers, so where no ceiling
/// below [`MAX_INTEGER_ARITY`] is measured the arity goes on over the stack (atl-107.57): up to the
/// measured stack ceiling, or [`MAX_STACK_ARITY`] where none is.
pub fn arity_choices(record: &impl FunctionRecord) -> std::ops::RangeInclusive<u64> {
    let record = record.function();
    let floor = floor_of(&record, "arity").unwrap_or(0);
    let ceiling = match ceiling_of(&record, "arity") {
        Some(c) if c < MAX_INTEGER_ARITY => c,
        _ => {
            MAX_INTEGER_ARITY
                + ceiling_of(&record, "stack_arity")
                    .unwrap_or(MAX_STACK_ARITY)
                    .min(MAX_STACK_ARITY)
        }
    };
    floor..=ceiling
}

/// What `record` measures of the stack arguments, as the text of an arity above six says it beside
/// the choice: the bounds, or that nothing was measured and only the choice's source says it.
pub fn stack_basis(record: &impl FunctionRecord) -> String {
    let record = record.function();
    let floor = floor_of(&record, "stack_arity");
    let ceiling = ceiling_of(&record, "stack_arity");
    match (floor, ceiling) {
        (None, None) => "nothing measured its stack arguments".into(),
        (None, Some(c)) => format!("its callers pass at most {c} on the stack"),
        (Some(f), None) => {
            format!("it reads at least {f} on the stack, and no caller bounds the most")
        }
        (Some(f), Some(c)) if f == c => format!("the measurement shows {c} on the stack"),
        (Some(f), Some(c)) => format!("the measurement shows from {f} to {c} on the stack"),
    }
}

/// [`bounds_phrase`] for the arity `n`: above six the stack's bounds too ([`stack_basis`]), which
/// the integer ones, counting registers, say nothing of.
pub fn bounds_phrase_for(n: u64, record: &impl FunctionRecord) -> String {
    let registers = bounds_phrase(record);
    if n > MAX_INTEGER_ARITY {
        format!("{registers} in registers; {}", stack_basis(record))
    } else {
        registers
    }
}

/// The arity `entry` chose where it settles the list (ps4-abi decision-39): within [`arity_choices`] and
/// backed by a source of [`ARITY_KINDS`]. What progress counts as settled by a person.
pub fn settled_arity(entry: &Value, record: &impl FunctionRecord) -> Option<u64> {
    let n = chosen_arity(entry)?;
    (arity_choices(record).contains(&n) && backed_parts("arity", &entry["arity"]).contains("arity"))
        .then_some(n)
}

/// What a parameter list settles beside the arity a person chose (decision-15, extending ps4-abi
/// decision-39): the float count, 0, and the stack count, as a person's part and never a
/// measurement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ListSettles {
    /// No float argument: the float ceiling 0.
    pub float: bool,
    /// The stack arguments are those past the registers ([`stack_arguments`]): none with six
    /// integer parameters or fewer.
    pub stack: bool,
}

/// What `params`, a fixed list, settles with `chosen`, the arity a person chose (orbatlas decision-15): a
/// list of `chosen` parameters, at least one, each typed with a source and each type of the
/// integer class as [`passing`] classifies it (a pointer, or a scalar of atlas-shared's sizes that
/// is not a float), says there is no float argument, and that the stack holds the parameters from
/// the seventh on and no other. An arity above six says of itself how many integer arguments are on
/// the stack, so a list of that many beside floats, each type sourced, settles the stack too, and
/// leaves the float count to the measurement (atl-107.57). Otherwise a float, and always a
/// `long double`, an aggregate, a type this tool cannot size or a type no source backs, settles
/// nothing. An empty list settles both where the arity chosen is 0 (ATL-78,
/// decision-15 amended: the person's reading that the function takes no argument is evidence of
/// every kind), and nothing otherwise: a `(void)` with no arity chosen stays a measurement's
/// claim (ps4-abi decision-14).
pub fn list_settles(
    params: &[Value],
    chosen: Option<u64>,
    structures: &(impl TypeSizes + ?Sized),
) -> ListSettles {
    let Some(n) = chosen else {
        return ListSettles::default();
    };
    let (mut integers, mut vectors) = (0u64, 0u64);
    for p in params {
        match passing(p["type"].as_str().unwrap_or(""), structures) {
            Some(Passing::Integer) => integers += 1,
            Some(Passing::Vector) => vectors += 1,
            _ => return ListSettles::default(),
        }
        if !backed_parts("param", p).contains("type") {
            return ListSettles::default();
        }
    }
    ListSettles {
        float: integers == n && vectors == 0,
        stack: integers == n && (vectors == 0 || n > MAX_INTEGER_ARITY),
    }
}

/// Whether `record` measures the function taking no argument of any kind: its integer, float and
/// stack ceilings each 0, and no floor above them, one only FreeBSD's table gives among them. What
/// `(void)` rests on with no count chosen (ATL-76); an integer count measured 0 beside a float or
/// stack count left open is a count a person chooses (ATL-78 follow-up), as check holds the list to
/// it ([`not_exact`]).
pub fn measured_none(record: &impl FunctionRecord) -> bool {
    let record = record.function();
    table_floor(&record).is_none()
        && ["arity", "float_arity", "stack_arity"]
            .into_iter()
            .all(|key| {
                ceiling_of(&record, key) == Some(0) && floor_of(&record, key).unwrap_or(0) == 0
            })
}

/// The float or stack arguments `record` measures the function using, which no argument at all
/// contradicts (ATL-78): `the measured float floor 1`, as a refusal of `(void)` names it.
pub fn arguments_seen(record: &impl FunctionRecord) -> Option<String> {
    let record = record.function();
    [("float_arity", "float"), ("stack_arity", "stack")]
        .into_iter()
        .find_map(|(key, what)| {
            floor_of(&record, key)
                .filter(|f| *f > 0)
                .map(|f| format!("the measured {what} floor {f}"))
        })
}

/// What `entry`'s parameter list settles where its arity is settled ([`settled_arity`]) and it is
/// not variadic: [`list_settles`] as progress counts it.
pub fn settled_list(
    entry: &Value,
    record: &impl FunctionRecord,
    structures: &(impl TypeSizes + ?Sized),
) -> ListSettles {
    match entry["params"].as_array() {
        Some(params) if entry["variadic"] != true => {
            list_settles(params, settled_arity(entry, record), structures)
        }
        _ => ListSettles::default(),
    }
}

/// `floor 2 .. ceiling 3`, `no floor .. ceiling 3`: the integer bounds of `record` a choice is held
/// to, as the header and a refusal say them, and after them the floor that does not hold
/// ([`table_floor_words`]).
pub fn bounds_phrase(record: &impl FunctionRecord) -> String {
    let record = record.function();
    let bound = |b: &str| {
        let v = match b {
            "floor" => floor_of(&record, "arity"),
            _ => ceiling_of(&record, "arity"),
        };
        v.map_or_else(|| format!("no {b}"), |v| format!("{b} {v}"))
    };
    format!(
        "{} .. {}{}",
        bound("floor"),
        bound("ceiling"),
        table_floor_words(&record)
    )
}

/// The integer argument each parameter of `params` is, by position in the list: below
/// [`MAX_INTEGER_ARITY`] its register, the `position` of `widths[]` and `classes[]`, and from there
/// on a stack argument, of which neither records anything. `None` for a parameter passed otherwise, and for every
/// parameter from an aggregate on, by the rule of [`integer_index`] (ps4-abi ABI-111).
pub fn integer_positions(
    params: &[Value],
    structures: &(impl TypeSizes + ?Sized),
) -> Vec<Option<u64>> {
    let types: Vec<&str> = params
        .iter()
        .map(|p| p["type"].as_str().unwrap_or(""))
        .collect();
    (0..params.len())
        .map(|i| {
            (0..params.len())
                .find(|&n| integer_index(types.iter().copied(), n, structures) == Some(i))
                .map(|n| n as u64)
        })
        .collect()
}

/// The integer argument each parameter of `params` is, for a person's edits: the numbers of
/// [`integer_positions`] as far as it knows them, and from the first type whose place is not known
/// (an aggregate, one the check cannot size) on, each parameter that is no float counted on as one
/// integer. `None` for a float, which takes no integer register, so after one an argument's number
/// is not its place in the list.
pub fn argument_numbers(
    params: &[Value],
    structures: &(impl TypeSizes + ?Sized),
) -> Vec<Option<usize>> {
    let mut next = 0;
    integer_positions(params, structures)
        .into_iter()
        .zip(params)
        .map(|(known, p)| {
            let number = match known {
                Some(n) => n as usize,
                None if is_vector(p["type"].as_str().unwrap_or("")) => return None,
                None => next,
            };
            next = number + 1;
            Some(number)
        })
        .collect()
}

/// The place in the list `params` of integer argument `argument` ([`argument_numbers`]): of one the
/// list does not hold yet, where it would come after those it holds.
pub fn place_of_argument(
    params: &[Value],
    argument: usize,
    structures: &(impl TypeSizes + ?Sized),
) -> usize {
    let numbers = argument_numbers(params, structures);
    numbers
        .iter()
        .position(|n| *n == Some(argument))
        .unwrap_or_else(|| params.len() + argument - numbers.iter().flatten().count())
}

/// The integer argument the parameter at `place` in the list `params` is, or would be where the
/// list does not reach it yet; `None` for a float ([`argument_numbers`]).
pub fn argument_at_place(
    params: &[Value],
    place: usize,
    structures: &(impl TypeSizes + ?Sized),
) -> Option<usize> {
    let numbers = argument_numbers(params, structures);
    match numbers.get(place) {
        Some(n) => *n,
        None => Some(numbers.iter().flatten().count() + place - params.len()),
    }
}

/// Every way a fixed parameter list — `params` of a function not declared variadic, `[]` for
/// `(void)` — claims more than `record` measures, as a code and a sentence; empty when the
/// measurement fixes it (ps4-abi decision-14's conditions, ABI-97). The integer floor, taken as FreeBSD's
/// syscall table corroborates it (ps4-abi decision-28), equals the ceiling or the ceiling is 0; the float and
/// the stack arguments are bounded the same way; the function is measured not to be variadic; and
/// every parameter's type is passed in the registers those counts are of. A parameter's type this
/// tool cannot size is `unknown-type`.
///
/// `chosen` is the integer arity a person chose within the measured bounds (ps4-abi decision-39,
/// [`chosen_arity`]): it settles what the integer floor and ceiling leave open, and a list of
/// another number of integer parameters contradicts it. The bounds still hold: a count outside them
/// is refused as before, and [`check`] refuses a chosen value outside them. With it, a list of
/// integer-class types, each sourced, settles the float and the stack count (decision-15,
/// [`list_settles`]); a measured float or stack bound still contradicts a count outside it.
pub fn not_exact(
    params: &[Value],
    chosen: Option<u64>,
    record: &impl FunctionRecord,
    structures: &(impl TypeSizes + ?Sized),
) -> Vec<(&'static str, String)> {
    not_exact_with_facts(params, chosen, record, structures)
        .into_iter()
        .map(|(code, why, _)| (code, why))
        .collect()
}

/// The diagnostic and its count facts come from the same classification and bound comparison.
pub(super) fn not_exact_with_facts(
    params: &[Value],
    chosen: Option<u64>,
    record: &impl FunctionRecord,
    structures: &(impl TypeSizes + ?Sized),
) -> Vec<(&'static str, String, Option<ArgumentConflict>)> {
    let record = record.function();
    let record = record.as_ref();
    let mut out = Vec::new();
    let (mut ints, mut vectors) = (0u64, 0u64);
    for (i, p) in params.iter().enumerate() {
        let spelling = p["type"].as_str().unwrap_or("");
        match passing(spelling, structures) {
            Some(Passing::Integer) => ints += 1,
            Some(Passing::Vector) => vectors += 1,
            Some(Passing::Aggregate) => out.push((
                "by-value-aggregate",
                format!(
                    "parameter {i} is {spelling:?}, an aggregate passed by value: which registers \
                     it takes depends on its members' classes, which nothing here classifies, so \
                     no parameter after it has a known place. Pass it by pointer, or leave params \
                     out"
                ),
                None,
            )),
            None => out.push((
                "unknown-type",
                format!(
                    "parameter {i} is {spelling:?}, which this tool cannot size{}",
                    restrict_hint(spelling)
                ),
                None,
            )),
        }
    }
    if record.variadic.is_none() {
        out.push((
            "variadic-not-measured",
            "nothing measured whether this function is variadic, so a fixed parameter list is a \
             claim nothing supports (ABI-6 reads the prologue)"
                .into(),
            None,
        ));
    }
    if let Some(n) = chosen.filter(|n| *n != ints) {
        out.push((
            "not-the-chosen-arity",
            format!(
                "{ints} integer parameter(s) listed where the arity chosen is {n}: the list has as \
                 many integer parameters as the arity a person chose (decision-39)"
            ),
            None,
        ));
    }
    let list = list_settles(params, chosen, structures);
    let stack = stack_arguments(ints, vectors);
    let kinds = [
        ("arity", "integer", ints.min(MAX_INTEGER_ARITY), true),
        ("float_arity", "float", vectors.min(MAX_FLOAT_ARITY), false),
        ("stack_arity", "stack", stack, false),
    ];
    for (key, what, count, integer) in kinds {
        let floor = floor_of(record, key);
        // A floor only FreeBSD's table gives holds no count, and leaves the list open where it
        // is above the ceiling too: nothing says which of the two is wrong.
        let table = table_floor(record).filter(|_| integer);
        let above = table.is_some_and(|t| Some(t) > ceiling_of(record, key));
        // A floor holds whether or not a ceiling was measured: a count below it contradicts.
        if let Some(floor) = floor.filter(|f| count < *f) {
            out.push((
                match what {
                    "integer" => "fewer-than-the-floor",
                    "float" => "fewer-floats-than-the-floor",
                    _ => "fewer-stack-than-the-floor",
                },
                format!(
                    "{count} {what} argument(s) declared where the measured {what} floor is \
                     {floor}: the function was seen using {floor}"
                ),
                Some(ArgumentConflict {
                    class: what,
                    entered: count,
                    measured: floor,
                    minimum: true,
                }),
            ));
        }
        // ps4-abi decision-39: a chosen arity settles what the integer bounds leave open; with a
        // sourced list of integer-class types, the float and stack bounds too (orbatlas decision-15).
        let settled = match key {
            "arity" => chosen.is_some(),
            "float_arity" => list.float,
            _ => list.stack,
        };
        let Some(ceiling) = ceiling_of(record, key) else {
            if settled {
                continue;
            }
            out.push((
                match what {
                    "integer" => "no-arity-ceiling",
                    "float" => "no-float-ceiling",
                    _ => "no-stack-ceiling",
                },
                format!(
                    "no {what} ceiling was measured, so nothing bounds how many {what} arguments \
                     this function takes, and a fixed parameter list would claim a number nothing measured. \
                     Until it is measured the header declares sceFoo(), which claims nothing{}",
                    if integer {
                        ""
                    } else {
                        ", unless a person chooses the arity and types every parameter, with a \
                         source, as an integer or a pointer (orbatlas decision-15)"
                    }
                ),
                None,
            ));
            continue;
        };
        if count > ceiling {
            out.push((
                match what {
                    "integer" => "more-than-the-ceiling",
                    "float" => "more-floats-than-the-ceiling",
                    _ => "more-stack-than-the-ceiling",
                },
                format!(
                    "{count} {what} argument(s) declared where the measured {what} ceiling is \
                     {ceiling}: no caller was seen passing more"
                ),
                Some(ArgumentConflict {
                    class: what,
                    entered: count,
                    measured: ceiling,
                    minimum: false,
                }),
            ));
        }
        if let (true, false, Some(table)) = (above, settled, table) {
            out.push((
                "arity-not-exact",
                format!(
                    "FreeBSD's syscall table gives {table} for the same syscall number, which \
                     nothing corroborates (decision-28), above a ceiling of {ceiling} {what} \
                     argument(s): nothing says which of the two is wrong, and a fixed parameter \
                     list claims one of them"
                ),
                None,
            ));
        } else if ceiling > 0 && floor != Some(ceiling) && !settled {
            let floor_text = match (floor, table) {
                (None, _) => "no floor".to_string(),
                (Some(e), Some(f)) => format!(
                    "a floor of {f}, of which only {e} stands without FreeBSD's syscall table \
                     uncorroborated (decision-28),"
                ),
                (Some(f), None) => format!("a floor of {f}"),
            };
            out.push((
                match what {
                    "integer" => "arity-not-exact",
                    "float" => "float-arity-not-exact",
                    _ => "stack-arity-not-exact",
                },
                format!(
                    "{floor_text} and a ceiling of {ceiling} {what} argument(s): the number lies \
                     between them, and a fixed parameter list claims one of them"
                ),
                None,
            ));
        }
    }
    out
}

/// A measured return, as far as it fixes the return type: an address, or a width in bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasuredReturn {
    Address,
    Bits(u64),
}

/// The callers a refusal names before it counts the rest.
const READERS_NAMED: usize = 3;

/// Whether `entry` declares that its function returns nothing.
fn declares_void(entry: &Value) -> bool {
    entry["returns"].as_str().map(str::trim) == Some("void")
}

/// Whether `record` measures SCE's error conversion, by [`atlas_external::freebsd_man::converts_errno`],
/// the one rule the manual states it by: the wrapper template, a forwarder of shape `errno-return`,
/// or the conversion found elsewhere. The value is then measured to be the function's result.
fn returns_errno(record: &Function) -> bool {
    atlas_external::freebsd_man::converts_errno(&serde_json::json!(record))
}

/// The most bits rax returns: no reading makes a type wider than it stand on a write of it.
const RAX_BITS: u64 = 64;

/// What a return type that departs from the measured write of rax claims in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadReturn {
    /// `void`: the write is no result (atl-107.55).
    Void,
    /// A type of `bits`, wider than the `written` bits: the run took one path, and another returns
    /// more (atl-107.81).
    Wider { bits: u64, written: u64 },
}

/// A return type that stands on a reading of the assembly, over the width the measurement alone
/// would give: what it claims, and that width's basis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnByReading {
    pub claim: ReadReturn,
    pub basis: String,
}

/// The width of the function's own last write of rax on the path its run took, and its basis, where
/// that write alone gives the return a width: no measured caller reads the result
/// ([`crate::measured::result_readers`]), and it is not SCE's error conversion ([`returns_errno`]),
/// which is measured to be the result. An instruction's width, never the return type's.
fn only_written(record: &Function) -> Option<(u64, String)> {
    if returns_errno(record) || !crate::measured::result_readers(record).is_empty() {
        return None;
    }
    match crate::measured::measured_return(record)? {
        (MeasuredReturn::Bits(bits), basis) => Some((bits, basis)),
        (MeasuredReturn::Address, _) => None,
    }
}

/// What the return type of `entry` claims over a mere write of rax ([`only_written`]): `void`
/// (atl-107.55), a write before the return that is no result, as the stack protector's load of its
/// guard; or a type wider than the write (atl-107.81), as where the path run returns NULL and
/// another an address. A `float` or a `double` is held by its size alike, and comes back in xmm0
/// ([`is_vector`]): what is said of it never compares it with the write. `None` for every other
/// type, a narrower one among them, and where a caller's read or the error conversion gives the
/// width.
fn over_the_write(
    entry: &Value,
    record: &Function,
    structures: &(impl TypeSizes + ?Sized),
) -> Option<ReturnByReading> {
    let (written, basis) = only_written(record)?;
    let claim = if declares_void(entry) {
        ReadReturn::Void
    } else {
        let bits = prototype_type_size(entry["returns"].as_str()?, structures)?.checked_mul(8)?;
        if bits <= written || bits > RAX_BITS {
            return None;
        }
        ReadReturn::Wider { bits, written }
    };
    Some(ReturnByReading { claim, basis })
}

/// What the return type of `entry` rests on where the measurement of `record` alone would give the
/// return another width: a reading of the assembly ([`read_in_the_code`]) over a mere write of rax
/// ([`over_the_write`]). The one rule for check, the generator, the constant sets and the app. `None`
/// where the type agrees with the measurement, where nothing establishes a width, and where the type
/// is refused ([`return_disagreement`]).
pub fn return_by_reading(
    entry: &Value,
    record: &impl FunctionRecord,
    structures: &(impl TypeSizes + ?Sized),
) -> Option<ReturnByReading> {
    if !read_in_the_code(entry, "returns") {
        return None;
    }
    over_the_write(entry, &record.function(), structures)
}

/// The width a return type of `record` is held to, in words, for a reader who gives one
/// (`missing-returns`).
pub(super) fn held_return(record: &Function) -> String {
    match crate::measured::measured_return(record) {
        Some((MeasuredReturn::Bits(bits), _)) if only_written(record).is_some() => format!(
            "the measured return is {bits} bits wide, the function's own write of rax, which no \
             measured caller reads: a wider type, or void, needs a source of kind {}",
            READING_KINDS.join(" or ")
        ),
        Some((MeasuredReturn::Bits(bits), _)) => {
            format!("the measured return is {bits} bits wide, and the type is held to that width")
        }
        Some((MeasuredReturn::Address, _)) => {
            "the measured return is an address, and the type is held to a pointer".to_string()
        }
        None => "no measurement here establishes its width".to_string(),
    }
}

/// Why the return type of `entry` contradicts the return `record` establishes (ps4-abi decision-14's rule,
/// the one the generator declares from the measurement alone by), or `None` where it agrees or
/// nothing establishes one (ps4-abi ABI-97), or the entry gives none. A `void` is refused wherever a
/// measured caller reads rax after the call; where none does, a `void` and a type wider than the
/// write stand on a reading of the assembly ([`return_by_reading`]).
pub fn return_disagreement(
    entry: &Value,
    record: &impl FunctionRecord,
    structures: &(impl TypeSizes + ?Sized),
) -> Option<String> {
    let spelling = entry["returns"].as_str().filter(|r| !r.trim().is_empty())?;
    let void = declares_void(entry);
    if void {
        let readers = crate::measured::result_readers(record);
        if !readers.is_empty() {
            let more = readers.len().saturating_sub(READERS_NAMED);
            return Some(format!(
                "{spelling:?} returns nothing, and {} measured call site(s) read rax after the \
                 call (ABI-28): {}{}",
                readers.len(),
                readers[..readers.len() - more].join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        // Asked before the width: the conversion is a result also where no width is established.
        if returns_errno(&record.function()) {
            return Some(format!(
                "{spelling:?} returns nothing, and on failure it returns 0x80020000 | errno, \
                 which is a result, so no reading makes it void"
            ));
        }
    }
    if return_by_reading(entry, record, structures).is_some() {
        return None;
    }
    let (measured, basis) = crate::measured::measured_return(record)?;
    let may = match over_the_write(entry, &record.function(), structures).map(|r| r.claim) {
        Some(ReadReturn::Void) => Some("the write is no result"),
        Some(ReadReturn::Wider { .. }) if is_vector(spelling) => Some("the value is in xmm0"),
        Some(ReadReturn::Wider { .. }) => Some("another path returns a wider value"),
        None => None,
    };
    let basis = match may {
        Some(may) => format!(
            "{basis}. No measured caller reads rax, so a reading of the assembly may say that \
             {may}: give the return a source of kind {}",
            READING_KINDS.join(" or ")
        ),
        None => basis,
    };
    let size = prototype_type_size(spelling, structures);
    match measured {
        MeasuredReturn::Address if is_address(spelling) => None,
        MeasuredReturn::Address => Some(format!("{spelling:?} is not a pointer, and {basis}")),
        MeasuredReturn::Bits(bits) if size.and_then(|s| s.checked_mul(8)) == Some(bits) => None,
        MeasuredReturn::Bits(bits) => Some(format!(
            "{spelling:?} is {} and the measured return is {bits} bits: {basis}",
            match size {
                Some(s) => format!("{} bits", s.saturating_mul(8)),
                None => "no width".to_string(),
            }
        )),
    }
}

/// Whether `name` is Sony's own API, which the headers declare: a name with the `sce` prefix.
/// Every other export is declared by libc and only linked and checked here (ps4-abi decision-17).
pub fn is_sony_api(name: &str) -> bool {
    name.starts_with("sce")
}

/// The runs a function entry's `console-run` sources for its `function` cite: what lets names/ declare
/// a Sony export without the sce prefix (ps4-abi decision-19). Empty when none does.
pub fn console_runs(entry: &Map<String, Value>) -> Vec<&str> {
    entry
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|s| s["kind"] == "console-run")
        .filter(|s| {
            s["for"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| p == "function"))
        })
        .filter_map(|s| s["run"].as_str())
        .filter(|r| !r.trim().is_empty())
        .collect()
}

/// `uint8_t[N]` and its two spellings: honest filler for bytes nobody measured, never a type.
pub fn is_filler(spelling: &str) -> bool {
    let text = collapse(spelling);
    array(&text).is_some_and(|(base, _)| FILLER_BASES.contains(&base.trim()))
}

/// A `freebsd` source that cites a pinned header: its `at` is `<path>.h:<line>`, as ps4-abi ABI-61's layout
/// proposal writes it. `syscalls.master` and a manual page (`.2`, `.3`, ...) are not headers. A
/// field whose name such a source backs may begin at the header's member boundary where no access
/// began (ps4-abi decision-21's amendment).
pub fn is_freebsd_header_source(source: &Value) -> bool {
    let backs_name = source["for"]
        .as_array()
        .is_some_and(|parts| parts.iter().any(|p| p == "name"));
    let header_line = source["at"].as_str().and_then(|at| at.rsplit_once(':'));
    source["kind"] == "freebsd"
        && backs_name
        && header_line.is_some_and(|(path, line)| {
            path.ends_with(".h") && !line.is_empty() && line.chars().all(|c| c.is_ascii_digit())
        })
}

/// One member of a structure a pinned FreeBSD header declares, as the pinned clang lays it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderMember {
    pub name: String,
    pub offset: u64,
    pub size: u64,
}

/// What a `freebsd` header source cites, looked up in the pinned tree (ps4-abi decision-21's amendment,
/// ps4-abi ABI-97): the source's shape alone lets any commit and any `x.h:N` through.
pub trait HeaderMembers {
    /// The member declared at `at`, `<path>.h:<line>`, in the FreeBSD tree pinned at `commit`, or why
    /// there is none: an unpinned commit, a file or line the tree lacks, a line no member is on.
    fn member(&self, commit: &str, at: &str) -> Result<HeaderMember, String>;

    /// The `#define`s of `header` in the tree named `tree` whose names begin with `prefix`, for a
    /// constant set's family (ps4-abi decision-41). None where no pinned headers are given.
    fn family(
        &self,
        _tree: &str,
        _header: &str,
        _prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        Err("no pinned FreeBSD headers were given".into())
    }

    /// The second names of that family ([`atlas_external::constants::Families::second_names`]).
    fn second_names(&self, _tree: &str, _header: &str, _prefix: &str) -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    /// Whether a pinned tree's headers declare the type `name`, as a binding of a constant set to
    /// it asks (ps4-abi decision-41). False where no pinned headers are given.
    fn declares_type(&self, _name: &str) -> bool {
        false
    }

    /// The includes and optional bare-tag typedef a generated header needs to spell a catalog
    /// type. Save and generation use the same declaration, verified against the pinned tree.
    fn type_declaration(&self, name: &str) -> Result<String, String> {
        Err(format!("no pinned declaration for {name}"))
    }

    /// The parameter names the pinned page of the libc function `function` gives, where a pinned
    /// tree has one ([`crate::libc::libc_page`]), as a binding to a libc function asks
    /// (ps4-abi ABI-165). None where no pinned pages are given.
    fn libc_params(&self, _function: &str) -> Option<Vec<Option<String>>> {
        None
    }

    /// FreeBSD's error numbers, `sys/sys/errno.h` of the first tree pins.toml pins (FreeBSD 11),
    /// read once: what an errno-wrapper's errors are held to (orbatlas decision-17). An error where
    /// no pinned tree is given.
    fn errnos(&self) -> Result<std::sync::Arc<atlas_external::errno::Errnos>, String> {
        Err("no pinned FreeBSD tree was given: its sys/sys/errno.h is not read".into())
    }

    /// Where a pinned tree's headers `#define` `name` (`FreeBSD 11 sys/sys/time.h`), among the
    /// headers each tree installs ([`atlas_external::constants::INSTALLED`]): a name of a person's
    /// that is one of FreeBSD's is refused, since the header that writes it may include FreeBSD's
    /// (decision-19). None where no pinned tree is given.
    fn freebsd_define(&self, _name: &str) -> Option<String> {
        None
    }
}

/// A names check's [`HeaderMembers`] as the families a constant set reads (ps4-abi decision-41): the one
/// lookup both use.
pub struct FamiliesOf<'h>(pub &'h dyn HeaderMembers);

impl atlas_external::constants::Families for FamiliesOf<'_> {
    fn family(
        &self,
        tree: &str,
        header: &str,
        prefix: &str,
    ) -> Result<atlas_external::constants::Family, String> {
        self.0.family(tree, header, prefix)
    }

    fn second_names(&self, tree: &str, header: &str, prefix: &str) -> BTreeMap<String, String> {
        self.0.second_names(tree, header, prefix)
    }
}

/// Why no `freebsd` header source among `sources` puts a member named `name` of `size` bytes at
/// `offset` in its pinned tree, or `None` where one does.
pub(super) fn header_boundary(
    sources: &[Value],
    name: &str,
    offset: u64,
    size: u64,
    headers: &dyn HeaderMembers,
) -> Option<String> {
    let mut why = Vec::new();
    for source in sources.iter().filter(|s| is_freebsd_header_source(s)) {
        let commit = source["commit"].as_str().unwrap_or("");
        let at = source["at"].as_str().unwrap_or("");
        match headers.member(commit, at) {
            Ok(m) if m.name == name && m.offset == offset && m.size == size => return None,
            Ok(m) => why.push(format!(
                "{at} at {commit:.12} declares {} at +{} of {} bytes",
                m.name, m.offset, m.size
            )),
            Err(e) => why.push(format!("{at} at {commit:.12}: {e}")),
        }
    }
    Some(why.join("; "))
}
