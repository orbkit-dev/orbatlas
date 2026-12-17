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
        ReviewChoiceKind::ReadingOpen { .. } => "Left open",
        ReviewChoiceKind::Other => "Other choices",
    }
}

/// The part of an entry a choice sets, in plain words: the last segment of its field path
/// (`params.0.name` is the argument's `name`; the position is said before it).
fn part(field: &str) -> String {
    words::plain(field.rsplit('.').next().unwrap_or(field))
}

fn what(choice: &ReviewChoice) -> String {
    let field = match &choice.kind {
        ReviewChoiceKind::Parameter { position } => {
            format!("argument {} · {}", position + 1, part(&choice.field))
        }
        ReviewChoiceKind::Local { storage } => format!("{storage} · {}", part(&choice.field)),
        ReviewChoiceKind::Global { address } => format!("{address} · {}", part(&choice.field)),
        ReviewChoiceKind::Field { offset, .. } => format!("{offset} · {}", part(&choice.field)),
        _ => words::plain(&choice.field),
    };
    if choice.before == choice.after && choice.before_sources != choice.sources {
        format!("{field} · source changed")
    } else {
        field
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

fn choice_evidence(choice: &ReviewChoice) -> String {
    let said = |sources: &[atlas_api::ReviewChoiceSource]| {
        if sources.is_empty() {
            words::REVIEW_NO_CHOICE_SOURCE.into()
        } else {
            sources
                .iter()
                .map(|s| words::source_said(&s.source))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    // An unchanged citation backs both values; keep its row compact.
    if choice.before.is_some() && choice.before_sources != choice.sources {
        format!(
            "Before: {}\nAfter: {}",
            said(&choice.before_sources),
            said(&choice.sources)
        )
    } else {
        said(&choice.sources)
    }
}

/// Keep the original record reachable: the compact citation omits notes and flow evidence.
fn choice_source_details(ui: &mut Ui, choice: &ReviewChoice, id: Id, label: &str) {
    let t = Tokens::of(ui.ctx());
    let open = ui
        .ctx()
        .data_mut(|data| *data.get_temp_mut_or_default::<bool>(id));
    // Keep the reason heading's original line height so collapsed evidence does not displace C.
    let arrow = if open { "▾" } else { "▸" };
    let response = ui.add(
        egui::Label::new(
            RichText::new(format!("{arrow} {label}"))
                .font(t.font(t.text.small))
                .color(t.ink(Ink::Bright)),
        )
        .wrap()
        .sense(egui::Sense::click()),
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::CollapsingHeader, true, open, label)
    });
    if response.clicked() {
        ui.ctx().data_mut(|data| data.insert_temp(id, !open));
        ui.ctx().request_repaint();
    }
    if open {
        for (side, sources) in [
            ("Before", &choice.before_sources),
            ("After", &choice.sources),
        ] {
            small(ui, side, Ink::Bright);
            if sources.is_empty() {
                small(ui, words::REVIEW_NO_CHOICE_SOURCE, Ink::Muted);
            }
            for source in sources {
                small(ui, &source.source.words(), Ink::Soft);
                small(ui, &source.recorded, Ink::Muted);
            }
        }
    }
}

/// Token locations come from the API's identity resolver, including Token.subject and
/// declaration identities. A line containing two same-spelled identities cannot conflate them.
fn choice_at(
    detail: &ReviewDetail,
    line: usize,
    token: usize,
    preferred: Option<usize>,
) -> Option<usize> {
    let matches = |choice: &ReviewChoice| choice.identifier_tokens.contains(&(line, token));
    preferred
        .filter(|i| detail.choices.get(*i).is_some_and(matches))
        .or_else(|| detail.choices.iter().position(matches))
}

fn prototype(detail: &ReviewDetail, after: bool) -> Option<String> {
    let declaration = |line: &str| line.contains('(') && !line.trim_start().starts_with(['/', '*']);
    if after {
        detail
            .after_c
            .iter()
            .map(|line| {
                line.tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<String>()
            })
            .find(|line| declaration(line))
    } else {
        detail
            .before_c
            .iter()
            .find(|line| declaration(line))
            .cloned()
    }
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
        let detail = atlas.review_function_after(atlas.revision(), &function.id);
        let old_name = detail
            .as_ref()
            .ok()
            .and_then(|d| d.before_name.as_deref())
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
                    self.code(ui, atlas, function, &detail);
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
                evidence: choice_evidence(choice),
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
        if let Some(choice) = self.selected_choice.and_then(|i| detail.choices.get(i)) {
            choice_source_details(
                ui,
                choice,
                Id::new(("choice-sources", &self.marking, self.selected_choice)),
                "Recorded sources",
            );
        }
    }

    fn open_items(&self, ui: &mut Ui, detail: &ReviewDetail) {
        small(ui, "Left open", Ink::Bright);
        for choice in &detail.choices {
            let ReviewChoiceKind::ReadingOpen { key } = &choice.kind else {
                continue;
            };
            choice_source_details(
                ui,
                choice,
                Id::new(("reason-sources", &self.marking, key)),
                &format!("Reason change · {}", words::plain(key)),
            );
            for (label, value, sources) in [
                ("Before", &choice.before, &choice.before_sources),
                ("After", &choice.after, &choice.sources),
            ] {
                small(
                    ui,
                    &format!(
                        "{label}: {}",
                        value
                            .as_deref()
                            .map(words::plain)
                            .unwrap_or_else(|| "No reason recorded.".into())
                    ),
                    Ink::Soft,
                );
                if value.is_some() && sources.is_empty() {
                    small(ui, "No source recorded.", Ink::Muted);
                }
                for source in sources {
                    small(ui, &words::source_said(&source.source), Ink::Muted);
                }
            }
        }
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

    fn code(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        function: &ReviewFunction,
        detail: &ReviewDetail,
    ) {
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
        let compared;
        let detail = if self.code_mode == CodeMode::After {
            detail
        } else {
            compared = match atlas.review_function_detail(atlas.revision(), &function.id) {
                Ok(detail) => detail,
                Err(why) => {
                    super::super::unread(ui, &why);
                    return;
                }
            };
            for note in &compared.notes {
                if note == atlas_api::words::REVIEW_ALIGNMENT_FALLBACK {
                    small(ui, note, Ink::Amber);
                }
            }
            &compared
        };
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
                            .enumerate()
                            .map(|(token_index, token)| {
                                let choice =
                                    choice_at(detail, line, token_index, self.selected_choice);
                                let renamed = choice.is_some_and(|_| {
                                    detail.renamed.iter().any(|r| {
                                        detail.choices.get(r.choice).is_some_and(|c| {
                                            c.identifier_tokens.contains(&(line, token_index))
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
                    if let Some(choice) = choice_at(detail, line, token, self.selected_choice) {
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
        let detail = match atlas.review_function_after(atlas.revision(), &function.id) {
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
        let same_session = atlas.project(atlas.revision()).is_ok_and(|project| {
            project.platform == function.id.platform
                && project.firmware.as_deref() == Some(function.id.firmware.as_str())
        });
        if same_session {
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
        } else {
            small(ui, "Measured callers unavailable: project platform or firmware differs from this review.", Ink::Muted);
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

        if same_session {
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
        } else {
            small(ui, "Measured accesses unavailable: project platform or firmware differs from this review.", Ink::Muted);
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

    fn detail() -> ReviewDetail {
        let fake = atlas_fake::Fake::review();
        fake.recording()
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
            .clone()
    }

    #[test]
    fn same_spelling_on_one_line_keeps_token_identity_and_type_selection() {
        let mut detail = detail();
        let mut choice = detail.choices[0].clone();
        choice.identifier = Some("synthetic_value".into());
        choice.identifier_lines = vec![2];
        choice.identifier_tokens = vec![(2, 1)];
        let mut type_choice = choice.clone();
        type_choice.field = "type".into();
        detail.choices = vec![choice, type_choice];
        let mut field = detail.choices[0].clone();
        field.kind = ReviewChoiceKind::Field {
            structure: "synthetic-id".into(),
            offset: "4".into(),
        };
        field.identifier_tokens = vec![(2, 0)];
        detail.choices.push(field);
        assert_eq!(choice_at(&detail, 2, 1, None), Some(0));
        assert_eq!(choice_at(&detail, 2, 1, Some(1)), Some(1));
        // Same line and spelling, different resolved field/local identities.
        assert_eq!(choice_at(&detail, 2, 0, Some(1)), Some(2));
        assert_eq!(choice_at(&detail, 3, 1, Some(1)), None);
        // Control: keep spelling and line membership but take away the resolved token identity.
        for choice in &mut detail.choices {
            choice.identifier_tokens.clear();
        }
        assert_eq!(choice_at(&detail, 2, 1, Some(1)), None);
    }

    #[test]
    fn split_local_tokens_select_only_their_own_range() {
        let mut detail = detail();
        let mut first = detail.choices[0].clone();
        first.kind = ReviewChoiceKind::Local {
            storage: "0x100 stack -0x8 Some((272, 276))".into(),
        };
        first.identifier_tokens = vec![(1, 0), (3, 0)];
        let mut second = first.clone();
        second.kind = ReviewChoiceKind::Local {
            storage: "0x100 stack -0x8 Some((304, 308))".into(),
        };
        second.identifier_tokens = vec![(2, 0), (4, 0)];
        detail.choices = vec![first, second];
        assert_eq!(choice_at(&detail, 1, 0, Some(1)), Some(0));
        assert_eq!(choice_at(&detail, 3, 0, Some(1)), Some(0));
        assert_eq!(choice_at(&detail, 2, 0, Some(0)), Some(1));
        assert_eq!(choice_at(&detail, 4, 0, Some(0)), Some(1));
        // Control: keep both range identities, removing only the second's resolved locations.
        detail.choices[1].identifier_tokens.clear();
        assert_eq!(choice_at(&detail, 2, 0, Some(1)), None);
        assert_eq!(choice_at(&detail, 4, 0, Some(1)), None);
    }

    #[test]
    fn global_navigation_does_not_hide_a_review_fields_token_locations() {
        let mut detail = detail();
        detail.after_c = vec![atlas_api::CodeLine {
            tokens: vec![atlas_api::Token {
                text: "member".into(),
                kind: atlas_api::TokenKind::Variable,
                said: None,
                subject: Some(atlas_api::Subject::Global { address: 0x204 }),
                value: None,
            }],
            calls: vec![],
            addresses: vec![],
        }];
        let mut field = detail.choices[0].clone();
        field.kind = ReviewChoiceKind::Field {
            structure: "synthetic-context".into(),
            offset: "4".into(),
        };
        field.identifier = Some("member".into());
        field.identifier_lines = vec![0];
        field.identifier_tokens = vec![(0, 0)];
        detail.choices = vec![field];
        assert_eq!(choice_at(&detail, 0, 0, None), Some(0));
        // Control: a matching spelling, line and global navigation alone cannot locate a field.
        detail.choices[0].identifier_tokens.clear();
        assert_eq!(choice_at(&detail, 0, 0, None), None);
    }
}
