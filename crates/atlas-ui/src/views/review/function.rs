//! The function review: choices retain their API identities and line references. No C spelling
//! is used to discover another occurrence of a choice, and no data is inferred from the board.

use atlas_api::{
    Atlas, Review, ReviewChoice, ReviewChoiceKind, ReviewDetail, ReviewFunction, Source,
};
use egui::{Id, Key, RichText, Ui};

use super::{diff, fold, lines_box, small, ReviewView, Selection, Tab};
use crate::atoms::{Button, ButtonKind, Mark};
use crate::blocks::code_view::{CodeToken, Ink as CodeInk, Look, Mark as CodeMark, Row, RowKind};
use crate::blocks::CodeView;
use crate::theme::{Ink, Tokens};
use crate::words;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum CodeMode {
    #[default]
    After,
    Before,
    Diff,
}

/// One table selection, using the entry identity rather than its new spelling.
fn choice_label(choice: &ReviewChoice) -> String {
    format!("Review choice {} · {}", choice.entry, choice.field)
}

fn group(kind: &ReviewChoiceKind) -> &'static str {
    match kind {
        ReviewChoiceKind::Name | ReviewChoiceKind::Returns => "Function",
        ReviewChoiceKind::Parameter { .. } => "Parameters",
        ReviewChoiceKind::Local { .. } => "Locals",
        ReviewChoiceKind::Global { .. } => "Globals",
        ReviewChoiceKind::Structure { .. } | ReviewChoiceKind::Field { .. } => "Structures",
        ReviewChoiceKind::Other => "Other choices",
    }
}

fn what(choice: &ReviewChoice) -> String {
    match &choice.kind {
        ReviewChoiceKind::Parameter { position } => {
            format!("argument {} · {}", position + 1, choice.field)
        }
        ReviewChoiceKind::Local { storage } => format!("{storage} · {}", choice.field),
        ReviewChoiceKind::Global { address } => format!("{address} · {}", choice.field),
        ReviewChoiceKind::Field { offset, .. } => format!("{offset} · {}", choice.field),
        _ => words::plain(&choice.field),
    }
}

fn author(source: &Source) -> &str {
    match source {
        Source::ModelReading { model, .. } => model,
        Source::Reading { .. } => "person",
        Source::Measurement { .. } => "measured",
        Source::Freebsd { .. } => "FreeBSD",
        _ => "source recorded",
    }
}

/// Both the spelling and the identity-bound API line must match. A same-spelled local elsewhere
/// must never acquire a link to this choice.
fn choice_at(
    detail: &ReviewDetail,
    line: usize,
    token: &atlas_api::Token,
    preferred: Option<usize>,
) -> Option<usize> {
    if matches!(
        token.kind,
        atlas_api::TokenKind::Comment | atlas_api::TokenKind::Constant
    ) {
        return None;
    }
    let matches = |choice: &ReviewChoice| {
        choice.identifier.as_deref() == Some(token.text.as_str())
            && choice.identifier_lines.contains(&line)
    };
    preferred
        .filter(|i| detail.choices.get(*i).is_some_and(matches))
        .or_else(|| detail.choices.iter().position(matches))
}

fn prototype(detail: &ReviewDetail, after: bool) -> Option<String> {
    detail
        .c_rows
        .iter()
        .filter_map(|row| {
            if after {
                row.there.as_ref()
            } else {
                row.here.as_ref()
            }
        })
        .find(|line| line.contains('(') && !line.trim_start().starts_with(['/', '*']))
        .cloned()
}

impl ReviewView {
    pub(super) fn shortcuts(&mut self, ui: &Ui, atlas: &dyn Atlas, review: Option<&Review>) {
        self.shortcut = None;
        if review.is_none_or(|r| r.mine.is_some()) || ui.ctx().text_edit_focused() {
            return;
        }
        // Review's keys are consumed once per frame, and never while a field is being edited.
        const KEYS: &[Key] = &[Key::J, Key::K, Key::N, Key::O, Key::R];
        self.shortcut = KEYS.iter().copied().find(|key| {
            ui.ctx()
                .input_mut(|i| i.consume_key(egui::Modifiers::NONE, *key))
        });
        match self.shortcut {
            Some(Key::J) => self.next_function(atlas, true, false),
            Some(Key::K) => self.next_function(atlas, false, false),
            Some(Key::N) => self.next_function(atlas, true, true),
            _ => {}
        }
    }

    pub(super) fn next_function(&mut self, atlas: &dyn Atlas, forward: bool, unread: bool) {
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        if functions.is_empty() {
            return;
        }
        let current = functions
            .iter()
            .position(|f| self.function() == Some(&f.id))
            .unwrap_or(functions.len() - 1);
        for step in 1..=functions.len() {
            let index = if forward {
                (current + step) % functions.len()
            } else {
                (current + functions.len() - step) % functions.len()
            };
            if !unread || functions[index].mark == atlas_api::ReviewMark::Unread {
                self.selection = Some(Selection::Function(functions[index].id.clone()));
                break;
            }
        }
    }

    pub(super) fn function_material(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        review: Option<&Review>,
    ) -> bool {
        let Some(review) = review.filter(|r| r.mine.is_none()) else {
            return false;
        };
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        let Some(function) = functions.iter().find(|f| self.function() == Some(&f.id)) else {
            return false;
        };
        let key = (
            review.pr.clone(),
            function.id.clone(),
            function.head.clone(),
        );
        if self.marking.as_ref() != Some(&key) {
            self.marking = Some(key);
            self.comment = match &function.mark {
                atlas_api::ReviewMark::Returned { comment } => comment.clone(),
                _ => String::new(),
            };
            self.mark_refusal = None;
            self.selected_choice = None;
            self.jump_code = false;
            self.jump_choice = false;
            self.expanded_diff = false;
            self.code_mode = CodeMode::After;
        }
        let detail = atlas.review_function_detail(atlas.revision(), &function.id);
        let old_name = detail
            .as_ref()
            .ok()
            .and_then(|d| {
                d.choices
                    .iter()
                    .find(|c| c.kind == ReviewChoiceKind::Name && c.before.is_some())
                    .and_then(|c| c.before.as_deref())
            })
            .unwrap_or(&function.id.function.function);
        small(
            ui,
            &format!("{} → {}", old_name, function.name),
            Ink::Bright,
        );
        small(
            ui,
            &words::function_decision(&function.name, &function.mark),
            Ink::Soft,
        );
        small(
            ui,
            &format!(
                "{} · {} · commit {}",
                function.id.function.library,
                words::review_function_image(&function.id),
                function.head.chars().take(12).collect::<String>()
            ),
            Ink::Muted,
        );
        for line in words::review_model_run(function) {
            small(ui, &line, Ink::Muted);
        }
        if review.merged {
            small(ui, words::MERGED_REVIEW, Ink::Green);
        }
        match detail {
            Ok(detail) => {
                for (after, label) in [(false, "Prototype before"), (true, "Prototype after")] {
                    if let Some(prototype) = prototype(&detail, after) {
                        small(
                            ui,
                            &format!("{label}: {prototype}"),
                            if after { Ink::Green } else { Ink::Muted },
                        );
                    }
                }
                self.choices(ui, &detail);
                self.open_items(ui, &detail);
                if self.tab == Tab::C {
                    self.code(ui, function, &detail);
                }
                for note in &detail.notes {
                    let t = Tokens::of(ui.ctx());
                    ui.label(
                        RichText::new(words::plain(note.lines().next().unwrap_or(note)))
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    )
                    .on_hover_text(words::plain(note));
                }
            }
            Err(why) => super::super::unread(ui, &why),
        }
        if !function.history.is_empty()
            && fold(
                ui,
                &mut self.expanded_history,
                (review.pr.clone(), function.id.clone()),
                words::REVIEW_DECISIONS,
            )
        {
            for decision in &function.history {
                small(ui, &words::review_history(decision), Ink::Muted);
            }
        }
        self.tab == Tab::C && super::gone(review).1.is_empty()
    }

    fn choices(&mut self, ui: &mut Ui, detail: &ReviewDetail) {
        small(
            ui,
            "Choices · select a row to read its evidence in the code",
            Ink::Bright,
        );
        if detail.choices.is_empty() {
            small(
                ui,
                "No structured choices recorded for this function.",
                Ink::Muted,
            );
        }
        let rows: Vec<_> = detail
            .choices
            .iter()
            .map(|choice| crate::blocks::choice_table::ChoiceRow {
                label: choice_label(choice),
                group: group(&choice.kind),
                what: what(choice),
                before: choice.before.clone().unwrap_or("—".into()),
                after: choice.after.clone().unwrap_or("—".into()),
                evidence: if choice.sources.is_empty() {
                    words::REVIEW_NO_CHOICE_SOURCE.into()
                } else {
                    choice
                        .sources
                        .iter()
                        .map(|s| words::source_said(&s.source))
                        .collect::<Vec<_>>()
                        .join("\n")
                },
                author: choice
                    .sources
                    .iter()
                    .map(|s| author(&s.source))
                    .collect::<Vec<_>>()
                    .join("\n"),
                warnings: choice.warnings.iter().map(|w| words::plain(w)).collect(),
            })
            .collect();
        let scroll = self.jump_choice.then_some(self.selected_choice).flatten();
        self.jump_choice = false;
        if let Some(index) = crate::blocks::choice_table::ChoiceTable::new(&rows)
            .selected(self.selected_choice)
            .scroll_to(scroll)
            .show(ui, Id::new(("review-choices", &self.marking)))
        {
            self.selected_choice = Some(index);
            self.jump_code = true;
            self.tab = Tab::C;
            self.code_mode = CodeMode::After;
        }
    }

    fn open_items(&self, ui: &mut Ui, detail: &ReviewDetail) {
        small(ui, "Left open", Ink::Bright);
        if detail.open_items.is_empty() {
            small(ui, "No open reasons recorded.", Ink::Muted);
        }
        for item in &detail.open_items {
            let state = match item.open {
                Some(true) => "open",
                Some(false) => "resolved",
                None => "status unavailable",
            };
            small(
                ui,
                &format!(
                    "{} · {state}: {}",
                    words::plain(&item.key),
                    words::plain(&item.reason)
                ),
                Ink::Soft,
            );
            for source in &item.sources {
                small(ui, &words::source_said(&source.source), Ink::Muted);
            }
        }
    }

    fn code(&mut self, ui: &mut Ui, function: &ReviewFunction, detail: &ReviewDetail) {
        ui.horizontal(|ui| {
            small(ui, "Code", Ink::Bright);
            for (label, mode) in [
                (words::REVIEW_AFTER, CodeMode::After),
                (words::REVIEW_BEFORE, CodeMode::Before),
                ("Diff", CodeMode::Diff),
            ] {
                if crate::blocks::shell::choice(ui, label, self.code_mode == mode).clicked() {
                    self.code_mode = mode;
                }
            }
        });
        match self.code_mode {
            CodeMode::Before => {
                let lines = detail
                    .c_rows
                    .iter()
                    .filter_map(|r| r.here.as_ref())
                    .map(|s| (Mark::Context, s.clone()))
                    .collect::<Vec<_>>();
                if lines.is_empty() {
                    small(ui, "Before C is unavailable.", Ink::Muted);
                }
                lines_box(ui, &lines, None, "review-before");
            }
            CodeMode::Diff => self.semantic_diff(ui, detail),
            CodeMode::After => {
                small(ui, "After this pull request · renamed identifiers underlined · evidence lines marked", Ink::Muted);
                let selected = self.selected_choice.and_then(|i| detail.choices.get(i));
                let scroll = self
                    .jump_code
                    .then(|| {
                        selected
                            .and_then(|c| c.evidence_lines.first().or(c.identifier_lines.first()))
                            .copied()
                    })
                    .flatten();
                let kinds = vec![RowKind::Line; detail.after_c.len()];
                let columns = detail
                    .after_c
                    .iter()
                    .map(|l| l.tokens.iter().map(|t| t.text.chars().count()).sum())
                    .max()
                    .unwrap_or(0);
                let out = CodeView::new(
                    Id::new(("review-after", &function.id, &function.head)),
                    &kinds,
                    columns,
                )
                .max_height(Some(320.0))
                .scroll_to(scroll)
                .show(ui, |line| {
                    let evidence = selected.is_some_and(|c| c.evidence_lines.contains(&line));
                    let any_evidence = detail
                        .choices
                        .iter()
                        .any(|c| c.evidence_lines.contains(&line));
                    let identifier = selected.is_some_and(|c| c.identifier_lines.contains(&line));
                    Row::Line {
                        number: line + 1,
                        tokens: detail.after_c[line]
                            .tokens
                            .iter()
                            .map(|token| {
                                let choice = choice_at(detail, line, token, self.selected_choice);
                                let renamed = choice.is_some_and(|index| {
                                    detail.renamed.iter().any(|r| {
                                        detail.choices.get(r.choice).is_some_and(|c| {
                                            c.identifier == detail.choices[index].identifier
                                                && c.identifier_lines.contains(&line)
                                        })
                                    })
                                });
                                CodeToken {
                                    text: &token.text,
                                    ink: code_ink(token.kind),
                                    look: if choice.is_some()
                                        && choice == self.selected_choice
                                        && renamed
                                    {
                                        Look::RenamedSelected
                                    } else if choice.is_some() && choice == self.selected_choice {
                                        Look::Selected
                                    } else if renamed {
                                        Look::Renamed
                                    } else {
                                        Look::Plain
                                    },
                                    link: choice.is_some(),
                                }
                            })
                            .collect(),
                        mark: if evidence {
                            CodeMark::Linked
                        } else if identifier {
                            CodeMark::Step
                        } else if any_evidence {
                            CodeMark::Uses
                        } else {
                            CodeMark::None
                        },
                        tag: if evidence {
                            Some("Evidence for selected choice".into())
                        } else {
                            any_evidence.then(|| "Recorded evidence".into())
                        },
                    }
                });
                if self.jump_code {
                    // Bring the code box into the outer card's viewport as well as scrolling its
                    // own virtual rows. Clicking back on an identifier returns to its table row.
                    ui.scroll_to_rect(out.area, Some(egui::Align::Center));
                    self.jump_code = false;
                }
                if let Some((line, token)) = out.clicked {
                    if let Some(choice) = choice_at(
                        detail,
                        line,
                        &detail.after_c[line].tokens[token],
                        self.selected_choice,
                    ) {
                        self.selected_choice = Some(choice);
                        self.jump_choice = true;
                    }
                }
                if detail.after_c.is_empty() {
                    small(ui, "After C is unavailable.", Ink::Muted);
                }
            }
        }
    }

    fn semantic_diff(&mut self, ui: &mut Ui, detail: &ReviewDetail) {
        // The API supplies textual alignment, not a proof of semantic equivalence. Keep every
        // changed line reachable; never silently throw a type-driven re-render away.
        if detail.c_rows.is_empty() {
            let (lines, _) = diff(&detail.c);
            lines_box(ui, &lines, None, "review-diff");
            return;
        }
        let rows: Vec<_> = detail.c_rows.iter().filter(|r| r.here != r.there).collect();
        let unchanged = detail.c_rows.len() - rows.len();
        small(
            ui,
            &format!("{unchanged} unchanged aligned lines omitted"),
            Ink::Muted,
        );
        let count = rows
            .iter()
            .map(|r| usize::from(r.here.is_some()) + usize::from(r.there.is_some()))
            .sum::<usize>();
        if count > 12 {
            let label = if self.expanded_diff {
                format!("Fold {count} changed C lines")
            } else {
                format!("Show {count} changed C lines · may include decompiler re-rendering")
            };
            if ui
                .add(Button::new(&label, ButtonKind::Secondary).small())
                .clicked()
            {
                self.expanded_diff = !self.expanded_diff;
            }
            if !self.expanded_diff {
                small(
                    ui,
                    &format!(
                        "{count} changed C lines folded; choices and their evidence remain above."
                    ),
                    Ink::Muted,
                );
                return;
            }
        }
        let mut lines = Vec::new();
        let mut run = Vec::new();
        let flush = |run: &mut Vec<&atlas_api::ComparedLine>, lines: &mut Vec<(Mark, String)>| {
            for row in run.iter() {
                if let Some(before) = &row.here {
                    lines.push((Mark::Removed, before.clone()));
                }
            }
            for row in run.drain(..) {
                if let Some(after) = &row.there {
                    lines.push((Mark::Added, after.clone()));
                }
            }
        };
        for row in &detail.c_rows {
            if row.here == row.there {
                flush(&mut run, &mut lines);
            } else {
                run.push(row);
            }
        }
        flush(&mut run, &mut lines);
        if lines.is_empty() {
            small(ui, "No C lines changed.", Ink::Muted);
        }
        lines_box(ui, &lines, None, "review-diff");
    }

    pub(super) fn function_context(&self, ui: &mut Ui, atlas: &dyn Atlas, _review: &Review) {
        let functions = atlas.review_functions(atlas.revision()).unwrap_or_default();
        let Some(function) = functions.iter().find(|f| self.function() == Some(&f.id)) else {
            return;
        };
        let detail = match atlas.review_function_detail(atlas.revision(), &function.id) {
            Ok(detail) => detail,
            Err(why) => {
                super::super::unread(ui, &why);
                return;
            }
        };
        let warnings = detail
            .choices
            .iter()
            .map(|c| c.warnings.len())
            .sum::<usize>();
        small(
            ui,
            &format!("Naming rule · {warnings} warnings"),
            if warnings > 0 { Ink::Amber } else { Ink::Muted },
        );
        small(ui, "Who calls it", Ink::Bright);
        // These are the existing project's measured xrefs, explicitly labelled. Review's C and
        // outgoing calls above come from the PR head; no extra decompiler path is introduced.
        small(ui, "Measured callers in your project", Ink::Muted);
        match atlas.call_sites(atlas.revision(), &function.id.function) {
            Ok(sites) => {
                for group in &sites.groups {
                    for site in &group.sites {
                        let name = site
                            .caller
                            .as_ref()
                            .map(|(name, _)| name.as_str())
                            .unwrap_or("caller not identified");
                        small(
                            ui,
                            &format!("{name} · {} · {:#x}", site.image, site.at),
                            Ink::Soft,
                        );
                    }
                }
                if sites.count() == 0 {
                    small(ui, "No recorded callers.", Ink::Muted);
                }
                for problem in &sites.problems {
                    small(ui, &words::plain(problem), Ink::Muted);
                }
            }
            Err(why) => small(ui, &words::refusal(&why), Ink::Muted),
        }
        small(ui, "It calls", Ink::Bright);
        let calls: std::collections::BTreeSet<_> = detail
            .after_c
            .iter()
            .flat_map(|l| &l.calls)
            .map(|c| c.name.as_str())
            .collect();
        for name in &calls {
            small(ui, name, Ink::Soft);
        }
        if calls.is_empty() {
            small(ui, "No calls in the available after C.", Ink::Muted);
        }
        small(ui, "Globals it touches", Ink::Bright);
        let globals: std::collections::BTreeSet<_> = detail
            .after_c
            .iter()
            .flat_map(|l| &l.tokens)
            .filter(|t| t.kind == atlas_api::TokenKind::Global)
            .map(|t| t.text.as_str())
            .collect();
        for name in globals {
            small(ui, name, Ink::Soft);
        }

        match atlas.summary(atlas.revision(), &function.id.function) {
            Ok(summary) => {
                small(ui, "Measured accesses in your project", Ink::Muted);
                let mut count = 0;
                for section in summary.sections.iter().filter(|s| {
                    matches!(
                        s.kind,
                        atlas_api::SummaryKind::Reads | atlas_api::SummaryKind::Writes
                    )
                }) {
                    for entry in &section.entries {
                        small(
                            ui,
                            &format!(
                                "{} · {}",
                                words::plain(&entry.text),
                                words::plain(&entry.detail)
                            ),
                            Ink::Soft,
                        );
                        count += 1;
                    }
                }
                if count == 0 {
                    small(ui, "No recorded global accesses.", Ink::Muted);
                }
            }
            Err(why) => small(ui, &words::refusal(&why), Ink::Muted),
        }
        for choice in detail
            .choices
            .iter()
            .filter(|c| matches!(c.kind, ReviewChoiceKind::Global { .. }))
        {
            small(
                ui,
                &format!(
                    "{} → {}",
                    choice.entry,
                    choice.after.as_deref().unwrap_or("removed")
                ),
                Ink::Soft,
            );
        }
    }
}

fn code_ink(kind: atlas_api::TokenKind) -> CodeInk {
    use atlas_api::TokenKind;
    match kind {
        TokenKind::Type => CodeInk::Type,
        TokenKind::Function => CodeInk::Call,
        TokenKind::Keyword => CodeInk::Keyword,
        TokenKind::Constant => CodeInk::Constant,
        TokenKind::Comment => CodeInk::Comment,
        TokenKind::Global => CodeInk::Global,
        _ => CodeInk::Plain,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_spelling_on_another_identity_line_is_not_linked_and_type_selection_is_kept() {
        let fake = atlas_fake::Fake::review();
        let mut detail = fake
            .recording()
            .jobs
            .iter()
            .find_map(|(_, answer)| {
                answer
                    .as_ref()
                    .ok()?
                    .review
                    .as_ref()?
                    .function_details
                    .first()?
                    .1
                    .as_ref()
                    .ok()
            })
            .unwrap()
            .clone();
        let mut choice = detail.choices[0].clone();
        choice.identifier = Some("synthetic_value".into());
        choice.identifier_lines = vec![2];
        let mut type_choice = choice.clone();
        type_choice.field = "type".into();
        detail.choices = vec![choice, type_choice];
        let mut token = atlas_api::Token {
            text: "synthetic_value".into(),
            kind: atlas_api::TokenKind::Variable,
            said: None,
            subject: None,
            value: None,
        };
        assert_eq!(choice_at(&detail, 2, &token, None), Some(0));
        assert_eq!(choice_at(&detail, 2, &token, Some(1)), Some(1));
        // Control: equal spelling alone cannot link a different identity's line or a comment.
        assert_eq!(choice_at(&detail, 3, &token, Some(1)), None);
        token.kind = atlas_api::TokenKind::Comment;
        assert_eq!(choice_at(&detail, 2, &token, None), None);
    }
}
