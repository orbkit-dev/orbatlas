//! ATL-55.12: the sentences of the step card and the evidence, made from the facts atlas-api
//! carries (a fact's kind, an argument's position, who says so, where it is seen, the values), as
//! the boards word them (`Main`, `StepVariants`, `NoMeasurement`, `Unnamed`): arguments counted from
//! 1, no field of measured/ by its key, no firmware tag in a sentence. The backend's own wording is
//! each fact's `precise`, for a hover.

use atlas_api::{
    ArgPart, By, CarrySection, Element, EvidenceEntry, Fact, Held, LeftOut, NoValue, Origin,
    Reason, Registers, Step, StepRef, StepState, StepTake, StructurePart, UseKind, ValueSeen, Way,
    Where,
};

use super::{argument, cap, image_in, plain};

/// `n` and its noun, singular or plural: `1 argument`, `2 arguments`.
fn count(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Items joined as a sentence lists them: `a`, `a and b`, `a, b and c`.
pub fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A page of a tree as a person names it: `lib/libc/sys/rename.2` is `rename(2)`; a page named
/// so already, or a file that is no page, as it is.
pub fn page(path: &str) -> String {
    let (path, line) = match path.rsplit_once(':') {
        Some((p, l)) if l.chars().all(|c| c.is_ascii_digit()) && !l.is_empty() => (p, Some(l)),
        _ => (path, None),
    };
    let file = path.rsplit('/').next().unwrap_or(path);
    if let Some((name, section)) = file.rsplit_once('.') {
        if section.len() == 1 && section.chars().all(|c| c.is_ascii_digit()) {
            return format!("{name}({section})");
        }
    }
    match line {
        Some(l) => format!("{file}, line {l}"),
        None => file.to_string(),
    }
}

/// What a value is used as, by measured/'s class: `int` is a whole number.
pub fn class(c: &str) -> String {
    match c {
        "int" | "integer" => "a whole number".into(),
        "pointer" => "a pointer".into(),
        "float" | "sse" => "a floating-point number".into(),
        other => other.to_string(),
    }
}

/// A callee as a fact names it: `syscall 128` is system call 128.
fn callee(c: &str) -> String {
    if c.starts_with("0x") {
        return format!("the function at {c}");
    }
    if let Some(n) = c.strip_prefix("syscall ") {
        return format!("system call {n}");
    }
    if let Some(nid) = c.strip_prefix("import ") {
        return format!("the import {nid}");
    }
    c.to_string()
}

/// A set of programs a call site is in: the system modules, or a corpus by its name.
pub fn corpus(c: &str) -> String {
    match c {
        "system" => "system modules".into(),
        other => other.to_string(),
    }
}

/// What a key of measured/'s `not_established` leaves open, in words; `None` for one this front
/// end has no words for (it is counted, and named on hover).
pub fn unsettled(key: &str) -> Option<&'static str> {
    Some(match key {
        "arity" => "how many arguments it takes",
        "ceiling" | "int_ceiling" => "the most arguments it takes",
        "float_ceiling" | "float_arguments" => "its floating-point arguments",
        "stack_ceiling" | "stack_arity" => "its arguments on the stack",
        "fields" => "every field of what it reads",
        "variadic_fixed_count" => "how many fixed arguments come before a variable list",
        "variadic_scope" | "variadic" => "whether it takes a variable list",
        "import_return_modes" => "how its imports return",
        "int_registers_unseen" => "the argument registers the run never saw",
        "note_registers" | "note_float_forwarded" | "float_registers_forwarded" => {
            "the registers it passes on untouched"
        }
        _ => return None,
    })
}

/// An element still open, as a noun phrase: `the most arguments it takes`, `the name of
/// argument 2`.
pub fn element(e: &Element) -> String {
    match e {
        Element::Name => "its name".into(),
        Element::Measurement => "a measurement of it".into(),
        Element::MostArguments => "the most arguments it takes".into(),
        Element::ExactCount => "its exact argument count".into(),
        Element::MostFloat => "the most floating-point arguments it takes".into(),
        Element::MostStack => "the most arguments it takes on the stack".into(),
        Element::Variadic => "whether it takes a variable list".into(),
        Element::ReturnWidth => "the width of what it returns".into(),
        Element::ReturnType => "its return type".into(),
        Element::Declaration => "the exact declaration".into(),
        Element::Argument { position, part } => {
            let a = argument(*position);
            match part {
                ArgPart::Class => format!("what {a} is"),
                ArgPart::Width => format!("the width of {a}"),
                ArgPart::Values => format!("names for the values callers pass as {a}"),
                ArgPart::Name => format!("the name of {a}"),
                ArgPart::Type => format!("the type of {a}"),
            }
        }
        Element::Structure { argument: a, part } => {
            let of = match a {
                Some(p) => format!("the structure {} points to", argument(*p)),
                None => "the structure it returns".into(),
            };
            match part {
                StructurePart::Size => format!("the size of {of}"),
                StructurePart::ConsoleSize => format!("the size of {of}, run on the console"),
                StructurePart::Field { offset } => {
                    format!("the name of the field at +0x{offset:x} of {of}")
                }
            }
        }
        Element::Other { what } => plain(what),
    }
}

/// What could settle an element, as a noun phrase; `None` for what settles nothing of its own (a
/// person's choice is said apart, context and nothing known say no way).
pub fn way(w: &Way) -> Option<String> {
    Some(match w {
        Way::ConsoleTwoFills => "a console run that fills its output buffer twice".into(),
        Way::ConsoleReadExtent => "a console run that finds how far it reads its input".into(),
        Way::NewCallers => "a program that calls it, or a console run".into(),
        Way::Page { page: p, .. } => format!("FreeBSD's {}", page(p)),
        Way::Sourced { .. } => "your choice, with its source".into(),
        Way::You | Way::NoneKnown | Way::Derived | Way::IoctlField | Way::Follows { .. } => {
            return None
        }
    })
}

/// The ways that could still settle what is open, each once: `a console run … or FreeBSD's
/// rename(2)`.
pub fn ways(ws: &[&Way]) -> String {
    let mut out: Vec<String> = Vec::new();
    for w in ws {
        if let Some(x) = way(w) {
            if !out.contains(&x) {
                out.push(x);
            }
        }
    }
    match out.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}, or {last}", rest.join(", ")),
    }
}

/// Who proposes a value, as the card's source line and a proposal's line say it: `rename(2),
/// FreeBSD 11`, `the code hands it to sceTinyTakesPath, whose argument is named so`.
pub fn by(b: &By) -> String {
    match b {
        By::Page { page: p, tree } => format!("{}, {tree}", page(p)),
        By::Flow { callees, named } => {
            let to = match callees.as_slice() {
                [] => "a function".to_string(),
                [one] => callee(one),
                [first @ .., last] => format!(
                    "{} through {}",
                    callee(last),
                    first
                        .iter()
                        .map(|c| callee(c))
                        .collect::<Vec<_>>()
                        .join(" and ")
                ),
            };
            match named.as_deref() {
                None | Some("names") => {
                    format!("the code hands it to {to}, whose argument is named so")
                }
                Some(w) => format!(
                    "the code hands it to {to}, whose argument is named so in {}",
                    plain(w)
                ),
            }
        }
        By::SonyString { text, image } if image.is_empty() => {
            format!("a string in Sony's image: \u{201c}{text}\u{201d}")
        }
        By::SonyString { text, image } => format!("a string in {image}: \u{201c}{text}\u{201d}"),
        By::Run { run } => format!("console run {run}"),
        By::CallSite { corpus, image, at } => {
            format!(
                "a call site in {} at {at}",
                image_in(corpus.as_deref(), image)
            )
        }
        By::Reading { corpus, image, at } => {
            format!(
                "code you read, {} at {at}",
                image_in(corpus.as_deref(), image)
            )
        }
        By::ModelReading {
            model,
            image,
            at,
            insn,
        } => format!("model {model} read {image} at {at}: {insn}"),
        By::Measured => "what the code shows".into(),
        By::KnownName { firmware } => match firmware {
            Some(f) => {
                format!("a list of known names (firmware {f}), checked against the code")
            }
            None => "a list of known names, checked against the code".into(),
        },
        // decision-20: the list, at its commit, and the proof.
        By::SceSymbols { commit } => format!(
            "sce_symbols at {}, its hash is this NID",
            commit.get(..12).unwrap_or(commit)
        ),
        By::Shares { why: Some(why) } => super::see_also_why(why),
        By::Shares { why: None } => "proposed for SEE ALSO".into(),
        By::Judgement => "your judgement".into(),
    }
}

/// Who proposes a function's name, as the name step's source line says it (board `Unnamed`): the
/// hash is the proof, so each is "checked against the code".
pub fn name_by(bs: &[By]) -> String {
    let words: Vec<String> = bs
        .iter()
        .map(|b| match b {
            By::SonyString { image, .. } if !image.is_empty() => {
                format!("a string in {image}, checked against the code")
            }
            By::SonyString { .. } => "a string in Sony's image, checked against the code".into(),
            other => by(other),
        })
        .collect();
    let mut out: Vec<String> = Vec::new();
    for w in words {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out.join("; ")
}

/// Everyone who proposes a value, each once, joined.
pub fn by_list(bs: &[By]) -> String {
    let mut out: Vec<String> = Vec::new();
    for b in bs {
        let w = by(b);
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out.join("; ")
}

/// Where an entry is seen, as the evidence's last line says it: `libkernel.sprx, 0x162e4`,
/// `cusa-03173 eboot.bin fn_2914110, 0x2914132` (a call site, its corpus first where it is not
/// the system modules), `rename(2), FreeBSD 11`.
pub fn place(w: &Where) -> String {
    match w {
        Where::Code { module, address } => format!("{module}, {address:#x}"),
        Where::Site {
            module,
            function,
            address,
            corpus,
            ..
        } => match corpus {
            Some(c) => format!("{c} {module} {function}, {address:#x}"),
            None => format!("{module} {function}, {address:#x}"),
        },
        Where::Page { page, tree, line } => {
            let p = if page.section.is_empty() {
                page.name.clone()
            } else {
                format!("{}({})", page.name, page.section)
            };
            match (tree.is_empty(), line) {
                (true, _) => p,
                (false, _) => format!("{p}, {tree}"),
            }
        }
        Where::Run { run } => format!("console run {run}"),
    }
}

/// Where an entry is seen, every place once, the first three named and the rest counted: `libA
/// fn_1, libB fn_2, libC fn_3 and 4 more`.
pub fn places(ws: &[Where]) -> String {
    let mut out: Vec<String> = Vec::new();
    for w in ws {
        let p = place(w);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    if out.len() > 3 {
        let more = out.len() - 3;
        out.truncate(3);
        format!("{} and {more} more", out.join(", "))
    } else {
        out.join(", ")
    }
}

/// What the callers do with the result (ps4-abi ABI-28), its counts as [`Fact::ResultUse`] has
/// them: `2 call sites, in cusa-03173 and cusa-05952, read the result as 32 bits; none sign- or
/// zero-extends it, none uses it as an address.` Only counts: a read is the least the result
/// holds, never its type (on hover).
fn result_use_sentence(f: &Fact) -> String {
    let Fact::ResultUse {
        sites,
        corpora,
        reads,
        sign_extended,
        zero_extended,
        address,
        overwritten,
        returned,
        call_before,
    } = f
    else {
        return String::new();
    };
    if *sites == 0 {
        return "No call site reached shows how the result is used.".into();
    }
    // A verb agreeing with its count: `1 reads`, `2 read`.
    let verb = |k: u64, one: &str, many: &str| if k == 1 { one } else { many }.to_string();
    let inside: Vec<String> = corpora.iter().map(|c| corpus(c)).collect();
    let head = format!(
        "{}, in {},",
        count(*sites, "call site", "call sites"),
        listed(&inside)
    );
    let read: u64 = reads.iter().map(|(_, k)| k).sum();
    let mut said = match reads.as_slice() {
        [(bits, _)] if read == *sites => format!(
            "{head} {} the result as {bits} bits",
            verb(*sites, "reads", "read")
        ),
        _ => {
            let mut parts: Vec<String> = Vec::new();
            for (i, (bits, k)) in reads.iter().enumerate() {
                parts.push(if i == 0 {
                    format!("{k} {} it as {bits} bits", verb(*k, "reads", "read"))
                } else {
                    format!("{k} as {bits} bits")
                });
            }
            for (k, one, many) in [
                (*address, "uses it as an address", "use it as an address"),
                (
                    *overwritten,
                    "writes over it before reading it",
                    "write over it before reading it",
                ),
                (*returned, "returns it unread", "return it unread"),
                (
                    *call_before,
                    "makes another call before using it",
                    "make another call before using it",
                ),
            ] {
                if k > 0 {
                    parts.push(format!("{k} {}", verb(k, one, many)));
                }
            }
            format!(
                "{head} {} the result: {}",
                verb(*sites, "uses", "use"),
                listed(&parts)
            )
        }
    };
    if read + address > 0 {
        let mut tail: Vec<String> = Vec::new();
        match (sign_extended, zero_extended) {
            (0, 0) => tail.push("none sign- or zero-extends it".into()),
            (s, z) => {
                if *s > 0 {
                    tail.push(format!(
                        "{s} {}",
                        verb(*s, "sign-extends it", "sign-extend it")
                    ));
                }
                if *z > 0 {
                    tail.push(format!(
                        "{z} {}",
                        verb(*z, "zero-extends it", "zero-extend it")
                    ));
                }
            }
        }
        if *address == 0 {
            tail.push("none uses it as an address".into());
        }
        said = format!("{said}; {}", tail.join(", "));
    }
    format!("{said}.")
}

/// The ways out of a function that leave no constant (ATL-86), as a sentence: `1 way out returns
/// no constant: what a call returned.`; `None` where every way out leaves one.
pub fn unsettled_ways(unsettled: &[(NoValue, u64)]) -> Option<String> {
    let open: u64 = unsettled.iter().map(|(_, n)| n).sum();
    if open == 0 {
        return None;
    }
    let why: Vec<String> = unsettled
        .iter()
        .map(|(w, _)| no_value(*w).to_string())
        .collect();
    Some(format!(
        "{} {} no constant: {}.",
        count(open, "way out", "ways out"),
        if open == 1 { "returns" } else { "return" },
        listed(&why)
    ))
}

/// ATL-86: a place a value is seen, as the family panel proposes it as a row's source: `returned
/// at libSceTiny.sprx, 0x2668`, `compared at libSceTinyCaller.sprx fn_1000, 0x1029`.
pub fn value_seen_at(w: &Where) -> String {
    match w {
        Where::Code { .. } => format!("returned at {}", place(w)),
        _ => format!("compared at {}", place(w)),
    }
}

/// A value the result takes, as a person reads it: small ones in decimal (`-22`, `1`), others
/// as the hex of their bits (`0x80020001`).
pub fn result_value(v: &ValueSeen) -> String {
    if (-0xffff..=0xffff).contains(&v.value) {
        return v.value.to_string();
    }
    let bits = v.bits.min(64) as u32;
    let mask = if bits >= 64 {
        u64::MAX
    } else {
        (1u64 << bits) - 1
    };
    format!("{:#x}", (v.value as u64) & mask)
}

/// Why a way out leaves no constant, as a phrase: `what a call returned`.
fn no_value(why: NoValue) -> &'static str {
    match why {
        NoValue::Entry => "what the function was entered with",
        NoValue::Call => "what a call returned",
        NoValue::Load => "a value read from memory",
        NoValue::Address => "an address",
        NoValue::Computed => "a value computed from one not known",
        NoValue::Other => "what an instruction not followed wrote",
        NoValue::Paths => "more paths than are read",
        NoValue::IndirectJump => "an indirect jump, not followed",
        NoValue::JumpOut => "a jump to code not read",
    }
}

/// The values the result takes (ATL-86), as [`Fact::ResultValues`] has them: `The code returns
/// -22 or 0. 1 way out returns what a call returned. 1 call site, in cusa-99999, compares the
/// result with -22.` Values and where, never what they mean.
fn result_values_sentence(f: &Fact) -> String {
    let Fact::ResultValues {
        returned,
        unsettled,
        compared,
        sites,
        corpora,
    } = f
    else {
        return String::new();
    };
    let values = |vs: &[ValueSeen], or: &str| {
        let words: Vec<String> = vs.iter().map(result_value).collect();
        match words.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [rest @ .., last] => format!("{} {or} {last}", rest.join(", ")),
        }
    };
    let mut said: Vec<String> = Vec::new();
    if !returned.is_empty() {
        said.push(format!("The code returns {}.", values(returned, "or")));
    }
    let open: u64 = unsettled.iter().map(|(_, n)| n).sum();
    if let Some(s) = unsettled_ways(unsettled) {
        said.push(s);
    }
    if returned.is_empty() && open == 0 {
        said.push("No way out of the code is read.".into());
    }
    if *sites > 0 {
        let inside: Vec<String> = corpora.iter().map(|c| corpus(c)).collect();
        let verb = if *sites == 1 { "compares" } else { "compare" };
        said.push(if compared.is_empty() {
            format!(
                "{}, in {}, {verb} the result with no constant.",
                count(*sites, "call site", "call sites"),
                listed(&inside)
            )
        } else {
            format!(
                "{}, in {}, {verb} the result with {}.",
                count(*sites, "call site", "call sites"),
                listed(&inside),
                values(compared, "and")
            )
        });
    }
    said.join(" ")
}

/// How many arguments of a kind the code shows: `The code shows at least 2 arguments.`
fn count_sentence(of: Registers, floor: Option<u64>, ceiling: Option<u64>) -> String {
    match of {
        Registers::Integer => match (floor, ceiling) {
            (Some(f), Some(c)) if f == c => format!(
                "The code and its callers show exactly {}.",
                count(f, "argument", "arguments")
            ),
            (Some(0), Some(c)) => format!(
                "The code uses none of its argument registers; its callers pass at most {}.",
                count(c, "argument", "arguments")
            ),
            (Some(f), Some(c)) => format!(
                "The code shows at least {}, its callers at most {c}.",
                count(f, "argument", "arguments")
            ),
            (Some(0), None) => "The code uses none of its argument registers, and nothing shows \
                                the most it takes."
                .into(),
            (Some(f), None) => format!(
                "The code shows at least {}. Nothing shows the most it takes.",
                count(f, "argument", "arguments")
            ),
            (None, Some(c)) => format!(
                "Its callers pass at most {}.",
                count(c, "argument", "arguments")
            ),
            (None, None) => "Nothing measured how many arguments it takes.".into(),
        },
        Registers::Float => match (floor, ceiling) {
            (_, Some(0)) => "It takes no floating-point argument.".into(),
            (Some(f), Some(c)) if f == c => format!(
                "It takes exactly {}.",
                count(f, "floating-point argument", "floating-point arguments")
            ),
            (Some(f), _) if f > 0 => format!(
                "It uses at least {}.",
                count(f, "floating-point argument", "floating-point arguments")
            ),
            (_, Some(c)) => format!(
                "It takes at most {}.",
                count(c, "floating-point argument", "floating-point arguments")
            ),
            _ => "Nothing measured its floating-point arguments.".into(),
        },
        Registers::Stack => match (floor, ceiling) {
            (_, Some(0)) => "Nothing is passed to it on the stack.".into(),
            (Some(f), _) if f > 0 => format!(
                "It reads at least {} on the stack.",
                count(f, "argument", "arguments")
            ),
            (_, Some(c)) => format!(
                "At most {} reach it on the stack.",
                count(c, "argument", "arguments")
            ),
            _ => "Nothing measured its arguments on the stack.".into(),
        },
    }
}

/// An argument as a use names it: a floating-point one is said so.
fn arg_of(position: usize, float: bool) -> String {
    if float {
        format!("floating-point {}", argument(position))
    } else {
        argument(position)
    }
}

/// Where argument `position` goes: `Argument 2 goes to rename untouched.`
pub fn flow(position: usize, to: &str, callee_position: usize, moved: bool) -> String {
    let a = cap(&argument(position));
    let to = callee(to);
    if !moved && position == callee_position {
        format!("{a} goes to {to} untouched.")
    } else {
        format!("{a} goes to {to} as its {}.", argument(callee_position))
    }
}

/// One fact, as one sentence of the evidence (board `Main`).
pub fn fact(f: &Fact) -> String {
    fact_of(f, None)
}

/// One fact said by `origin`, as one sentence of the evidence: a count of values says where
/// they come from by it.
pub fn fact_of(f: &Fact, origin: Option<Origin>) -> String {
    match f {
        Fact::Count {
            of, floor, ceiling, ..
        } => count_sentence(*of, *floor, *ceiling),
        Fact::Variadic { verdict } => match verdict {
            Some(false) => "It takes a fixed list of arguments.".into(),
            Some(true) => "It takes a variable list of arguments.".into(),
            None => "Whether it takes a variable list of arguments is not known.".into(),
        },
        Fact::Returns { bits, by_call } => match (bits.as_slice(), by_call) {
            ([], true) => "It returns what a call it makes returns.".into(),
            ([], false) => "It returns a value.".into(),
            (bits, _) => {
                let widths: Vec<String> = bits.iter().map(|b| format!("{b}-bit")).collect();
                format!("It returns a {} value.", widths.join(" or "))
            }
        },
        Fact::Wrapper { syscall, name } => match name {
            Some(n) => format!("A thin wrapper over system call {syscall} ({n})."),
            None => format!("A thin wrapper over system call {syscall}."),
        },
        Fact::SyscallStub { syscall } => format!("A stub of system call {syscall}."),
        Fact::ErrnoWrapper { callee: c } => format!(
            "On failure it returns 0x80020000 | errno, the error {} sets.",
            callee(c)
        ),
        Fact::Forwarder { callee: c } => format!("It hands the call on to {}.", callee(c)),
        Fact::Copies { page: p } => {
            format!("FreeBSD's {} would give its whole prototype.", page(p))
        }
        Fact::CannotCopy => "FreeBSD's prototype cannot be taken whole.".into(),
        Fact::Unsettled { what } => {
            let mut named: Vec<String> = Vec::new();
            let mut unnamed: u64 = 0;
            for k in what {
                match unsettled(k) {
                    Some(w) if !named.iter().any(|n| n == w) => named.push(w.into()),
                    Some(_) => {}
                    None => unnamed += 1,
                }
            }
            if named.len() > 3 {
                unnamed += (named.len() - 3) as u64;
                named.truncate(3);
            }
            match (named.is_empty(), unnamed) {
                (true, 0) => "The measurement leaves nothing open.".into(),
                (true, n) => format!(
                    "The measurement leaves {} open.",
                    count(n, "thing", "things")
                ),
                (false, 0) => format!("The measurement leaves open {}.", listed(&named)),
                (false, n) => {
                    named.push(format!(
                        "{n} more {}",
                        if n == 1 { "thing" } else { "things" }
                    ));
                    format!("The measurement leaves open {}.", listed(&named))
                }
            }
        }
        Fact::Absent => "It is not exported at this firmware.".into(),
        Fact::OtherFirmware => "The firmware selected has facts of its own for it.".into(),
        Fact::Pending => {
            "Until the argument count is exact, the header declares it with an empty list.".into()
        }
        Fact::Class {
            position,
            class: c,
            callers,
        } => {
            if *callers {
                format!("Its callers pass {} as {}.", argument(*position), class(c))
            } else {
                format!("{} is used as {}.", cap(&argument(*position)), class(c))
            }
        }
        Fact::Width { position, bits } => {
            let a = argument(*position);
            if bits % 8 == 0 {
                format!("The code uses {} of {a}.", count(bits / 8, "byte", "bytes"))
            } else {
                format!("The code uses {} of {a}.", count(*bits, "bit", "bits"))
            }
        }
        Fact::Use {
            position,
            float,
            how,
        } => {
            let a = arg_of(*position, *float);
            match how {
                UseKind::ReadThrough => format!("The code reads memory through {a}."),
                UseKind::WrittenThrough => format!("The code writes memory through {a}."),
                UseKind::MovedToCall => format!("{} is passed on to a call here.", cap(&a)),
                UseKind::ReachedSyscall => format!("{} reaches a system call here.", cap(&a)),
                UseKind::ReadBeforeWritten => format!("The code reads {a} before writing it."),
                UseKind::ReadAsOperand => format!("The code reads {a} as a value."),
                UseKind::Other(h) => format!("The code uses {a} here: {}.", plain(h)),
            }
        }
        Fact::Flow {
            position,
            callee: to,
            callee_position,
            moved,
        } => flow(*position, to, *callee_position, *moved),
        Fact::Global {
            start,
            end,
            accesses,
            others,
            laid,
            ..
        } => {
            let mut s = format!(
                "It reads or writes module state at {start:#x} to {end:#x}, {}",
                count(*accesses as u64, "time", "times")
            );
            if others.is_empty() {
                s.push_str("; no other function does.");
            } else {
                s.push_str(&format!("; so do {}.", listed(others)));
            }
            if let Some(l) = laid {
                s.push_str(&format!(" You laid {l} there."));
            }
            s
        }
        Fact::Around {
            other,
            before,
            count: n,
            sites,
            corpus: c,
        } => format!(
            "Its callers call {other} {} it, at {n} of {} in {}.",
            if *before { "before" } else { "after" },
            count(*sites, "site", "sites"),
            corpus(c)
        ),
        Fact::Run { printed, .. } => {
            if printed.is_empty() {
                "A console run logged nothing for it.".into()
            } else {
                format!("A console run printed \u{201c}{printed}\u{201d}.")
            }
        }
        Fact::CallSites { count: n, corpora } => {
            let inside: Vec<String> = corpora.iter().map(|c| corpus(c)).collect();
            match n {
                0 => "No call site of it is known.".into(),
                1 => format!("One call site, in {}.", listed(&inside)),
                _ => format!("Call sites in {}.", listed(&inside)),
            }
        }
        Fact::ResultUse { .. } => result_use_sentence(f),
        Fact::ResultValues { .. } => result_values_sentence(f),
        Fact::PageAgrees { page: p, prototype } => match prototype {
            Some(proto) => proto.clone(),
            None => format!("FreeBSD's {} has its shape.", page(p)),
        },
        Fact::NoPage => "No FreeBSD page has its shape.".into(),
        Fact::SeeAlso { pages, why } => {
            if pages.is_empty() {
                "No page is proposed.".into()
            } else if why.is_empty() {
                format!("Proposed: {}.", pages.join(", "))
            } else {
                super::see_also_evidence(why)
            }
        }
        Fact::Judgement => "Ready is a judgement, so the evidence is the checklist.".into(),
        Fact::Sourced { count: n, .. } => {
            let values = count(*n as u64, "value", "values");
            match origin {
                Some(Origin::Freebsd) => format!(
                    "{values} {} from FreeBSD pages.",
                    if *n == 1 { "comes" } else { "come" }
                ),
                Some(Origin::Model) => format!(
                    "{values} {} a model's reading.",
                    if *n == 1 { "is" } else { "are" }
                ),
                Some(Origin::Person) => format!(
                    "{values} {} your own reading.",
                    if *n == 1 { "is" } else { "are" }
                ),
                _ => format!(
                    "{values} {} read from the code.",
                    if *n == 1 { "was" } else { "were" }
                ),
            }
        }
        Fact::NothingPending => "No measurement is pending and nothing conflicts.".into(),
        Fact::Suggestion {
            name, ty, by: b, ..
        } => {
            let value = match ty {
                Some(t) if t.ends_with('*') => format!("{t}{name}"),
                Some(t) => format!("{t} {name}"),
                None => name.clone(),
            };
            if b.is_empty() {
                format!("Proposed: {value}.")
            } else {
                format!("Proposed: {value}, from {}.", by_list(b))
            }
        }
        Fact::Progress {
            established,
            applicable,
        } => format!("{established} of the {applicable} things the header rests on are settled."),
        Fact::Open {
            element: e,
            ways: w,
        } => open(e, w),
        Fact::Unread => "This could not be read.".into(),
    }
}

/// An element still open and what could settle it: `Still open: the most arguments it takes. A
/// program that calls it, or a console run, can settle it.`
pub fn open(e: &Element, w: &[Way]) -> String {
    let what = element(e);
    let can = ways(&w.iter().collect::<Vec<_>>());
    if !can.is_empty() {
        return format!("Still open: {what}. {} can settle it.", cap(&can));
    }
    if let Some(Way::Follows { elements }) = w.iter().find(|x| matches!(x, Way::Follows { .. })) {
        let of: Vec<String> = elements.iter().map(element).collect();
        return format!(
            "Still open: {what}. It follows once {} is settled.",
            listed(&of)
        );
    }
    if w.contains(&Way::You) {
        return format!("Still open: {what}. Yours to settle.");
    }
    format!("Still open: {what}. Nothing known can settle it.")
}

/// The entries' sentences as the evidence draws them: a second FreeBSD page with the same
/// prototype as the one before says so, not the prototype again (board `Main`).
pub fn entries(entries: &[EvidenceEntry]) -> Vec<String> {
    let mut out = Vec::new();
    let mut last: Option<&str> = None;
    for e in entries {
        match &e.fact {
            Fact::PageAgrees {
                prototype: Some(p), ..
            } if last == Some(p.as_str()) => out.push("The same names and types.".into()),
            Fact::PageAgrees {
                prototype: Some(p), ..
            } => {
                last = Some(p);
                out.push(fact(&e.fact));
            }
            other => out.push(fact_of(other, e.origin)),
        }
    }
    out
}

/// The steps a count of values is of, as its place line names them (board `Main`): `returns,
/// argument count, arguments 1 and 2, description`.
pub fn steps_of(steps: &[StepRef]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut args: Vec<usize> = Vec::new();
    let mut at = None;
    for s in steps {
        match (s.kind.as_str(), s.position) {
            ("param", Some(p)) => {
                if args.is_empty() {
                    at = Some(out.len());
                }
                args.push(p + 1);
            }
            ("name", _) => out.push("name".into()),
            ("returns", _) => out.push("returns".into()),
            ("arity", _) => out.push("argument count".into()),
            ("doc", _) => out.push("description".into()),
            ("errors", _) => out.push("return values".into()),
            ("see_also", _) => out.push("see also".into()),
            ("libc", _) => out.push("libc's declaration".into()),
            (k, _) => out.push(plain(k)),
        }
    }
    if let Some(i) = at {
        let n: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let words = match n.as_slice() {
            [one] => format!("argument {one}"),
            _ => format!("arguments {}", listed(&n)),
        };
        out.insert(i, words);
    }
    out.join(", ")
}

/// What an entry's place line says: where it is seen, or the steps a count of values is of.
pub fn entry_place(e: &EvidenceEntry) -> String {
    match &e.fact {
        Fact::Sourced { steps, .. } => steps_of(steps),
        _ => places(&e.at),
    }
}

/// A proposal the person did not pick, still in the evidence (board `StepVariants`).
pub const NOT_CHOSEN: &str = "not chosen";

/// What a step holds, as its row in the step list says it (board `Main`): `sceKernelRename`,
/// `int`, `2`, `const char *from`, `rename(2), 4 paragraphs`, `3 pages`, `yes`.
pub fn held(kind: &str, h: &Held) -> String {
    match h {
        Held::Name { name, .. } => name.clone(),
        Held::Type { ty } => ty.clone(),
        Held::Count { count: n, .. } => n.to_string(),
        Held::Param { name, ty } => match (ty, name) {
            (Some(t), Some(n)) if t.ends_with('*') => format!("{t}{n}"),
            (Some(t), Some(n)) => format!("{t} {n}"),
            (Some(t), None) => format!("{t}, no name yet"),
            (None, Some(n)) => format!("{n}, no type yet"),
            (None, None) => String::new(),
        },
        Held::Text { text } => {
            let first = text.lines().next().unwrap_or_default();
            if first.chars().count() > 40 {
                let cut: String = first.chars().take(39).collect();
                format!("{}…", cut.trim_end())
            } else {
                first.to_string()
            }
        }
        Held::Pulled {
            page: p,
            paragraphs,
            by_entry,
            ..
        } => {
            let n = if *by_entry {
                count(*paragraphs as u64, "entry", "entries")
            } else {
                count(*paragraphs as u64, "paragraph", "paragraphs")
            };
            match p {
                Some(p) => format!("{}, {n}", page(p)),
                None => format!("FreeBSD's page, {n}"),
            }
        }
        Held::Listed { items } if kind == "see_also" => count(items.len() as u64, "page", "pages"),
        Held::Listed { items } => items.join(", "),
        Held::Ready => "yes".into(),
        Held::Libc { prototype } => prototype.clone(),
    }
}

/// The result's status line where the header writes less than the entry says (boards `Main`,
/// `NoMeasurement`): `The argument list is left out until the argument count is settled.`
pub fn left_out(l: &LeftOut) -> String {
    let count = |e: &Element| {
        matches!(
            e,
            Element::MostArguments
                | Element::ExactCount
                | Element::MostFloat
                | Element::MostStack
                | Element::Variadic
        )
    };
    let of: &[Element] = match l {
        LeftOut::Arguments { until } => until,
        LeftOut::Undeclared { needs } => needs,
        LeftOut::Libc => &[],
    };
    let typed: Vec<String> = of
        .iter()
        .filter_map(|e| match e {
            Element::Argument {
                position,
                part: ArgPart::Type,
            } => Some((position + 1).to_string()),
            _ => None,
        })
        .collect();
    match l {
        LeftOut::Libc => "libc declares it: no header here does.".into(),
        LeftOut::Undeclared { needs } => {
            let name = needs.contains(&Element::Name);
            let counted = needs.iter().any(count);
            match (name, counted) {
                (true, true) => "Not declared yet: it has no name of yours, and what the code \
                                 shows does not fix its arguments."
                    .into(),
                (true, false) => "Not declared until it has a name.".into(),
                (false, _) => {
                    "Not declared yet: what the code shows does not fix its arguments.".into()
                }
            }
        }
        LeftOut::Arguments { until } => {
            if until.iter().any(count) {
                "The argument list is left out until the argument count is settled.".into()
            } else if !typed.is_empty() {
                match typed.as_slice() {
                    [one] => {
                        format!("The argument list is left out until argument {one} has a type.")
                    }
                    _ => format!(
                        "The argument list is left out until arguments {} have a type.",
                        listed(&typed)
                    ),
                }
            } else {
                "The argument list is left out until the rest of the prototype is settled.".into()
            }
        }
    }
}

/// Why ready is refused (ATL-61, docs/ui/redesign.md 12.2): what the header would leave out of
/// what was entered, each argument named, and what it waits on, as the result's status line says
/// it. `Argument 1 (const char *from) and argument 2 (const char *to) are not in the header, so it
/// says less than you entered. The argument list is left out until the argument count is
/// settled.`
pub fn writes_less(w: &atlas_api::WritesLess) -> String {
    // ATL-76: the count is 0, and the empty list is all the header waits for.
    if w.takes_none {
        return "The argument count is 0, and the header still claims nothing of the arguments. \
                Declared (void), it says the function takes none."
            .to_string();
    }
    let named: Vec<String> = w
        .arguments
        .iter()
        .map(|(p, a)| format!("{} ({a})", argument(*p)))
        .collect();
    let what = match named.len() {
        0 => "The header claims nothing of the arguments, so it says less than you entered."
            .to_string(),
        1 => format!(
            "{} is not in the header, so it says less than you entered.",
            cap(&named[0])
        ),
        _ => format!(
            "{} are not in the header, so it says less than you entered.",
            cap(&listed(&named))
        ),
    };
    match w.left_out.as_ref().map(left_out) {
        Some(why) => format!("{what} {why}"),
        None => what,
    }
}

/// Why the first of several proposals is recommended (board `StepVariants`): a manual page over
/// a kernel table, as callers are promised the page; else that more sources propose it.
pub fn why_first(first: &[By], others: &[&[By]]) -> Option<String> {
    let manual = |b: &[By]| {
        b.iter()
            .any(|x| matches!(x, By::Page { page: p, .. } if super::facts::page(p).ends_with(')')))
    };
    let table = |b: &[By]| {
        b.iter()
            .any(|x| matches!(x, By::Page { page: p, .. } if !super::facts::page(p).ends_with(')')))
    };
    if manual(first) && others.iter().any(|o| table(o) && !manual(o)) {
        return Some(
            "Why the first: a header is written for callers, and the manual page is what callers \
             are promised."
                .into(),
        );
    }
    let kinds = |b: &[By]| {
        let mut k: Vec<std::mem::Discriminant<By>> = b.iter().map(std::mem::discriminant).collect();
        k.sort_by_key(|d| format!("{d:?}"));
        k.dedup();
        k.len()
    };
    if others.iter().all(|o| kinds(first) > kinds(o)) {
        return Some("Why the first: more kinds of source propose it.".into());
    }
    None
}

/// The sentence of the settle-it-yourself panel (board `NoMeasurement`): the line read and the
/// count typed, marked as the person's reading.
pub fn settle_yourself(at: Option<&str>, count: Option<u32>) -> String {
    let n = count.map(|n| match n {
        1 => "one argument".to_string(),
        n => format!("{n} arguments"),
    });
    match (at, n) {
        (Some(at), Some(n)) => format!(
            "You read the code at {at} and it uses {n}. The header will say so, marked as your \
             reading and not as a measurement."
        ),
        (None, Some(n)) => format!(
            "You read the code and it uses {n}. The header will say so, marked as your reading \
             and not as a measurement."
        ),
        _ => "Type how many arguments you read in the code. The header will say so, marked as \
              your reading and not as a measurement."
            .into(),
    }
}

/// What was measured of an argument, as the card's note under its fields says it (board
/// `StepVariants`): `the code uses 4 bytes of it, as a whole number`.
pub fn measure(m: &atlas_api::Measure) -> Option<String> {
    match (m.bits, m.class.as_deref()) {
        (Some(b), Some(c)) if b % 8 == 0 => Some(format!(
            "the code uses {} of it, as {}",
            count(b / 8, "byte", "bytes"),
            class(c)
        )),
        (Some(b), None) if b % 8 == 0 => Some(format!(
            "the code uses {} of it",
            count(b / 8, "byte", "bytes")
        )),
        (Some(b), Some(c)) => Some(format!(
            "the code uses {} of it, as {}",
            count(b, "bit", "bits"),
            class(c)
        )),
        (Some(b), None) => Some(format!("the code uses {} of it", count(b, "bit", "bits"))),
        (None, Some(c)) => Some(format!("the code uses it as {}", class(c))),
        (None, None) => None,
    }
}

/// The parts a person wrote with no source, as a sentence names them.
fn part(p: &str) -> &'static str {
    match p {
        "name" => "its name",
        "type" => "its type",
        "doc" => "the description",
        "returns" => "the return type",
        "returns_doc" => "what it returns",
        "errors" => "the errors",
        _ => "a part of it",
    }
}

/// What the proposal rests on, as the card's reason starts (board `Main`): `FreeBSD declares it
/// this way`.
fn proposed(s: &Step, t: &StepTake) -> String {
    let p = s.position.map(argument).unwrap_or_default();
    match t.by.first() {
        Some(By::Page { page: pg, .. }) => match s.kind.as_str() {
            "arity" => format!(
                "FreeBSD declares it with {}",
                count(t.value.parse().unwrap_or(0), "argument", "arguments")
            ),
            "doc" => format!(
                "FreeBSD's {} describes it; its paragraphs are proposed",
                page(pg)
            ),
            "errors" => format!(
                "FreeBSD's {} lists what it returns and how it fails",
                page(pg)
            ),
            _ => "FreeBSD declares it this way".into(),
        },
        Some(By::Flow { callees, .. }) => {
            let to = callees.last().map_or("a function".into(), |c| callee(c));
            format!("The code hands {p} to {to}, whose argument is named so")
        }
        // Board Unnamed: a name found among the image's strings, the hash its proof (ATL-59.5).
        Some(By::SonyString { .. }) if s.kind == "name" => {
            "The tool tried every string in the image, and this one hashes to the code".into()
        }
        Some(By::SonyString { .. }) => "A string in Sony's image names it".into(),
        Some(By::KnownName { .. }) => {
            "A list of known names gives it, and it hashes to the code".into()
        }
        Some(By::SceSymbols { .. }) => {
            "sce_symbols, a list of names, gives it, and it hashes to the code".into()
        }
        Some(By::Shares { why: None }) => format!("The tool proposes {}", t.value),
        Some(By::Shares { why: Some(why) }) => format!(
            "The tool proposes {}: {}",
            t.value,
            super::see_also_why(why)
        ),
        Some(By::Judgement) => {
            "Every part of the prototype is done, so whether it is ready is your judgement".into()
        }
        Some(By::Run { .. }) => "A console run shows it".into(),
        Some(By::CallSite { .. }) => "A call site shows it".into(),
        Some(By::Reading { .. }) => "You read it so in the code".into(),
        Some(By::ModelReading { model, .. }) => format!("Model {model} read it so in the code"),
        Some(By::Measured) | None => "What the code shows proposes it".into(),
    }
}

/// The step card's reason (boards `Main`, `StepVariants`, `NoMeasurement`, `Unnamed`): one or two
/// sentences of why the step stands where it does and what the proposal rests on, made from the
/// step's reason, its proposal and its evidence's facts. Empty where the card's no-proposal box
/// says it already: nothing is printed twice.
pub fn reason(s: &Step, nid: &str, take: Option<&StepTake>, evidence: &[EvidenceEntry]) -> String {
    // What the code does with the argument, where a fact of the evidence says it: a move into a
    // call first, a value left in place second.
    let flow = s.position.filter(|_| s.kind == "param").and_then(|p| {
        let flows: Vec<(&String, usize, bool)> = evidence
            .iter()
            .filter_map(|e| match &e.fact {
                Fact::Flow {
                    position,
                    callee: c,
                    callee_position,
                    moved,
                } if *position == p => Some((c, *callee_position, *moved)),
                _ => None,
            })
            .collect();
        flows
            .iter()
            .find(|f| f.2)
            .or(flows.first())
            .map(|(c, cp, moved)| (p, (*c).clone(), *cp, *moved))
    });
    let with_flow = |head: String, t: &StepTake| -> String {
        let named_by_flow = matches!(t.by.first(), Some(By::Flow { .. }));
        match (&flow, named_by_flow) {
            (Some((p, c, cp, moved)), false) => {
                let tail = flow_clause(*p, c, *cp, *moved);
                format!("{head}, and {tail}.")
            }
            _ => format!("{head}."),
        }
    };
    match &s.reason {
        Reason::NoEntry => match take {
            Some(t) => format!(
                "The console knows it only by a code, {nid}. {}.",
                proposed(s, t)
            ),
            None => format!(
                "The console knows it only by a code, {nid}. A name is right when its hash equals \
                 that code."
            ),
        },
        Reason::Yours | Reason::NothingKnown | Reason::NotWritten => match take {
            Some(t) => with_flow(proposed(s, t), t),
            None if s.reason == Reason::NothingKnown => {
                "Nothing the tool can still measure settles it; your reading can.".into()
            }
            None => String::new(),
        },
        Reason::Waiting => {
            let ws: Vec<&Way> = s
                .open
                .iter()
                .filter(|o| !o.person)
                .flat_map(|o| &o.ways)
                .collect();
            let can = ways(&ws);
            if can.is_empty() {
                "Only a measurement is missing, and it can still come.".into()
            } else {
                format!("Only a measurement is missing, and it can still come: {can}.")
            }
        }
        Reason::SourcedChoice => {
            "It stands as your choice, with its source; no measurement checks it.".into()
        }
        Reason::Unsourced { parts } => {
            let what: Vec<String> = parts.iter().map(|p| part(p).to_string()).collect();
            format!(
                "You wrote {}, and no source backs it yet: say how you know, or a save refuses it.",
                listed(&what)
            )
        }
        Reason::Pulled { section, page: p } => {
            let what = match section {
                CarrySection::Description => "The description",
                CarrySection::ReturnValues => "What it returns",
                CarrySection::Errors => "The errors",
            };
            match p {
                Some(p) => format!("{what} is pulled from FreeBSD's {}.", page(p)),
                None => format!("{what} is pulled from the FreeBSD page that matches it."),
            }
        }
        Reason::Written => "Written, with its source.".into(),
        Reason::Settled => match s.state {
            StepState::Done => "Nothing of it is open.".into(),
            _ => String::new(),
        },
        Reason::Ready { open } => {
            if open.is_empty() {
                "Marked ready.".into()
            } else {
                format!("Marked ready; still open: {}.", first_of(open))
            }
        }
        Reason::NotReady {
            open, exhausted, ..
        } => {
            if let Some(t) = take {
                if open.is_empty() {
                    return "Every value has a source and no measurement is pending.".into();
                }
                return format!("{}. Still open: {}.", proposed(s, t), first_of(open));
            }
            match (open.is_empty(), exhausted) {
                (true, _) => "Nothing it rests on is open.".into(),
                (false, true) => format!(
                    "Still open: {}. Only your choices are left.",
                    first_of(open)
                ),
                (false, false) => format!("Still open: {}.", first_of(open)),
            }
        }
        Reason::LibcAgrees { page: p } => format!(
            "libc declares it: FreeBSD's {} agrees with everything measured, so no header here \
             does.",
            page(p)
        ),
        Reason::LibcDisagrees { page: p } => format!(
            "libc declares it, and FreeBSD's {} does not match what the code shows, so nothing \
             here declares it.",
            page(p)
        ),
        Reason::Libc => "libc declares it, and no FreeBSD page here gives its declaration.".into(),
        Reason::Other => plain(&s.why),
    }
}

/// The first three of what is open, the rest counted.
fn first_of(open: &[Element]) -> String {
    let mut out: Vec<String> = Vec::new();
    for e in open {
        let w = element(e);
        if !out.contains(&w) {
            out.push(w);
        }
    }
    if out.len() > 3 {
        let more = out.len() - 3;
        out.truncate(3);
        out.push(format!("{more} more"));
    }
    listed(&out)
}

/// Where the argument goes, as a clause after the proposal: `the code hands argument 2 to rename
/// untouched`.
fn flow_clause(position: usize, to: &str, callee_position: usize, moved: bool) -> String {
    let a = argument(position);
    let to = callee(to);
    if !moved && position == callee_position {
        format!("the code hands {a} to {to} untouched")
    } else {
        format!(
            "the code hands {a} to {to} as its {}",
            argument(callee_position)
        )
    }
}

/// Why the tool cannot finish an argument count (board `NoMeasurement`): what the code shows at
/// least, and why nothing shows the most.
pub fn no_measurement(floor: Option<u32>, s: &Step) -> String {
    let least = match floor {
        Some(0) | None => "The code shows no argument in use.".to_string(),
        Some(f) => format!("The code shows at least {f}."),
    };
    let why = |ways: &[&Way]| {
        if ways.contains(&&Way::NewCallers) {
            "because nothing in the store calls this function"
        } else {
            "because its callers do not show one"
        }
    };
    let ways_of = |e: &Element| -> Vec<&Way> {
        s.open
            .iter()
            .filter(|o| o.element == *e)
            .flat_map(|o| &o.ways)
            .collect()
    };
    if s.open.iter().any(|o| o.element == Element::MostArguments) {
        let why = why(&ways_of(&Element::MostArguments));
        return format!(
            "{least} The tool cannot find the upper limit, {why}. Waiting will not change that."
        );
    }
    // ATL-78 follow-up: the float or the stack count is what is open.
    let open: Vec<&Element> = [Element::MostFloat, Element::MostStack]
        .iter()
        .filter(|e| s.open.iter().any(|o| o.element == **e))
        .collect();
    let place = match open.as_slice() {
        [Element::MostFloat] => "in floating-point registers",
        [Element::MostStack] => "on the stack",
        _ => "in floating-point registers or on the stack",
    };
    let ways: Vec<&Way> = open.iter().flat_map(|e| ways_of(e)).collect();
    if ways.iter().all(|w| **w == Way::You) {
        format!(
            "{least} Its callers bound how many arguments reach it {place} only from above, and \
             nothing measures how many it uses. Waiting will not change that."
        )
    } else {
        format!(
            "{least} The tool cannot find how many arguments reach it {place}, {}. Waiting will \
             not change that.",
            why(&ways)
        )
    }
}

/// What the card's no-proposal box says after "No proposal." (boards `StepVariants`, `Unnamed`):
/// why nothing is proposed, by the step's kind and what its evidence says of FreeBSD's pages;
/// where something proposes a value no edit can take yet, why not.
pub fn no_proposal(
    kind: &str,
    nid: &str,
    untakeable: Option<&str>,
    evidence: &[EvidenceEntry],
) -> String {
    if let Some(why) = untakeable {
        return format!("{}.", cap(plain(why).trim_end_matches('.')));
    }
    let no_page = evidence.iter().any(|e| e.fact == Fact::NoPage);
    let pages = if no_page {
        "No FreeBSD page matches this function"
    } else {
        "No FreeBSD page names it"
    };
    match kind {
        "name" => format!("No name the tool knows hashes to {nid}."),
        "param" => format!("{pages}, and the code hands it to no function that names it."),
        "returns" | "doc" | "errors" if no_page => format!("{pages}."),
        _ => "Nothing the tool reads proposes one.".into(),
    }
}

/// Why the card asks to pick one of several proposals (board `StepVariants`): what they agree
/// and disagree on, each a name and a type where one is given. A proposal that gives no type (a
/// syscall's parameter, named by syscalls.master and typed by nothing the chain reads) says
/// nothing of the type, so it disagrees with no type.
pub fn disagree(proposals: &[(&str, Option<&str>)]) -> String {
    let names: std::collections::BTreeSet<&str> = proposals.iter().map(|p| p.0).collect();
    let types: std::collections::BTreeSet<&str> = proposals
        .iter()
        .filter_map(|p| p.1.map(str::trim))
        .collect();
    let n = match proposals.len() {
        2 => "Two sources".to_string(),
        k => format!("{k} sources"),
    };
    match (names.len(), types.len()) {
        (1, t) if t > 1 => format!("{n} agree on the name and disagree on the type."),
        (_, 0 | 1) => format!("{n} disagree on the name."),
        _ => format!("{n} disagree on the name and the type."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{Edit, FunctionId, Open, Origin};

    /// ATL-65: sce_symbols' source says the commit it carries, its first twelve digits; the
    /// control, another commit says another.
    #[test]
    fn sce_symbols_source_says_the_commit_it_carries() {
        let pin = By::SceSymbols {
            commit: "fe2cc2948e014f62c878a98c4dc7a53ecf4c6f75".into(),
        };
        assert_eq!(
            by(&pin),
            "sce_symbols at fe2cc2948e01, its hash is this NID"
        );
        assert_eq!(
            name_by(&[pin]),
            "sce_symbols at fe2cc2948e01, its hash is this NID"
        );
        let other = By::SceSymbols {
            commit: "5ce5000000000000000000000000000000000000".into(),
        };
        assert!(by(&other).contains("5ce500000000"));
    }

    fn step(kind: &str, position: Option<usize>, reason: Reason) -> Step {
        Step {
            label: kind.into(),
            text: String::new(),
            state: StepState::Current,
            why: "arg 1 name — a person: a parameter name, with its source".into(),
            reason,
            held: None,
            kind: kind.into(),
            position,
            form: true,
            open: vec![],
            notes: vec![],
            take: None,
            origin: None,
        }
    }

    fn take(by: By) -> StepTake {
        StepTake {
            value: "const char *to".into(),
            from: vec!["FreeBSD 11 rename(2)".into()],
            by: vec![by],
            edit: Edit::Ready {
                function: FunctionId {
                    library: "libkernel".into(),
                    function: "52NcYU9+lEo".into(),
                },
                ready: true,
            },
            origin: Origin::Freebsd,
        }
    }

    fn entry(fact: Fact) -> EvidenceEntry {
        EvidenceEntry {
            fact,
            origin: Some(Origin::Measured),
            at: vec![],
            precise: String::new(),
        }
    }

    fn freebsd() -> By {
        By::Page {
            page: "rename(2)".into(),
            tree: "FreeBSD 11".into(),
        }
    }

    /// Board Unnamed's card: a name found among the image's strings says the tool tried them all
    /// and the hash is the proof. The control: a string proposing an argument's name is not "every
    /// string in the image".
    #[test]
    fn a_name_from_a_string_says_every_string_was_tried() {
        let by = By::SonyString {
            text: "sceTinyLogs".into(),
            image: "libSceTiny.sprx".into(),
        };
        assert_eq!(
            reason(
                &step("name", None, Reason::NoEntry),
                "Zvyo9tPRsR8",
                Some(&take(by.clone())),
                &[]
            ),
            "The console knows it only by a code, Zvyo9tPRsR8. The tool tried every string in the \
             image, and this one hashes to the code."
        );
        assert_eq!(
            reason(
                &step("param", Some(0), Reason::Yours),
                "Zvyo9tPRsR8",
                Some(&take(by)),
                &[]
            ),
            "A string in Sony's image names it."
        );
    }

    /// Board Main's card: FreeBSD's proposal and what the code does with the argument, in one
    /// sentence, the argument counted from 1. The controls: without the flow the sentence ends
    /// after the proposal, and the backend's machine paragraph is never the reason.
    #[test]
    fn the_card_says_board_main_s_sentence() {
        let s = step("param", Some(1), Reason::Yours);
        let flow = entry(Fact::Flow {
            position: 1,
            callee: "rename".into(),
            callee_position: 1,
            moved: false,
        });
        let t = take(freebsd());
        assert_eq!(
            reason(&s, "52NcYU9+lEo", Some(&t), std::slice::from_ref(&flow)),
            "FreeBSD declares it this way, and the code hands argument 2 to rename untouched."
        );
        assert_eq!(
            reason(&s, "52NcYU9+lEo", Some(&t), &[]),
            "FreeBSD declares it this way."
        );
        // Another argument's flow is not this one's.
        let other = entry(Fact::Flow {
            position: 0,
            callee: "rename".into(),
            callee_position: 0,
            moved: false,
        });
        assert_eq!(
            reason(&s, "52NcYU9+lEo", Some(&t), &[other]),
            "FreeBSD declares it this way."
        );
        assert!(!reason(&s, "52NcYU9+lEo", None, &[flow]).contains("a person"));
    }

    /// Board Main's evidence sentences. The control: a value moved into another argument says
    /// which, not "untouched".
    #[test]
    fn the_evidence_says_board_main_s_sentences() {
        assert_eq!(
            flow(1, "rename", 1, false),
            "Argument 2 goes to rename untouched."
        );
        assert_eq!(
            flow(1, "sceTinyTakesPath", 0, true),
            "Argument 2 goes to sceTinyTakesPath as its argument 1."
        );
        assert_eq!(
            fact(&Fact::CallSites {
                count: 9,
                corpora: vec!["system".into(), "games".into()]
            }),
            "Call sites in system modules and games."
        );
        assert_eq!(
            fact(&Fact::Wrapper {
                syscall: 128,
                name: Some("rename".into())
            }),
            "A thin wrapper over system call 128 (rename)."
        );
        assert_eq!(
            fact(&Fact::SyscallStub { syscall: 20 }),
            "A stub of system call 20."
        );
    }

    /// How the callers use the result: every read at one width, in one sentence naming the sets
    /// of programs, and each call site named with its corpus and address. The controls: a mixed
    /// use counts each kind, an extension and an address use are said, and no call site reached
    /// says so rather than "none reads it".
    #[test]
    fn the_result_use_says_how_the_callers_use_the_result() {
        let uses = |reads: Vec<(u64, u64)>, sign, address, overwritten| Fact::ResultUse {
            sites: reads.iter().map(|(_, k)| k).sum::<u64>() + address + overwritten,
            corpora: vec!["cusa-01234".into(), "cusa-05678".into()],
            reads,
            sign_extended: sign,
            zero_extended: 0,
            address,
            overwritten,
            returned: 0,
            call_before: 0,
        };
        assert_eq!(
            fact(&uses(vec![(32, 2)], 0, 0, 0)),
            "2 call sites, in cusa-01234 and cusa-05678, read the result as 32 bits; none sign- \
             or zero-extends it, none uses it as an address."
        );
        assert_eq!(
            fact(&uses(vec![(32, 2), (8, 1)], 1, 1, 1)),
            "5 call sites, in cusa-01234 and cusa-05678, use the result: 2 read it as 32 bits, \
             1 as 8 bits, 1 uses it as an address and 1 writes over it before reading it; 1 \
             sign-extends it."
        );
        assert_eq!(
            fact(&uses(vec![], 0, 0, 0)),
            "No call site reached shows how the result is used."
        );
        let site = |corpus: Option<&str>| Where::Site {
            module: "eboot.bin".into(),
            function: "fn_1000".into(),
            address: 0x1024,
            corpus: corpus.map(str::to_string),
            opens: None,
        };
        assert_eq!(
            place(&site(Some("cusa-01234"))),
            "cusa-01234 eboot.bin fn_1000, 0x1024"
        );
        assert_eq!(place(&site(None)), "eboot.bin fn_1000, 0x1024");
    }

    /// ATL-86: the values the result takes, each as a person reads it, the ways out that leave
    /// none with why, and the callers' compares with their sets of programs. The controls: no
    /// way out read and no site says so, a site comparing with nothing says that, and a large
    /// value is its bits in hex.
    #[test]
    fn the_result_values_say_which_values_occur() {
        let v = |value: i64| ValueSeen {
            value,
            bits: 32,
            at: Vec::new(),
        };
        let values = |returned, unsettled, compared, sites| Fact::ResultValues {
            returned,
            unsettled,
            compared,
            sites,
            corpora: vec!["system".into(), "cusa-01234".into()],
        };
        assert_eq!(
            fact(&values(
                vec![v(-22), v(0)],
                vec![(NoValue::Call, 1)],
                vec![v(-22)],
                2
            )),
            "The code returns -22 or 0. 1 way out returns no constant: what a call returned. 2 \
             call sites, in system modules and cusa-01234, compare the result with -22."
        );
        assert_eq!(
            fact(&values(vec![], vec![], vec![], 0)),
            "No way out of the code is read."
        );
        assert_eq!(
            fact(&values(vec![v(1)], vec![], vec![], 1)),
            "The code returns 1. 1 call site, in system modules and cusa-01234, compares the \
             result with no constant."
        );
        assert_eq!("0x80020001", result_value(&v(0x80020001u32 as i32 as i64)));
        assert_eq!("-1", result_value(&v(-1)));
    }

    /// Board NoMeasurement: the least the code shows, and why nothing shows the most. The
    /// control: callers that prove no bound are said so, not "nothing calls it".
    #[test]
    fn the_card_says_board_no_measurement_s_sentence() {
        let mut s = step("arity", None, Reason::Yours);
        s.open = vec![Open {
            what: "integer ceiling".into(),
            methods: String::new(),
            person: false,
            element: Element::MostArguments,
            ways: vec![Way::NewCallers],
        }];
        assert_eq!(
            no_measurement(Some(1), &s),
            "The code shows at least 1. The tool cannot find the upper limit, because nothing in \
             the store calls this function. Waiting will not change that."
        );
        s.open[0].ways = vec![Way::NoneKnown];
        assert!(no_measurement(Some(1), &s).contains("its callers do not show one"));
    }

    /// No sentence says a key of measured/, an argument counted from 0, or a bound's internal
    /// word; an argument at position 0 is argument 1. The control: a key no word is known for is
    /// counted, not named.
    #[test]
    fn no_sentence_says_a_key_or_counts_from_zero() {
        let facts = [
            Fact::Count {
                of: Registers::Integer,
                floor: Some(2),
                ceiling: None,
                callers: 0,
            },
            Fact::Count {
                of: Registers::Float,
                floor: None,
                ceiling: Some(0),
                callers: 1,
            },
            Fact::Class {
                position: 0,
                class: "int".into(),
                callers: false,
            },
            Fact::Width {
                position: 0,
                bits: 32,
            },
            Fact::Use {
                position: 0,
                float: false,
                how: UseKind::ReadThrough,
            },
            Fact::Unsettled {
                what: vec![
                    "float_ceiling".into(),
                    "stack_ceiling".into(),
                    "ceiling".into(),
                ],
            },
            Fact::Open {
                element: Element::Argument {
                    position: 0,
                    part: ArgPart::Name,
                },
                ways: vec![Way::You],
            },
        ];
        for f in &facts {
            let s = fact(f);
            for bad in ["#0", "_ceiling", "floor", "ceiling", "arity", "[ps4"] {
                assert!(!s.contains(bad), "{bad} in {s:?}");
            }
            if !matches!(f, Fact::Count { .. } | Fact::Unsettled { .. }) {
                assert!(s.to_lowercase().contains("argument 1"), "{s:?}");
            }
        }
        assert_eq!(
            fact(&Fact::Unsettled {
                what: vec!["float_ceiling".into(), "a_new_key".into()]
            }),
            "The measurement leaves open its floating-point arguments and 1 more thing."
        );
    }

    /// A second FreeBSD page with the same prototype says so (board Main), a different one its
    /// own. The control: the first is the prototype itself.
    #[test]
    fn a_second_page_with_the_same_prototype_says_so() {
        let p = |page: &str, proto: &str| EvidenceEntry {
            fact: Fact::PageAgrees {
                page: page.into(),
                prototype: Some(proto.into()),
            },
            origin: Some(Origin::Freebsd),
            at: vec![],
            precise: String::new(),
        };
        let proto = "int rename(const char *from, const char *to);";
        let said = entries(&[
            p("rename.2", proto),
            p("rename.2", proto),
            p("x.2", "int x(void);"),
        ]);
        assert_eq!(said, [proto, "The same names and types.", "int x(void);"]);
    }

    /// Who proposes, as the card's source line says it (board Main: `rename(2), FreeBSD 11`). The
    /// control: a flow names the callee, not the chain's machine words.
    #[test]
    fn the_source_line_says_the_page_and_its_tree() {
        assert_eq!(by(&freebsd()), "rename(2), FreeBSD 11");
        let flow = By::Flow {
            callees: vec!["sceTinyTakesPath".into()],
            named: Some("names".into()),
        };
        assert_eq!(
            by(&flow),
            "the code hands it to sceTinyTakesPath, whose argument is named so"
        );
        assert_eq!(super::page("lib/libc/sys/rename.2"), "rename(2)");
        assert_eq!(
            super::page("sys/kern/syscalls.master:270"),
            "syscalls.master, line 270"
        );
    }

    /// Board StepVariants: what two proposals agree and disagree on, and why nothing is proposed.
    /// The controls: names that differ are said so, and a page that matches the function but
    /// names no argument is not said to be missing.
    #[test]
    fn the_card_says_board_step_variants_sentences() {
        assert_eq!(
            disagree(&[("from", Some("const char *")), ("from", Some("char *"))]),
            "Two sources agree on the name and disagree on the type."
        );
        assert_eq!(
            disagree(&[("from", Some("char *")), ("path", Some("char *"))]),
            "Two sources disagree on the name."
        );
        // sceKernelStat's argument 2: stat(2)'s sb with its type, syscalls.master's ub with
        // none. A type not given is no disagreement on the type; the control, two types given
        // that differ, still is.
        assert_eq!(
            disagree(&[("sb", Some("struct stat *")), ("ub", None)]),
            "Two sources disagree on the name."
        );
        assert_eq!(
            disagree(&[("sb", Some("struct stat *")), ("ub", Some("void *"))]),
            "Two sources disagree on the name and the type."
        );
        let none = [entry(Fact::NoPage)];
        assert_eq!(
            no_proposal("param", "x", None, &none),
            "No FreeBSD page matches this function, and the code hands it to no function that \
             names it."
        );
        assert!(no_proposal("param", "x", None, &[]).starts_with("No FreeBSD page names it"));
        assert_eq!(
            no_proposal(
                "param",
                "x",
                Some("name the function first: every other choice hangs on its name"),
                &none
            ),
            "Name the function first: every other choice hangs on its name."
        );
    }

    /// ATL-55.12b, board Main's rows: the value held, never the backend's sentence about it. The
    /// control: an argument with no name yet says so, not an empty row.
    #[test]
    fn a_row_says_the_value_held() {
        let name = Held::Name {
            name: "sceKernelRename".into(),
            yours: true,
        };
        assert_eq!(held("name", &name), "sceKernelRename");
        let arg = Held::Param {
            name: Some("from".into()),
            ty: Some("const char *".into()),
        };
        assert_eq!(held("param", &arg), "const char *from");
        let pages = Held::Listed {
            items: vec!["a(2)".into(), "b(3)".into(), "c(3)".into()],
        };
        assert_eq!(held("see_also", &pages), "3 pages");
        assert_eq!(held("ready", &Held::Ready), "yes");
        let typed = Held::Param {
            name: None,
            ty: Some("int".into()),
        };
        assert_eq!(held("param", &typed), "int, no name yet");
        // An errno-wrapper's ERRORS pulled entry by entry says entries; the control: a section
        // pulled paragraph by paragraph says paragraphs.
        let pulled = |by_entry| Held::Pulled {
            section: atlas_api::CarrySection::Errors,
            page: None,
            paragraphs: 15,
            by_entry,
        };
        assert_eq!(held("errors", &pulled(true)), "FreeBSD's page, 15 entries");
        assert_eq!(
            held("errors", &pulled(false)),
            "FreeBSD's page, 15 paragraphs"
        );
    }

    /// Boards Main and NoMeasurement: the status line says what the list waits for. The control:
    /// the count settled, the arguments' types are what is waited for.
    #[test]
    fn the_status_line_says_what_the_list_waits_for() {
        assert_eq!(
            left_out(&LeftOut::Arguments {
                until: vec![Element::MostArguments, Element::MostFloat]
            }),
            "The argument list is left out until the argument count is settled."
        );
        assert_eq!(
            left_out(&LeftOut::Arguments {
                until: vec![Element::Argument {
                    position: 1,
                    part: ArgPart::Type
                }]
            }),
            "The argument list is left out until argument 2 has a type."
        );
        assert!(left_out(&LeftOut::Undeclared {
            needs: vec![Element::Name]
        })
        .contains("until it has a name"));
    }

    /// Board Main's ready evidence: values counted by where they come from, the steps named. The
    /// control: one value is said in the singular.
    #[test]
    fn ready_counts_values_by_their_source() {
        let steps = vec![
            StepRef {
                kind: "returns".into(),
                position: None,
            },
            StepRef {
                kind: "arity".into(),
                position: None,
            },
            StepRef {
                kind: "param".into(),
                position: Some(0),
            },
            StepRef {
                kind: "param".into(),
                position: Some(1),
            },
            StepRef {
                kind: "doc".into(),
                position: None,
            },
        ];
        let f = Fact::Sourced {
            count: 5,
            steps: steps.clone(),
        };
        assert_eq!(
            fact_of(&f, Some(Origin::Freebsd)),
            "5 values come from FreeBSD pages."
        );
        assert_eq!(
            steps_of(&steps),
            "returns, argument count, arguments 1 and 2, description"
        );
        let one = Fact::Sourced {
            count: 1,
            steps: vec![steps[0].clone()],
        };
        assert_eq!(
            fact_of(&one, Some(Origin::Measured)),
            "1 value was read from the code."
        );
    }

    /// Board StepVariants: the manual page is recommended over the kernel's table, and why. The
    /// control: two pages alike give no reason.
    #[test]
    fn why_the_first_is_said_where_the_sources_say() {
        let man = [freebsd()];
        let table = [By::Page {
            page: "syscalls.master:270".into(),
            tree: "FreeBSD 11".into(),
        }];
        assert!(why_first(&man, &[&table]).is_some_and(|w| w.contains("callers are promised")));
        assert_eq!(why_first(&man, &[&man]), None);
    }

    /// Board NoMeasurement's own reading, and board Unnamed's source line. The control: with no
    /// line read the sentence names none.
    #[test]
    fn the_reading_and_the_name_s_source_are_said() {
        assert_eq!(
            settle_yourself(Some("0x610"), Some(1)),
            "You read the code at 0x610 and it uses one argument. The header will say so, marked \
             as your reading and not as a measurement."
        );
        assert!(!settle_yourself(None, Some(2)).contains(" at "));
        assert_eq!(
            name_by(&[By::SonyString {
                text: "sceTinyTakesMode: bad mode".into(),
                image: "libSceTiny.sprx".into()
            }]),
            "a string in libSceTiny.sprx, checked against the code"
        );
    }
}
