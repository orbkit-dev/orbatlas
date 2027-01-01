//! The function review (board `ReviewFunction`): its heading (the old name struck through, the
//! new one, one line of where it is and who named it, the prototype before and after), its
//! choices as one compact table, what is left open as one list, and the result (the C, the
//! header, the manual page) in a pane that fills the column. Choices retain their API identities
//! and line references: no C spelling is used to discover another occurrence of a choice, and
//! no data is inferred from the board.

use atlas_api::{
    Atlas, Origin, Review, ReviewChoice, ReviewChoiceKind, ReviewChoiceSource, ReviewDetail,
    ReviewFunction, ReviewFunctionId, ReviewSide, Source,
};
use egui::text::LayoutJob;
use egui::{Id, Key, RichText, Ui};

use super::{diff, lines_box, small, ReviewView, Selection, Tab};
use crate::atoms::{Button, ButtonKind, Mark, Tag};
use crate::blocks::choice_table::{ChoiceRow, ChoiceTable, Evidence};
use crate::blocks::code_view::{CodeToken, Ink as CodeInk, Look, Mark as CodeMark, Row, RowKind};
use crate::blocks::CodeView;
use crate::theme::{Ink, SourceKind, Tokens, Tone};
use crate::words;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) enum CodeMode {
    #[default]
    After,
    Before,
    Diff,
}

/// What the Before column says where only the base's decompiler has a value.
pub(super) const GUESS: &str = "not named yet: the decompiler's guess on the base";

/// The C pane's frame and margins around its rows.
const PANE_FRAME: f32 = 16.0;

/// One table selection, using the entry identity rather than its new spelling.
fn choice_label(choice: &ReviewChoice) -> String {
    format!("Review choice {} · {}", choice.entry, choice.field)
}

/// The last segment of a choice's field path (`params.0.name` sets the argument's `name`).
fn last(field: &str) -> &str {
    field.rsplit('.').next().unwrap_or(field)
}

/// The part of an entry a choice sets, in plain words.
fn part(field: &str) -> String {
    words::plain(last(field))
}

/// A field that only keys its entry (where it is, which function it is of, how many parameters
/// its own rows already list): not a choice of the person's, so not a row.
pub(super) fn internal(choice: &ReviewChoice, all: &[ReviewChoice]) -> bool {
    let field = last(&choice.field);
    match &choice.kind {
        ReviewChoiceKind::Local { .. } => {
            matches!(
                field,
                "function" | "register" | "at" | "stack" | "from" | "to"
            )
        }
        ReviewChoiceKind::Global { .. } => field == "at",
        ReviewChoiceKind::Structure { .. } => field == "id",
        ReviewChoiceKind::Field { .. } => field == "offset",
        ReviewChoiceKind::Other => match choice.field.as_str() {
            "address" => true,
            // An empty list (void) against none says what no parameter row says: keep it.
            "params" => {
                choice.before == choice.after
                    || all.iter().any(|c| {
                        c.entry == choice.entry
                            && matches!(c.kind, ReviewChoiceKind::Parameter { .. })
                    })
            }
            _ => false,
        },
        _ => false,
    }
}

/// The function a choice is of where that is not the reviewed one: a submission owns its internal
/// callees' entries too, so their names, locals and open reasons are in its card. Compared by full
/// identity; a choice whose function is not resolved is told apart by its entry's address.
fn elsewhere(choice: &ReviewChoice, own: &ReviewFunctionId) -> Option<String> {
    if let Some(function) = &choice.function {
        if function == own {
            return None;
        }
        let id = &function.function;
        let mut said = id.function.clone();
        // The same function's entry on another image.
        if id.function == own.function.function {
            said = format!("{said} · {}", words::review_function_image(function));
        }
        if id.library != own.function.library {
            said = format!("{said} · {}", id.library);
        }
        return Some(said);
    }
    if !matches!(
        choice.kind,
        ReviewChoiceKind::Name
            | ReviewChoiceKind::Returns
            | ReviewChoiceKind::Parameter { .. }
            | ReviewChoiceKind::Local { .. }
            | ReviewChoiceKind::ReadingOpen { .. }
            | ReviewChoiceKind::Other
    ) {
        return None;
    }
    let at = choice.entry.split(' ').next()?;
    (at.starts_with("0x") && internal_address(own).as_deref() != Some(at)).then(|| at.to_string())
}

/// `of read_child (fn_200)`: the other function a choice is of, by the name its own choice gives
/// it here beside its identity, so two functions' `stack -0x8` never read as one local.
fn of_other(
    choice: &ReviewChoice,
    choices: &[ReviewChoice],
    own: &ReviewFunctionId,
) -> Option<String> {
    let at = elsewhere(choice, own)?;
    let name = choices
        .iter()
        .filter(|c| c.kind == ReviewChoiceKind::Name)
        .filter(|c| elsewhere(c, own).as_ref() == Some(&at))
        .find_map(|c| c.after.as_deref().or(c.before.as_deref()));
    Some(match name {
        Some(name) => format!("of {name} ({at})"),
        None => format!("of {at}"),
    })
}

/// A local's storage as its key says it, without the function it is of ([`of_other`] says one
/// that is not the reviewed function): `stack -0xf4`, `RAX from 0x4ca`, a range as
/// `· 0x110–0x114`.
fn storage(key: &str) -> String {
    let mut words: Vec<&str> = key.split(' ').collect();
    if words.first().is_some_and(|w| w.starts_with("0x")) && words.len() > 1 {
        words.remove(0);
    }
    let text = words.join(" ");
    if let Some(head) = text.strip_suffix(" None") {
        return head.to_string();
    }
    if let Some((head, range)) = text.split_once(" Some((") {
        let numbers: Vec<u64> = range
            .trim_end_matches("))")
            .split(", ")
            .filter_map(|n| n.parse().ok())
            .collect();
        if let [from, to] = numbers[..] {
            return format!("{head} · {from:#x}–{to:#x}");
        }
        return head.to_string();
    }
    text
}

/// The group a choice's row is listed under, in the board's order.
fn group(kind: &ReviewChoiceKind) -> (usize, &'static str) {
    match kind {
        ReviewChoiceKind::Name
        | ReviewChoiceKind::Returns
        | ReviewChoiceKind::Parameter { .. }
        | ReviewChoiceKind::Other => (0, "Function"),
        ReviewChoiceKind::Local { .. } => (1, "Locals"),
        ReviewChoiceKind::Global { .. } => (2, "Globals"),
        ReviewChoiceKind::Structure { .. } | ReviewChoiceKind::Field { .. } => (3, "Structures"),
        ReviewChoiceKind::ReadingOpen { .. } => (4, "Left open"),
    }
}

/// Who a source is: the board's chip.
fn kind(source: &Source) -> SourceKind {
    super::super::step_model::kind_of(Origin::of(source))
}

/// Who a source is, by name: the model's, else the chip's words.
fn author(source: &Source) -> String {
    match source {
        Source::ModelReading { model, .. } => model.clone(),
        other => kind(other).words().to_string(),
    }
}

/// A source as the table's evidence column sets it: where it was read, and what.
fn evidence(source: &atlas_api::ReviewChoiceSource) -> Evidence {
    let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    match &source.source {
        Source::ModelReading { at, insn, .. } => Evidence {
            at: at.clone(),
            text: squeeze(insn),
        },
        Source::Reading { image, at, .. } => Evidence {
            at: at.clone(),
            text: image.clone(),
        },
        Source::CallSite { image, at, .. } => Evidence {
            at: at.clone(),
            text: format!("a call in {image}"),
        },
        Source::SonyString { at, text, .. } => Evidence {
            at: at.clone(),
            text: format!("string {text}"),
        },
        other => Evidence {
            at: String::new(),
            text: words::source_backs(other, &source.parts),
        },
    }
}

fn choice_evidence(choice: &ReviewChoice) -> String {
    let said = |sources: &[atlas_api::ReviewChoiceSource]| {
        if sources.is_empty() {
            words::REVIEW_NO_CHOICE_SOURCE.into()
        } else {
            sources
                .iter()
                .map(|s| words::source_backs(&s.source, &s.parts))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    // An unchanged citation backs both values; keep its words compact.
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

/// A declaration of `name` of type `ty`, as C spells it: `void *data`, `uint32_t req[2]`,
/// `xunknown1 (*param_1) [32]`.
pub(super) fn declared(ty: Option<&str>, name: Option<&str>) -> Option<String> {
    match (ty, name) {
        (Some(ty), Some(name)) => Some(match ty.find('[').filter(|_| !ty.contains('(')) {
            Some(at) => format!("{} {name}{}", ty[..at].trim_end(), &ty[at..]),
            None => atlas_api::declared(ty, name),
        }),
        (Some(one), None) | (None, Some(one)) => Some(one.to_string()),
        (None, None) => None,
    }
}

/// The table's rows: an entry's name and type as one row (an argument, a local, a global, a
/// field), every other choice its own, the entry-internal fields left out. Each row keeps the
/// indices of the choices it shows, its first the one a selection selects. A row of another
/// function's entry says which function, after the reviewed one's (`own`) in its group.
pub(super) fn rows(
    detail: &ReviewDetail,
    own: &ReviewFunctionId,
) -> (Vec<ChoiceRow>, Vec<Vec<usize>>) {
    let choices = &detail.choices;
    let mut members: Vec<Vec<usize>> = Vec::new();
    let pairs = |kind: &ReviewChoiceKind| {
        matches!(
            kind,
            ReviewChoiceKind::Parameter { .. }
                | ReviewChoiceKind::Local { .. }
                | ReviewChoiceKind::Global { .. }
                | ReviewChoiceKind::Field { .. }
        )
    };
    for (i, choice) in choices.iter().enumerate() {
        if internal(choice, choices) || matches!(choice.kind, ReviewChoiceKind::ReadingOpen { .. })
        {
            continue;
        }
        let field = last(&choice.field);
        let paired = pairs(&choice.kind) && matches!(field, "name" | "type");
        let prefix = choice.field.strip_suffix(field).unwrap_or_default();
        let with = paired.then(|| {
            members.iter_mut().find(|m| {
                let first = &choices[m[0]];
                let first_field = last(&first.field);
                first.entry == choice.entry
                    && first.function == choice.function
                    && first.kind == choice.kind
                    && matches!(first_field, "name" | "type")
                    && first_field != field
                    && first.field.strip_suffix(first_field).unwrap_or_default() == prefix
            })
        });
        match with.flatten() {
            Some(m) => {
                // The name first: it is what a selection marks in the code.
                if field == "name" {
                    m.insert(0, i);
                } else {
                    m.push(i);
                }
            }
            None => members.push(vec![i]),
        }
    }
    members.sort_by_key(|m| {
        let first = &choices[m[0]];
        (group(&first.kind).0, elsewhere(first, own))
    });
    let counts = |g: usize| {
        members
            .iter()
            .filter(|m| group(&choices[m[0]].kind).0 == g)
            .count()
    };
    let rows = members
        .iter()
        .map(|m| {
            let first = &choices[m[0]];
            let (g, title) = group(&first.kind);
            let n = counts(g);
            let of = |want: &str| {
                m.iter()
                    .map(|i| &choices[*i])
                    .find(|c| m.len() > 1 && last(&c.field) == want)
            };
            let (name, ty) = (of("name"), of("type"));
            let field = part(&first.field);
            let mut what = match &first.kind {
                ReviewChoiceKind::Name => "name".to_string(),
                ReviewChoiceKind::Returns => "returns".to_string(),
                ReviewChoiceKind::Parameter { position } if m.len() > 1 => {
                    format!("argument {}", position + 1)
                }
                ReviewChoiceKind::Parameter { position } => {
                    format!("argument {} · {field}", position + 1)
                }
                ReviewChoiceKind::Local { storage: key } if m.len() > 1 => storage(key),
                ReviewChoiceKind::Local { storage: key } => format!("{} · {field}", storage(key)),
                ReviewChoiceKind::Global { address } if m.len() > 1 => address.clone(),
                ReviewChoiceKind::Global { address } => format!("{address} · {field}"),
                ReviewChoiceKind::Field { offset, .. } if m.len() > 1 => format!("field {offset}"),
                ReviewChoiceKind::Field { offset, .. } => format!("field {offset} · {field}"),
                ReviewChoiceKind::Structure { .. } => format!("structure · {field}"),
                _ => words::plain(&first.field),
            };
            if let Some(of) = of_other(first, choices, own) {
                what.push_str(&format!(" · {of}"));
            }
            let all = || m.iter().map(|i| &choices[*i]);
            if all().all(|c| c.before == c.after) && all().any(|c| c.before_sources != c.sources) {
                what.push_str(" · source changed");
            }
            let stored = all().any(|c| c.before.is_some());
            let side = |c: Option<&ReviewChoice>, before: bool| {
                c.and_then(|c| {
                    if before {
                        c.before.clone().or_else(|| c.guess.clone())
                    } else {
                        c.after.clone()
                    }
                })
            };
            let (before, after) = if m.len() > 1 {
                (
                    declared(side(ty, true).as_deref(), side(name, true).as_deref()),
                    declared(side(ty, false).as_deref(), side(name, false).as_deref()),
                )
            } else {
                (side(Some(first), true), side(Some(first), false))
            };
            let guessed = !stored && before.is_some();
            let mut cited = Vec::new();
            let mut by = Vec::new();
            let mut authors = Vec::new();
            for c in all() {
                let sources = if c.after.is_some() {
                    &c.sources
                } else {
                    &c.before_sources
                };
                for s in sources {
                    let e = evidence(s);
                    if !cited.contains(&e) {
                        cited.push(e);
                    }
                    let k = kind(&s.source);
                    if !by.contains(&k) {
                        by.push(k);
                    }
                    let a = author(&s.source);
                    if !authors.contains(&a) {
                        authors.push(a);
                    }
                }
            }
            let mut said: Vec<String> = Vec::new();
            for c in all() {
                let words = choice_evidence(c);
                if !said.contains(&words) {
                    said.push(words);
                }
            }
            let mut warnings: Vec<String> = Vec::new();
            for w in all().flat_map(|c| &c.warnings) {
                let w = words::plain(w);
                if !warnings.contains(&w) {
                    warnings.push(w);
                }
            }
            ChoiceRow {
                label: choice_label(first),
                group: format!("{title} · {n}"),
                what,
                before: before.unwrap_or_else(|| "—".into()),
                before_ink: if stored { Ink::Soft } else { Ink::Muted },
                before_hover: guessed.then(|| GUESS.to_string()),
                after: after.unwrap_or_else(|| "removed".into()),
                warnings,
                evidence: cited,
                evidence_words: said.join("\n"),
                by,
                by_hover: authors.join(", "),
            }
        })
        .collect();
    (rows, members)
}

/// Keep the original records reachable: the compact citation omits notes and flow evidence. Every
/// choice of the row has its own, a name's and its type's apart unless they are the same records.
fn choice_source_details(ui: &mut Ui, row: &[&ReviewChoice], id: Id, label: &str) {
    let t = Tokens::of(ui.ctx());
    let open = ui
        .ctx()
        .data_mut(|data| *data.get_temp_mut_or_default::<bool>(id));
    let arrow = if open { "▾" } else { "▸" };
    let response = ui.add(
        egui::Label::new(
            RichText::new(format!("{arrow} {label}"))
                .font(t.font(t.text.small))
                .color(t.ink(Ink::Muted)),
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
        let mut records: Vec<(Vec<String>, &[ReviewChoiceSource], &[ReviewChoiceSource])> =
            Vec::new();
        for choice in row {
            let (before, after) = (&choice.before_sources[..], &choice.sources[..]);
            match records.iter_mut().find(|r| (r.1, r.2) == (before, after)) {
                Some(same) => same.0.push(part(&choice.field)),
                None => records.push((vec![part(&choice.field)], before, after)),
            }
        }
        for (parts, before, after) in records {
            for (side, sources) in [("Before", before), ("After", after)] {
                let title = if row.len() > 1 {
                    format!("{side} · {}", parts.join(" and "))
                } else {
                    side.to_string()
                };
                small(ui, &title, Ink::Bright);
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

/// A section's title in small capitals, and a muted note beside it.
pub(super) fn section(ui: &mut Ui, title: &str, note: &str) {
    section_named(ui, title, note, title);
}

/// [`section`], found by `label` where its title alone is a word used elsewhere too.
pub(super) fn section_named(ui: &mut Ui, title: &str, note: &str, label: &str) {
    let t = Tokens::of(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = t.space.gap;
        // Drawn in small capitals, found by its words as written.
        let r = ui.label(
            RichText::new(title.to_uppercase())
                .font(t.bold_in(ui.ctx(), t.text.group))
                .color(t.colour.soft),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label));
        if !note.is_empty() {
            ui.label(
                RichText::new(note)
                    .font(t.font(t.text.small))
                    .color(t.colour.muted),
            );
        }
    });
}

/// An internal function's address, from its `fn_<start>` identity; none for an export's NID.
fn internal_address(function: &ReviewFunctionId) -> Option<String> {
    let start = function.function.function.strip_prefix("fn_")?;
    u64::from_str_radix(start, 16)
        .ok()
        .map(|at| format!("{at:#x}"))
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

    /// The selected function's material, whole: its heading, choices, what is left open and the
    /// result below them. False where no function of a pull request is selected.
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
            self.jump_waited = 0;
            self.jump_choice = false;
            self.expanded_diff = false;
            self.code_mode = CodeMode::After;
        }
        let t = Tokens::of(ui.ctx());
        let detail = atlas.review_function_after(atlas.revision(), &function.id);
        ui.spacing_mut().item_spacing.y = t.space.small;
        self.heading(ui, review, function, detail.as_ref().ok());
        let rule = |ui: &mut Ui| {
            ui.add_space(t.space.small);
            ui.separator();
            ui.add_space(t.space.small);
        };
        match &detail {
            Ok(detail) => {
                rule(ui);
                self.choices(ui, detail, &function.id);
                rule(ui);
                self.open_items(ui, detail, &function.id);
            }
            Err(why) => super::super::unread(ui, why),
        }
        if !function.history.is_empty()
            && super::fold(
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
        rule(ui);
        // The result comes after the function's own sections, so it never pushes them down.
        let stops = !super::gone(review).1.is_empty();
        self.result_switch(ui, review, stops);
        match &detail {
            Ok(detail) if self.tab == Tab::C && !stops => self.code(ui, atlas, function, detail),
            _ => self.material(ui, atlas, Some(review)),
        }
        // What could not be shown, under the result it is about (the header's and the manual
        // page's own say it where their difference is empty).
        if let Some(detail) = detail.as_ref().ok().filter(|_| self.tab == Tab::C || stops) {
            for note in &detail.notes {
                ui.label(
                    RichText::new(words::plain(note.lines().next().unwrap_or(note)))
                        .font(t.font(t.text.small))
                        .color(t.colour.muted),
                )
                .on_hover_text(words::plain(note));
            }
        }
        true
    }

    /// The heading: the old name struck through and the new one, one line of where the function
    /// is and who chose its name and the rest, the commit and the model, and the prototype before
    /// and after on their tinted rows.
    fn heading(
        &self,
        ui: &mut Ui,
        review: &Review,
        function: &ReviewFunction,
        detail: Option<&ReviewDetail>,
    ) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let old = detail
            .and_then(|d| d.before_name.as_deref())
            .unwrap_or(&function.id.function.function);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.gap;
            let mut job = LayoutJob::default();
            if old != function.name {
                let mut struck = egui::TextFormat::simple(t.font(t.text.heading), c.muted);
                struck.strikethrough = egui::Stroke::new(1.0, c.muted);
                job.append(old, 0.0, struck);
                job.append(
                    " → ",
                    0.0,
                    egui::TextFormat::simple(t.font(t.text.heading), c.muted),
                );
            }
            job.append(
                &function.name,
                0.0,
                egui::TextFormat::simple(t.bold_in(ui.ctx(), t.text.heading), c.bright),
            );
            ui.add(egui::Label::new(job).wrap());
            let (mark, tone) = match &function.mark {
                atlas_api::ReviewMark::Ok => ("ok", Tone::Green),
                atlas_api::ReviewMark::Returned { .. } => ("returned", Tone::Amber),
                atlas_api::ReviewMark::Unread => ("unread", Tone::Blue),
            };
            let decision = words::function_decision(&function.name, &function.mark);
            ui.add(Tag::new(mark, tone)).widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &decision)
            });
        });
        // Where it is, and who chose what.
        let mut place = vec![
            function.id.function.library.clone(),
            words::review_function_image(&function.id),
        ];
        match internal_address(&function.id) {
            Some(at) => place.push(format!("{at} · internal (not exported)")),
            None => place.push("exported".into()),
        }
        let choices = detail.map_or(&[][..], |d| d.choices.as_slice());
        let kinds = |name: bool| {
            let mut out: Vec<SourceKind> = Vec::new();
            for choice in choices.iter().filter(|c| {
                // An owned callee's name does not say who named this function.
                (c.kind == ReviewChoiceKind::Name && elsewhere(c, &function.id).is_none()) == name
                    && !internal(c, choices)
                    && c.after.is_some()
            }) {
                for s in &choice.sources {
                    let k = kind(&s.source);
                    if !out.contains(&k) {
                        out.push(k);
                    }
                }
            }
            out
        };
        let (named, rest) = (kinds(true), kinds(false));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.small;
            small(ui, &place.join(" · "), Ink::Soft);
            for (title, chips) in [("name:", &named), ("rest:", &rest)] {
                if chips.is_empty() {
                    continue;
                }
                small(ui, title, Ink::Muted);
                for k in chips.iter() {
                    ui.add(Tag::source(*k));
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = t.space.small;
            small(
                ui,
                &format!(
                    "commit {}",
                    function.head.chars().take(12).collect::<String>()
                ),
                Ink::Muted,
            );
            for line in words::review_model_run(function) {
                small(ui, "·", Ink::Muted);
                small(ui, &line, Ink::Muted);
            }
        });
        if review.merged {
            small(ui, words::MERGED_REVIEW, Ink::Green);
        }
        let Some(detail) = detail else {
            return;
        };
        for (after, label, fill, ink) in [
            (false, "before", c.red_fill, Ink::Muted),
            (true, "after", c.green_fill, Ink::Bright),
        ] {
            let Some(prototype) = prototype(detail, after) else {
                continue;
            };
            egui::Frame::new()
                .fill(fill)
                .corner_radius(f32::from(t.radius.control))
                .inner_margin(egui::Margin::symmetric(8, 3))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = t.space.gap;
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(44.0, 14.0), egui::Sense::hover());
                        ui.painter().text(
                            rect.left_top(),
                            egui::Align2::LEFT_TOP,
                            label,
                            t.font(t.text.small),
                            c.muted,
                        );
                        let words = format!("Prototype {label}: {prototype}");
                        ui.add(
                            egui::Label::new(
                                RichText::new(prototype.trim())
                                    .font(t.font(t.text.small))
                                    .color(t.ink(ink)),
                            )
                            .wrap(),
                        )
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &words)
                        });
                    });
                });
        }
    }

    fn choices(&mut self, ui: &mut Ui, detail: &ReviewDetail, own: &ReviewFunctionId) {
        section(
            ui,
            "Choices",
            "select a row: its evidence line in the code below",
        );
        if detail.choices.is_empty() {
            small(
                ui,
                "No structured choices recorded for this function.",
                Ink::Muted,
            );
            return;
        }
        let (rows, members) = rows(detail, own);
        let row_of = |choice: Option<usize>| {
            choice.and_then(|i| members.iter().position(|m| m.contains(&i)))
        };
        let scroll = self
            .jump_choice
            .then(|| row_of(self.selected_choice))
            .flatten();
        self.jump_choice = false;
        if let Some(row) = ChoiceTable::new(&rows)
            .selected(row_of(self.selected_choice))
            .scroll_to(scroll)
            .show(ui, Id::new(("review-choices", &self.marking)))
        {
            self.selected_choice = members.get(row).map(|m| m[0]);
            self.jump_code = true;
            self.tab = Tab::C;
            self.code_mode = CodeMode::After;
        }
        if let Some(row) = row_of(self.selected_choice).map(|row| &members[row]) {
            let shown: Vec<_> = row.iter().map(|i| &detail.choices[*i]).collect();
            choice_source_details(
                ui,
                &shown,
                Id::new(("choice-sources", &self.marking, row[0])),
                "Recorded sources",
            );
        }
    }

    /// What is left open, as one list: each item, its reason and where the reason was read. A
    /// reason the pull request changed says what it was; one it removed says it is no longer open.
    /// The detail's items are the reviewed function's (`own`); another function's reasons, which
    /// the submission owns too, are lines of their own naming that function.
    fn open_items(&self, ui: &mut Ui, detail: &ReviewDetail, own: &ReviewFunctionId) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let changed: Vec<&ReviewChoice> = detail
            .choices
            .iter()
            .filter(|c| matches!(c.kind, ReviewChoiceKind::ReadingOpen { .. }))
            .collect();
        let key_of = |choice: &ReviewChoice| match &choice.kind {
            ReviewChoiceKind::ReadingOpen { key, .. } => key.clone(),
            _ => String::new(),
        };
        // The change of an item still listed: the same function's, under the same key.
        let is_of = |ch: &ReviewChoice, item: &atlas_api::ReviewOpenItem| {
            let written = item.written.as_ref().unwrap_or(&item.key);
            ch.after.is_some() && key_of(ch) == *written && elsewhere(ch, own).is_none()
        };
        // The same reason under its variable's new name.
        let renamed = |ch: &ReviewChoice| match &ch.kind {
            ReviewChoiceKind::ReadingOpen { was: Some(was), .. } if ch.before == ch.after => {
                Some(words::renamed_reason(was))
            }
            _ => None,
        };
        let apart: Vec<&&ReviewChoice> = changed
            .iter()
            .filter(|ch| !detail.open_items.iter().any(|i| is_of(ch, i)))
            .collect();
        let count = detail.open_items.len() + apart.iter().filter(|ch| ch.after.is_some()).count();
        section(
            ui,
            "Left open",
            &if count == 0 {
                String::new()
            } else {
                format!("{count} · the reasons given")
            },
        );
        if detail.open_items.is_empty() && apart.is_empty() {
            small(ui, "No open reasons recorded.", Ink::Muted);
            return;
        }
        let small_font = t.font(t.text.small);
        let format = |colour| egui::TextFormat::simple(small_font.clone(), colour);
        let line = |ui: &mut Ui,
                    key: &str,
                    reason: &str,
                    state: Option<&str>,
                    was: Option<&str>,
                    sources: &[atlas_api::ReviewChoiceSource],
                    before_sources: &[atlas_api::ReviewChoiceSource]| {
            let mut job = LayoutJob::default();
            job.append("• ", 0.0, format(c.muted));
            job.append(&words::plain(key), 0.0, format(c.amber));
            job.append(" · ", 0.0, format(c.muted));
            job.append(&words::plain(reason), 0.0, format(c.fg));
            if let Some(state) = state {
                job.append(&format!(" · {state}"), 0.0, format(c.muted));
            }
            for s in sources {
                let e = evidence(s);
                job.append(" · ", 0.0, format(c.muted));
                if !e.at.is_empty() {
                    job.append(&e.at, 0.0, format(c.teal));
                    job.append(" ", 0.0, format(c.soft));
                }
                job.append(&e.text, 0.0, format(c.soft));
            }
            if let Some(was) = was {
                job.append(
                    &format!(" · was: {}", words::plain(was)),
                    0.0,
                    format(c.muted),
                );
            }
            job.wrap.max_width = ui.available_width();
            let mut said: Vec<String> = vec![format!(
                "{} · {}: {}",
                words::plain(key),
                state.unwrap_or("open"),
                words::plain(reason)
            )];
            if let Some(was) = was {
                said.push(format!("Before: {}", words::plain(was)));
                said.extend(before_sources.iter().map(|s| words::source_said(&s.source)));
            }
            said.extend(sources.iter().map(|s| words::source_said(&s.source)));
            let said = said.join("\n");
            let r = ui.add(egui::Label::new(job));
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &said));
            r.on_hover_text(&said);
        };
        for item in &detail.open_items {
            let renamed = changed
                .iter()
                .find(|ch| is_of(ch, item))
                .and_then(|ch| renamed(ch));
            let state = item
                .stale
                .map(|s| s.words())
                .or(match item.open {
                    Some(true) => None,
                    Some(false) => Some("resolved"),
                    None => Some("status unavailable"),
                })
                .or(renamed.as_deref());
            let reason_change = changed
                .iter()
                .find(|ch| is_of(ch, item) && ch.before.is_some() && ch.before != ch.after);
            line(
                ui,
                &item.key,
                &item.reason,
                state,
                reason_change.and_then(|ch| ch.before.as_deref()),
                &item.sources,
                reason_change.map_or(&[][..], |ch| ch.before_sources.as_slice()),
            );
        }
        // A reason the pull request takes away says what it was, with what backed it then; one it
        // gives another function is as recorded: nothing here reads that function's open items.
        for choice in apart {
            let key = match of_other(choice, &detail.choices, own) {
                Some(of) => format!("{} {of}", key_of(choice)),
                None => key_of(choice),
            };
            match &choice.after {
                Some(reason) => {
                    let was = choice.before.as_deref().filter(|was| was != reason);
                    line(
                        ui,
                        &key,
                        reason,
                        Some(renamed(choice).as_deref().unwrap_or("status unavailable")),
                        was,
                        &choice.sources,
                        if was.is_some() {
                            &choice.before_sources
                        } else {
                            &[]
                        },
                    );
                }
                None => line(
                    ui,
                    &key,
                    choice.before.as_deref().unwrap_or(""),
                    Some("no longer open"),
                    None,
                    &choice.before_sources,
                    &[],
                ),
            }
        }
    }

    /// The result's switch, below the function's own sections: the header, the manual page or
    /// the C, and for the C, after, before or the difference.
    fn result_switch(&mut self, ui: &mut Ui, r: &Review, stops: bool) {
        let t = Tokens::of(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(
                RichText::new("RESULT")
                    .font(t.bold_in(ui.ctx(), t.text.group))
                    .color(t.colour.soft),
            );
            ui.label(
                RichText::new(words::result_sub(stops, super::changed(r)))
                    .font(t.font(t.text.small))
                    .color(t.colour.muted),
            );
            if stops {
                return;
            }
            ui.add_space(t.space.gap);
            for (w, k) in [
                (words::TAB_C, Tab::C),
                (words::TAB_HEADER, Tab::Header),
                (words::TAB_MANUAL, Tab::Manual),
            ] {
                if crate::blocks::shell::choice(ui, w, self.tab == k).clicked() {
                    self.tab = k;
                }
            }
            if self.tab != Tab::C {
                return;
            }
            ui.add_space(t.space.gap);
            ui.label(RichText::new("│").color(t.colour.line));
            ui.add_space(t.space.gap);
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
    }

    /// The code pane's height: the rest of the column where that is room enough to read, else
    /// the column's whole height, so scrolled to it fills the column; never more than the code.
    fn pane_height(ui: &Ui, rows: usize) -> f32 {
        let t = Tokens::of(ui.ctx());
        let viewport = ui.clip_rect();
        let line = CodeView::line_height(&t);
        let content = rows as f32 * line + 24.0;
        let rest = viewport.bottom() - ui.cursor().top() - t.space.gap - PANE_FRAME;
        let whole = viewport.height() - 2.0 * t.space.section - PANE_FRAME;
        let room = if rest >= 12.0 * line { rest } else { whole };
        room.min(content).max(4.0 * line)
    }

    fn code(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        function: &ReviewFunction,
        detail: &ReviewDetail,
    ) {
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
        let unread = |side| detail.c_unread.contains(&side);
        match self.code_mode {
            CodeMode::Before if unread(ReviewSide::Before) => {
                small(ui, words::c_not_known(&[ReviewSide::Before]), Ink::Amber);
            }
            CodeMode::Diff if !detail.c_unread.is_empty() => {
                small(ui, words::c_not_known(&detail.c_unread), Ink::Amber);
            }
            CodeMode::After if unread(ReviewSide::After) => {
                small(ui, words::c_not_known(&[ReviewSide::After]), Ink::Amber);
            }
            CodeMode::Before => {
                // Not aligned where the other side is not known: the C read is shown all the same.
                let aligned = detail.c_rows.iter().filter_map(|r| r.here.as_ref());
                let alone = detail.before_c.iter();
                let alone = alone.take(if detail.c_unread.is_empty() {
                    0
                } else {
                    usize::MAX
                });
                let lines = aligned
                    .chain(alone)
                    .map(|s| (Mark::Context, s.clone()))
                    .collect::<Vec<_>>();
                if lines.is_empty() {
                    small(ui, "Before C is unavailable.", Ink::Muted);
                }
                lines_box(ui, &lines, None, "review-before");
            }
            CodeMode::Diff => self.semantic_diff(ui, detail),
            CodeMode::After => {
                small(ui, "After this pull request · renamed identifiers underlined · evidence lines marked · click a name for its row", Ink::Muted);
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
                let height = Self::pane_height(ui, detail.after_c.len());
                // A row is centred in what the column shows of the box: scroll the column to the box
                // first, and the box to its row once the column shows it whole.
                let clip = ui.clip_rect();
                let top = ui.cursor().top();
                let fits =
                    top >= clip.top() - 1.0 && top + height + PANE_FRAME <= clip.bottom() + 1.0;
                let rows_now = fits || self.jump_waited >= 3;
                let scroll = scroll.filter(|_| rows_now);
                // Its own room: in the column's scroll area the box would otherwise shrink to what
                // is left on screen under the sections, a few lines.
                let out = ui
                    .allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), height + PANE_FRAME),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            CodeView::new(
                                Id::new(("review-after", &function.id, &function.head)),
                                &kinds,
                                columns,
                            )
                            .max_height(Some(height))
                            .scroll_to(scroll)
                            .show(ui, |line| {
                                let evidence =
                                    selected.is_some_and(|c| c.evidence_lines.contains(&line));
                                let any_evidence = detail
                                    .choices
                                    .iter()
                                    .any(|c| c.evidence_lines.contains(&line));
                                let identifier =
                                    selected.is_some_and(|c| c.identifier_lines.contains(&line));
                                Row::Line {
                                    number: line + 1,
                                    tokens: detail.after_c[line]
                                        .tokens
                                        .iter()
                                        .enumerate()
                                        .map(|(token_index, token)| {
                                            let choice = choice_at(
                                                detail,
                                                line,
                                                token_index,
                                                self.selected_choice,
                                            );
                                            let renamed = choice.is_some_and(|_| {
                                                detail.renamed.iter().any(|r| {
                                                    detail.choices.get(r.choice).is_some_and(|c| {
                                                        c.identifier_tokens
                                                            .contains(&(line, token_index))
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
                                                } else if choice.is_some()
                                                    && choice == self.selected_choice
                                                {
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
                            })
                        },
                    )
                    .inner;
                if self.jump_code {
                    // Bring the code box into the outer column's viewport as well as scrolling
                    // its own virtual rows. Clicking back on an identifier returns to its row.
                    if !fits {
                        ui.scroll_to_rect_animation(
                            out.area,
                            Some(egui::Align::Center),
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                    if rows_now {
                        self.jump_code = false;
                        self.jump_waited = 0;
                    } else {
                        self.jump_waited += 1;
                        ui.ctx().request_repaint();
                    }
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

    /// The function's context, in the result column under the verdict: who calls it, what it
    /// calls and the globals it touches, from what the app already has; what is not there says
    /// so rather than guessing.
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
        ui.spacing_mut().item_spacing.y = Tokens::of(ui.ctx()).space.small;
        let t = Tokens::of(ui.ctx());
        let entry = |ui: &mut Ui, name: &str, aside: &str| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = t.space.small;
                ui.label(
                    RichText::new(name)
                        .font(t.font(t.text.small))
                        .color(t.colour.bright),
                );
                if !aside.is_empty() {
                    ui.label(
                        RichText::new(aside)
                            .font(t.font(t.text.small))
                            .color(t.colour.muted),
                    );
                }
            });
        };
        let rule = |ui: &mut Ui| {
            ui.add_space(t.space.small);
            ui.separator();
        };
        section(
            ui,
            "Who calls it",
            &format!(
                "measured callers, {}",
                words::review_function_image(&function.id)
            ),
        );
        // Asked of the review on the function's own platform and firmware, whatever the project
        // is opened on (atl-107.64). The measured accesses below are the project's own.
        let same_session = atlas.project(atlas.revision()).is_ok_and(|project| {
            project.platform == function.id.platform
                && project.firmware.as_deref() == Some(function.id.firmware.as_str())
        });
        match atlas.review_call_sites(atlas.revision(), &function.id) {
            Ok(sites) => {
                let mut callers: Vec<(String, String, usize)> = Vec::new();
                for group in &sites.groups {
                    for site in &group.sites {
                        let name = site
                            .caller
                            .as_ref()
                            .map(|(name, _)| name.clone())
                            .unwrap_or_else(|| "caller not identified".into());
                        match callers
                            .iter_mut()
                            .find(|(n, image, _)| *n == name && *image == site.image)
                        {
                            Some(caller) => caller.2 += 1,
                            None => callers.push((name, site.image.clone(), 1)),
                        }
                    }
                }
                for (name, image, n) in &callers {
                    let sites = if *n == 1 {
                        "1 site".to_string()
                    } else {
                        format!("{n} sites")
                    };
                    entry(ui, name, &format!("{image} · {sites}"));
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
        rule(ui);
        section(ui, "It calls", "");
        let mut calls: Vec<(&str, String)> = Vec::new();
        for call in detail.after_c.iter().flat_map(|l| &l.calls) {
            if !calls.iter().any(|(name, _)| *name == call.name) {
                let of = call
                    .target
                    .as_ref()
                    .map(|f| f.library.clone())
                    .unwrap_or_default();
                calls.push((&call.name, of));
            }
        }
        calls.sort();
        for (name, of) in &calls {
            entry(ui, name, of);
        }
        if calls.is_empty() {
            small(ui, "No calls in the available after C.", Ink::Muted);
        }
        rule(ui);
        section(ui, "Globals it touches", "");
        // A global the pull request names is found by its resolved token positions, never by
        // its spelling; its address and type come from its choices.
        let mut globals: Vec<(String, String)> = Vec::new();
        for (line, row) in detail.after_c.iter().enumerate() {
            for (index, token) in row.tokens.iter().enumerate() {
                if token.kind != atlas_api::TokenKind::Global
                    || globals.iter().any(|(name, _)| *name == token.text)
                {
                    continue;
                }
                let named: Vec<&ReviewChoice> = detail
                    .choices
                    .iter()
                    .filter(|c| {
                        matches!(c.kind, ReviewChoiceKind::Global { .. })
                            && c.identifier_tokens.contains(&(line, index))
                    })
                    .collect();
                let mut aside = Vec::new();
                if let Some(ReviewChoiceKind::Global { address }) = named.first().map(|c| &c.kind) {
                    aside.push(address.clone());
                }
                if let Some(ty) = named
                    .iter()
                    .find(|c| last(&c.field) == "type")
                    .and_then(|c| c.after.clone())
                {
                    aside.push(ty);
                }
                if named
                    .iter()
                    .any(|c| last(&c.field) == "name" && c.before.is_none())
                {
                    aside.push("new".into());
                }
                globals.push((token.text.clone(), aside.join(" · ")));
            }
        }
        for (name, aside) in &globals {
            entry(ui, name, aside);
        }
        if globals.is_empty() {
            small(ui, "No globals in the available after C.", Ink::Muted);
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

    /// A local's name and type, and the entry-internal fields the base files key it by.
    fn local(detail: &ReviewDetail) -> Vec<ReviewChoice> {
        let storage = "0x100 stack -0x8 None".to_string();
        let kind = ReviewChoiceKind::Local {
            storage: storage.clone(),
        };
        let choice = |field: &str, after: &str, guess: Option<&str>| {
            let mut c = detail.choices[0].clone();
            c.entry = storage.clone();
            c.function = Some(own("fn_100"));
            c.field = field.into();
            c.kind = kind.clone();
            c.before = None;
            c.after = Some(after.into());
            c.guess = guess.map(str::to_string);
            c
        };
        vec![
            choice("function", "0x100", None),
            choice("stack", "-0x8", None),
            choice("name", "sample_count", Some("uStack_8")),
            choice("type", "uint32_t", Some("undefined4")),
        ]
    }

    #[test]
    fn entry_internal_fields_are_not_rows_and_a_base_guess_is_the_before() {
        let mut detail = detail();
        detail.choices = local(&detail);
        let own = own("fn_100");
        let (rows, members) = rows(&detail, &own);
        assert_eq!(rows.len(), 1);
        assert_eq!(members, vec![vec![2, 3]]);
        assert_eq!(rows[0].what, "stack -0x8");
        assert_eq!(rows[0].before, "undefined4 uStack_8");
        assert_eq!(rows[0].after, "uint32_t sample_count");
        assert_eq!(rows[0].before_hover.as_deref(), Some(GUESS));
        // Control: the same fields of an argument are its own choices, listed beside the local.
        let mut shown = detail.clone();
        for c in &mut shown.choices[..2] {
            c.kind = ReviewChoiceKind::Parameter { position: 0 };
        }
        assert_eq!(rows_of(&shown), 3);
        // Control: without the base's guess the before is empty.
        for c in &mut detail.choices {
            c.guess = None;
        }
        let (rows, _) = super::rows(&detail, &own);
        assert_eq!(rows[0].before, "—");
        assert!(rows[0].before_hover.is_none());
    }

    fn rows_of(detail: &ReviewDetail) -> usize {
        rows(detail, &own("fn_100")).0.len()
    }

    fn own(function: &str) -> ReviewFunctionId {
        ReviewFunctionId {
            platform: "ps4".into(),
            firmware: "11.00".into(),
            function: atlas_api::FunctionId::base("libSynthetic", function),
        }
    }

    /// `function`'s own name, first given by the pull request.
    fn named(detail: &ReviewDetail, function: &str, name: &str) -> ReviewChoice {
        let mut c = detail.choices[0].clone();
        c.entry = function.replace("fn_", "0x");
        c.function = Some(own(function));
        c.field = "name".into();
        c.kind = ReviewChoiceKind::Name;
        c.before = None;
        c.after = Some(name.into());
        c
    }

    #[test]
    fn a_callees_before_is_its_own_never_the_reviewed_functions_with_a_guess_control() {
        let mut detail = detail();
        detail.before_name = Some("old_caller".into());
        let mut callee = named(&detail, "fn_200", "read_child");
        callee.guess = None;
        detail.choices = vec![callee];
        let before = |detail: &ReviewDetail| rows(detail, &own("fn_100")).0[0].before.clone();
        assert_eq!(before(&detail), "—");
        // Controls: what the base resolves for the callee itself is shown, stored or guessed.
        detail.choices[0].guess = Some("fn_200".into());
        assert_eq!(before(&detail), "fn_200");
        detail.choices[0].before = Some("old_child".into());
        assert_eq!(before(&detail), "old_child");
    }

    #[test]
    fn another_functions_rows_name_it_with_own_function_and_unresolved_controls() {
        let mut detail = detail();
        let mine = local(&detail);
        let mut theirs = mine.clone();
        for c in &mut theirs {
            c.entry = "0x200 stack -0x8 None".into();
            c.kind = ReviewChoiceKind::Local {
                storage: c.entry.clone(),
            };
            c.function = Some(own("fn_200"));
        }
        // The callee's first: the reviewed function's rows still lead their group.
        detail.choices = theirs;
        detail.choices.extend(mine.into_iter().map(|mut c| {
            c.function = Some(own("fn_100"));
            c
        }));
        let what = |detail: &ReviewDetail, of: &str| -> Vec<String> {
            let (rows, _) = rows(detail, &own(of));
            rows.into_iter().map(|r| r.what).collect()
        };
        assert_eq!(
            what(&detail, "fn_100"),
            ["stack -0x8", "stack -0x8 · of fn_200"]
        );
        // Control: in the callee's own card it is the other one that is named.
        assert_eq!(
            what(&detail, "fn_200"),
            ["stack -0x8", "stack -0x8 · of fn_100"]
        );
        // The name this pull request gives the callee stands beside its identity.
        let name = named(&detail, "fn_200", "read_child");
        detail.choices.push(name);
        assert_eq!(
            what(&detail, "fn_100"),
            [
                "name · of read_child (fn_200)",
                "stack -0x8",
                "stack -0x8 · of read_child (fn_200)"
            ]
        );
        // Control: a function that did not resolve is still told apart, by its address.
        detail.choices.pop();
        for c in &mut detail.choices {
            c.function = None;
        }
        assert_eq!(
            what(&detail, "fn_100"),
            ["stack -0x8", "stack -0x8 · of 0x200"]
        );
    }

    #[test]
    fn a_source_is_the_kind_the_api_classifies_it_with_person_and_model_controls() {
        let image = || "synthetic.sprx".to_string();
        let measured = [
            Source::CallSite {
                corpus: None,
                image: image(),
                at: "0x104".into(),
            },
            Source::ArgumentFlow {
                chain: "synthetic chain".into(),
            },
            Source::SonyString {
                image: image(),
                at: "0x300".into(),
                text: "synthetic".into(),
            },
        ];
        let mut detail = detail();
        let mut choice = named(&detail, "fn_100", "read_port");
        let by = |detail: &ReviewDetail| rows(detail, &own("fn_100")).0[0].by.clone();
        let mut said = choice
            .sources
            .first()
            .cloned()
            .unwrap_or(ReviewChoiceSource {
                source: measured[0].clone(),
                parts: vec!["name".into()],
                recorded: "{}".into(),
            });
        let mut shown = |source: Source| {
            said.source = source;
            choice.sources = vec![said.clone()];
            detail.choices = vec![choice.clone()];
            by(&detail)
        };
        for source in measured {
            assert_eq!(shown(source), [SourceKind::Measured]);
        }
        // Controls: a person's and a model's reading stay theirs.
        assert_eq!(
            shown(Source::Reading {
                corpus: None,
                image: image(),
                at: "0x104".into(),
            }),
            [SourceKind::You]
        );
        assert_eq!(
            shown(Source::ModelReading {
                model: "example/model".into(),
                image: image(),
                at: "0x104".into(),
                insn: "ret".into(),
            }),
            [SourceKind::Model]
        );
    }
}
