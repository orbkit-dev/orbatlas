//! ATL-55.12: the sentences of the step card and the evidence, made from the facts atlas-api
//! carries (a fact's kind, an argument's position, who says so, where it is seen, the values), as
//! the boards word them (`Main`, `StepVariants`, `NoMeasurement`, `Unnamed`): arguments counted from
//! 1, no field of measured/ by its key, no firmware tag in a sentence. The backend's own wording is
//! each fact's `precise`, for a hover.

use atlas_api::{
    ArgPart, By, CarrySection, Element, EvidenceEntry, Fact, Reason, Registers, Step, StepState,
    StepTake, StructurePart, UseKind, Way, Where,
};

use super::{argument, cap, plain};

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
        By::SonyString { text } => format!("a string in Sony's image: \u{201c}{text}\u{201d}"),
        By::Run { run } => format!("console run {run}"),
        By::CallSite { image, at } => format!("a call site in {image} at {at}"),
        By::Reading { image, at } => format!("code you read, {image} at {at}"),
        By::Measured => "what the code shows".into(),
        By::KnownName { firmware } => match firmware {
            Some(f) => {
                format!("a list of known names (firmware {f}), checked against the code")
            }
            None => "a list of known names, checked against the code".into(),
        },
        By::Shares => "it shares a structure, a family of names or a caller with it".into(),
        By::Judgement => "your judgement".into(),
    }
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
/// `rename(2), FreeBSD 11`.
pub fn place(w: &Where) -> String {
    match w {
        Where::Code { module, address } => format!("{module}, {address:#x}"),
        Where::Site {
            module, function, ..
        } => format!("{module} {function}"),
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
        Fact::PageAgrees { page: p, prototype } => match prototype {
            Some(proto) => proto.clone(),
            None => format!("FreeBSD's {} has its shape.", page(p)),
        },
        Fact::NoPage => "No FreeBSD page has its shape.".into(),
        Fact::SeeAlso { pages } => {
            if pages.is_empty() {
                "No page is proposed.".into()
            } else {
                format!(
                    "Proposed: {}. Each shares a structure, a family of names or a caller with \
                     it.",
                    pages.join(", ")
                )
            }
        }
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
            other => out.push(fact(other)),
        }
    }
    out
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
        Some(By::SonyString { .. }) => "A string in Sony's image names it".into(),
        Some(By::KnownName { .. }) => {
            "A list of known names gives it, and it hashes to the code".into()
        }
        Some(By::Shares) => format!(
            "The tool proposes {} because it shares a structure, a family of names or a caller \
             with it",
            t.value
        ),
        Some(By::Judgement) => {
            "Every part of the prototype is done, so whether it is ready is your judgement".into()
        }
        Some(By::Run { .. }) => "A console run shows it".into(),
        Some(By::CallSite { .. }) => "A call site shows it".into(),
        Some(By::Reading { .. }) => "You read it so in the code".into(),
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
        Reason::NotReady { open, exhausted } => {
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
    let ways: Vec<&Way> = s
        .open
        .iter()
        .filter(|o| o.element == Element::MostArguments)
        .flat_map(|o| &o.ways)
        .collect();
    let why = if ways.contains(&&Way::NewCallers) {
        "because nothing in the store calls this function"
    } else {
        "because its callers do not show one"
    };
    format!("{least} The tool cannot find the upper limit, {why}. Waiting will not change that.")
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
/// and disagree on, each a name and a type where one is given.
pub fn disagree(proposals: &[(&str, Option<&str>)]) -> String {
    let names: std::collections::BTreeSet<&str> = proposals.iter().map(|p| p.0).collect();
    let types: std::collections::BTreeSet<Option<&str>> = proposals.iter().map(|p| p.1).collect();
    let n = match proposals.len() {
        2 => "Two sources".to_string(),
        k => format!("{k} sources"),
    };
    match (names.len(), types.len()) {
        (1, t) if t > 1 => format!("{n} agree on the name and disagree on the type."),
        (_, 1) => format!("{n} disagree on the name."),
        _ => format!("{n} disagree on the name and the type."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{Edit, FunctionId, Open, Origin};

    fn step(kind: &str, position: Option<usize>, reason: Reason) -> Step {
        Step {
            label: kind.into(),
            text: String::new(),
            state: StepState::Current,
            why: "arg 1 name — a person: a parameter name, with its source".into(),
            reason,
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
}
