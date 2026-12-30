//! The words of the source panel (board `Source`, ATL-55.14): what it asks, how it was opened,
//! each kind of source as the person picks it, a pick and what it backs as it will be recorded.

use atlas_api::{FormFor, Pick};

use super::plain;

/// How the panel was opened, as the line above its title says.
pub fn opened_with(how: Opened) -> &'static str {
    match how {
        Opened::Change => "Source · opened with \"change\"",
        Opened::Cite => "Source · a line cited from the code",
        Opened::Required => "Source · required",
    }
}

/// How the source panel was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    /// "change" beside the source line.
    Change,
    /// A line of the code cited for the step.
    Cite,
    /// No source is offered and one is required: "say how you know".
    Required,
}

/// The panel's question: `How do you know argument 2 is const char *to?`; a long value is not
/// repeated (`How do you know the description?`).
pub fn source_question(subject: &str, said: Option<&str>) -> String {
    let subject = plain(subject);
    match said.map(str::trim).filter(|s| short(s)) {
        Some(s) => format!("How do you know {subject} is {s}?"),
        None => format!("How do you know {subject}?"),
    }
}

/// A value short enough to repeat in a question.
fn short(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 48 && !s.contains('\n')
}

/// What a step is about, as the panel's question names it: `argument 2`, `the description`.
pub fn step_subject(step_words: &str) -> String {
    if step_words.starts_with("argument") || step_words.starts_with("the ") {
        step_words.to_string()
    } else {
        format!("the {step_words}")
    }
}

/// What a family's type panel asks the source of: the set's type (its base), not its binding,
/// though the form is the binding's (decision-24).
pub fn base_subject(set: &str) -> String {
    format!("the type of the set {set}")
}

/// What the panel says under its question: whether a source already given is picked for you.
pub fn source_about(of: &FormFor, reused: bool) -> &'static str {
    match (of, reused) {
        (FormFor::Part { .. }, true) => {
            "The last source used on this function is picked for you, so most steps never open this."
        }
        (_, true) => "A source already given is picked for you; pick another here.",
        (_, false) => "Nothing says it yet: pick where you know it from.",
    }
}

/// A kind of source as its card is titled, where some of it is already given (`already`) or not.
pub fn source_option(kind: &str, already: bool, label: &str) -> String {
    match (kind, already) {
        ("freebsd", true) => "A page already on this function".into(),
        ("freebsd", false) => "A FreeBSD page".into(),
        ("reading", _) => "The line selected in the code".into(),
        ("console-run", _) => "A console run".into(),
        ("sony-string", _) => "A string in Sony's image".into(),
        ("call-site", _) => "A call site".into(),
        ("argument-flow", _) => "Where an argument goes".into(),
        ("measurement", _) => "A measured fact".into(),
        _ => plain(label),
    }
}

/// The last answer of a card whose kind is already given: a source of the kind not given yet.
pub fn another_of(kind: &str) -> &'static str {
    match kind {
        "freebsd" => "another page, or another line of one",
        "reading" => "another address",
        "console-run" => "another run",
        "sony-string" => "another string",
        "call-site" => "another call site",
        _ => "another one",
    }
}

/// The line selected in the code, as the reading's card shows it: `0x162e4  call rename`.
pub fn selected_line(address: Option<u64>, text: Option<&str>) -> String {
    match (address, text.map(str::trim).filter(|t| !t.is_empty())) {
        (Some(a), Some(t)) => format!("{a:#x}  {t}"),
        (Some(a), None) => format!("{a:#x}"),
        (None, _) => NO_INSTRUCTION.into(),
    }
}

/// Why the reading's card has no line to take.
pub const NO_LINE: &str = "no line is selected in the code view: select one, or type an address";
pub const NO_INSTRUCTION: &str =
    "this line of the C prints no instruction: select one that does, or its line in the listing";

/// Where a source already given backs: `backs from's name, to's name`.
pub fn backs_now(backs: &[String]) -> Option<String> {
    (!backs.is_empty()).then(|| plain(&format!("backs {}", backs.join(", "))))
}

/// A pick in words, as the source line of a card or a panel says it.
pub fn pick_words(pick: &Pick) -> String {
    let kind = pick.get("kind").map(String::as_str).unwrap_or("");
    let at = |k: &str| pick.get(k).cloned().unwrap_or_default();
    match kind {
        "reading" => format!("code you read: {} {}", pick_image(pick), at("at")),
        "model-reading" => format!(
            "model {} read {} at {}: {}",
            at("model"),
            at("image"),
            at("at"),
            at("insn")
        ),
        "freebsd" => format!("FreeBSD's {}:{}", at("file"), at("line")),
        "console-run" => format!("a console run: {}", at("run")),
        "model-run" => format!(
            "model {} by a console run: {}, {}",
            at("model"),
            at("run"),
            at("tag")
        ),
        "sony-string" => format!("a string in {}: {}", at("image"), at("text")),
        "call-site" => format!("a call site: {} {}", pick_image(pick), at("at")),
        "argument-flow" => format!("where the argument goes: {}", at("chain")),
        "measurement" => format!("measured: {}", at("fact")),
        other => plain(other),
    }
}

/// What will be recorded: the source and every part it backs, `FreeBSD 11 rename(2) · to's name
/// and to's type`.
pub fn recorded(source: &str, parts: &[String]) -> String {
    let parts = match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    if parts.is_empty() {
        plain(source)
    } else {
        plain(&format!("{source} · {parts}"))
    }
}

/// A source form with no matching evidence.
pub const NOTHING_FOUND: &str = "Nothing found to back this. Add your own: select the line in the code that shows it, or pick another source.";

/// Why Use this source cannot be pressed.
pub const PICK_FIRST: &str = "pick a source first";
pub const FIX_FIRST: &str = "fix what is refused first";
/// Why an edit waits while its source panel is open.
pub const PANEL_OPEN: &str = "the source panel is open: Use this source, or Cancel it, first";

/// ATL-84: an image a source names, with the title or the applications it is of where it lies in
/// a caller corpus: `libSceTiny.sprx`, `eboot.bin of CUSA05952`, `NPXS20001/eboot.bin of Sony's
/// applications`.
pub fn image_in(corpus: Option<&str>, image: &str) -> String {
    use atlas_api::CorpusKind;
    match corpus.map(CorpusKind::of) {
        None => image.to_string(),
        Some(CorpusKind::Title { title }) => format!("{image} of {title}"),
        Some(CorpusKind::Sony) => format!("{image} of Sony's applications"),
        Some(CorpusKind::Other { id }) => format!("{image} of the corpus {id}"),
    }
}

/// The image a pick names, as [`image_in`] says it.
fn pick_image(pick: &Pick) -> String {
    image_in(
        pick.get("corpus").map(String::as_str),
        pick.get("image").map_or("", String::as_str),
    )
}

/// ATL-84: why a line of a caller corpus's code cannot be cited for a form that takes no reading.
pub fn no_corpus_reading(c: &atlas_api::CorpusImage) -> String {
    format!(
        "This source takes no code you read, so a line of {} cannot be cited for it.",
        image_in(Some(&c.corpus), &c.image)
    )
}

/// ATL-84: the reading's image row where its line was taken from a caller corpus's code.
pub fn corpus_row(c: &atlas_api::CorpusImage) -> String {
    cited_row(Some(&c.corpus), &c.image)
}

/// The reading's image row where its line was taken from code of an image the form offers not:
/// a caller corpus's (read only), or another library's.
pub fn cited_row(corpus: Option<&str>, image: &str) -> String {
    match corpus {
        Some(_) => format!(
            "{}, where the line is read (read only)",
            image_in(corpus, image)
        ),
        None => format!("{image}, where the line is read"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_repeats_a_short_value_only() {
        assert_eq!(
            source_question("argument 2", Some("const char *to")),
            "How do you know argument 2 is const char *to?"
        );
        // The control: a paragraph is not repeated.
        let long = "The rename system call causes the link named from to be renamed as to.";
        assert_eq!(
            source_question("the description", Some(long)),
            "How do you know the description?"
        );
    }

    #[test]
    fn what_is_recorded_names_every_part() {
        assert_eq!(
            recorded(
                "FreeBSD 11 rename(2)",
                &["to's name".into(), "to's type".into()]
            ),
            "FreeBSD 11 rename(2) · to's name and to's type"
        );
        // The control: no part, the source alone.
        assert_eq!(
            recorded("FreeBSD 11 rename(2)", &[]),
            "FreeBSD 11 rename(2)"
        );
    }
}
