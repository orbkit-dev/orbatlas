//! ATL-55.4, what the redesign's result panel and step card show (docs/ui/redesign.md 2, 5.4): a
//! function's part of what the generator writes now, unsaved edits included, and the same with an
//! edit tried and not applied (the after-preview), each by the generator's own code; and who says
//! so, as one of the kinds of source.

use serde::{Deserialize, Serialize};

use crate::{DiffLine, Edit, FunctionId, InHeader, Source};

/// Who says so (the redesign's rule 8): the tool read it from the code, it is taken from
/// FreeBSD's page or header, or it is a person's or a model's reading. A front end words it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Measured,
    Freebsd,
    Person,
    Model,
}

/// What an origin is where none is recorded: measured.
pub(crate) fn measured() -> Origin {
    Origin::Measured
}

impl Origin {
    pub const ALL: [Origin; 4] = [
        Origin::Measured,
        Origin::Freebsd,
        Origin::Person,
        Origin::Model,
    ];

    /// The origin of a source by its kind, as a pick and a chip name it (`reading`, `freebsd`,
    /// `console-run`, …): a reading belongs to its person or model, FreeBSD's is FreeBSD's,
    /// and the remaining kinds are something the tool or a console measured.
    pub fn of_kind(kind: &str) -> Origin {
        match kind {
            "reading" => Origin::Person,
            "model-reading" | "model-run" => Origin::Model,
            "freebsd" => Origin::Freebsd,
            _ => Origin::Measured,
        }
    }

    /// The origin of `source`.
    pub fn of(source: &Source) -> Origin {
        match source {
            Source::Reading { .. } => Origin::Person,
            Source::ModelReading { .. } | Source::ModelRun { .. } => Origin::Model,
            Source::Freebsd { .. } => Origin::Freebsd,
            Source::ConsoleRun { .. }
            | Source::SonyString { .. }
            | Source::CallSite { .. }
            | Source::ArgumentFlow { .. }
            | Source::Measurement { .. }
            | Source::SonyName { .. }
            | Source::SonyConstant { .. } => Origin::Measured,
        }
    }
}

/// A function's part of what the generator writes now, unsaved edits included: its lines of its
/// library's header and its manual page, each exactly as written, the page also as the Manual view
/// shows it, and whether the header says everything its names entry does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionResult {
    pub function: FunctionId,
    /// The header it is declared in: `libSceTiny.h`.
    pub file: String,
    /// Its lines of that header as the generator writes them: the evidence link, its comment block
    /// and its declaration, the C++ spelling with it where there is one. Empty where the header
    /// declares nothing of it.
    pub header: Vec<String>,
    /// Why the header declares nothing of it, where it does not.
    pub none: Option<String>,
    /// Its manual page as the generator writes it (mdoc); empty where none is written.
    pub manual: Vec<String>,
    /// Why no manual page is written for it, where none is; or why it is not rendered.
    pub manual_none: Option<String>,
    /// That page as the Manual view shows it: rendered to Markdown by the pinned mandoc, by the
    /// one path the Manual view's page is (docs/ui/redesign.md 11.4: the documentation steps
    /// show the page, not its mdoc). Empty where none is written or rendered.
    #[serde(default)]
    pub page: Vec<String>,
    /// The declaration the header carries, and why it is not the names entry's as written where
    /// it is not (ATL-54's): what "Matches everything you entered" rests on.
    pub in_header: Option<InHeader>,
    /// Whether the generator writes its library's header and pages now (rule 2): the lines above
    /// are the function's, and a contradiction anywhere in its library's names stops the whole
    /// library being written (ATL-56.1).
    #[serde(default)]
    pub written: Written,
    /// Why the header writes less than the entry says, as a fact (ATL-55.12b); `None` where it
    /// writes it all. `none` and `in_header.differs` stay its precise wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left_out: Option<crate::LeftOut>,
    /// What the header would write less of than the entry says, by the generator's own verdict:
    /// the one the ready step's refusal carries ([`crate::Reason::NotReady`]), so the status line
    /// says what ready says (ATL-78). `None` where the header writes all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub writes_less: Option<crate::WritesLess>,
}

/// Whether a function's lines are written now: its library's check, made once per revision.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    /// Why no header of the library is written now, where none is.
    pub header: Option<String>,
    /// Why no page of the library is written now, where none is (wherever no header is).
    pub manual: Option<String>,
    /// For an edit tried (the after-preview): the check is not made for it; `header` and
    /// `manual` say what it says now, and the edit is checked when applied.
    pub when_applied: bool,
    /// The check's faults the header is refused for, each with where it is fixed, where the
    /// library's check refuses it: what tells work not finished from a contradiction.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faults: Vec<crate::SaveFault>,
}

/// An edit tried and not applied (the after-preview, the redesign's rule 2): what the function's
/// part of the header and its manual page would become, each a difference from what they are now,
/// and the result whole after it. A refused edit is answered with its refusal, as the command
/// would be; nothing of the trial is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditPreview {
    pub edit: Edit,
    /// The function's lines of the header, before and after: every line, each the same, removed
    /// or added; empty where the header would not change.
    pub header: Vec<DiffLine>,
    /// Its manual page as rendered ([`FunctionResult::page`]), before and after, likewise every
    /// line: the same renderer both sides, so only what the page shows differs; empty where the
    /// page would not change.
    pub manual: Vec<DiffLine>,
    /// The result as the edit would leave it: what [`crate::Atlas::result`] answers once the edit
    /// is made.
    pub after: FunctionResult,
}

impl Edit {
    /// The function whose names entry the edit changes, for the edits of a function's entry: what
    /// an after-preview is of. `None` for every other edit.
    pub fn function(&self) -> Option<&FunctionId> {
        match self {
            Edit::Batch { edits } => {
                let f = edits.first()?.function()?;
                edits.iter().all(|e| e.function() == Some(f)).then_some(f)
            }
            Edit::FunctionName { function, .. }
            | Edit::Param { function, .. }
            | Edit::Returns { function, .. }
            | Edit::Doc { function, .. }
            | Edit::ReturnsDoc { function, .. }
            | Edit::Error { function, .. }
            | Edit::FreebsdPage { function, .. }
            | Edit::Arity { function, .. }
            | Edit::Variadic { function, .. }
            | Edit::NoArguments { function }
            | Edit::Carry { function, .. }
            | Edit::Paragraph { function, .. }
            | Edit::SeeAlso { function, .. }
            | Edit::Ready { function, .. }
            | Edit::Note { function, .. }
            | Edit::TakeSuggestion { function, .. }
            | Edit::AcceptFlow { function, .. }
            | Edit::Take { function, .. } => Some(function),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reading is the person's, FreeBSD's line FreeBSD's, everything else measured, by the kind
    /// as by the source; the control: a reading is not FreeBSD's.
    #[test]
    fn an_origin_is_the_source_s_kind() {
        let reading = Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: "0x4".into(),
        };
        let line = Source::Freebsd {
            commit: "c".into(),
            file: "f".into(),
            line: 1,
        };
        let run = Source::ConsoleRun { run: "r".into() };
        let by_a_run = Source::ModelRun {
            model: "synthetic/model".into(),
            run: "r".into(),
            tag: "t".into(),
        };
        assert_eq!(Origin::of(&by_a_run), Origin::Model);
        assert_eq!(Origin::of_kind(&by_a_run.pick()["kind"]), Origin::Model);
        assert_eq!(Source::from_pick(&by_a_run.pick()), Ok(by_a_run));
        for s in [&reading, &line, &run] {
            assert_eq!(Origin::of(s), Origin::of_kind(&s.pick()["kind"]));
        }
        assert_eq!(Origin::of(&reading), Origin::Person);
        assert_eq!(Origin::of(&line), Origin::Freebsd);
        assert_eq!(Origin::of(&run), Origin::Measured);
        assert_eq!(Origin::of_kind("argument-flow"), Origin::Measured);
        assert_ne!(Origin::of(&reading), Origin::Freebsd);
    }

    /// The edits of a function's entry name it, and no other edit does; the control: an edit of
    /// annotations/ names none.
    #[test]
    fn an_entry_s_edit_names_its_function() {
        let f = FunctionId::base("libSceTiny", "MJ0kZzetO8g");
        let ready = Edit::Ready {
            function: f.clone(),
            ready: true,
        };
        assert_eq!(ready.function(), Some(&f));
        let doc = Edit::ReturnsDoc {
            function: f.clone(),
            text: "0 on success".into(),
            source: Source::ConsoleRun { run: "r".into() },
            also: vec![],
        };
        assert_eq!(doc.function(), Some(&f));
        assert_eq!(Edit::Undo.function(), None);
        assert_eq!(
            Edit::Split {
                layout: "k".into(),
                at: 4
            }
            .function(),
            None
        );
    }
}
