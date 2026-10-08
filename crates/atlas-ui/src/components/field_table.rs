//! FieldTable (ATL-42, ATL-44): a structure's fields over its bytes, one row each, and each run of
//! bytes no field names a gap of its own, dimmed. One component for both kinds of structure, each
//! with its own rules ([`TableKind`]): an API structure's offsets and sizes are a measurement's,
//! locked, its names and types a person's; an image's structure is a person's whole. The head
//! always says which kind it is and where it is saved.
//!
//! Two columns where the tab is wide, one under the other where it is not: on the left the table
//! (offset · size · name · type · ⋯), on the right the evidence of the row selected (its accesses,
//! who made each, what and where; a gap's proposals, each with its Take and the fact it rests on).
//! A field's size follows its type, by the one size the check holds a type to (a [`TypeSize`] the
//! view asks); it is typed only where the type gives none. Every input has a visible label and a
//! hover hint. It changes nothing itself: what a person did is returned as a [`TableAction`],
//! which the view makes one edit.

use std::collections::BTreeMap;

use egui::{Align, Layout, RichText, Ui};

use super::pill::{chip, Tone};
use crate::theme::Theme;

/// Which kind of structure a table edits, and so what may be changed of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    /// names/: an API structure, in the headers. Its offsets and sizes are measured (◐, locked);
    /// a filler is split only where an access begins or ends.
    Api,
    /// annotations/: a structure of one image, a reading aid that reaches no header. Every part is
    /// a person's: fields added anywhere, split, merged, removed, the size.
    Image,
}

impl TableKind {
    /// What the head says it is.
    pub fn words(self) -> &'static str {
        match self {
            TableKind::Api => "API structure — in the headers",
            TableKind::Image => "this image's structure — reading aid only",
        }
    }

    /// The badge beside it.
    pub fn badge(self) -> &'static str {
        match self {
            TableKind::Api => "measured",
            TableKind::Image => "for reading only",
        }
    }
}

/// The bytes a type gives a field, as the view's answer has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeSize {
    /// The type gives them: the size follows it and is not typed.
    Known(u64),
    /// No type, or one whose size this tool cannot say: the size is typed.
    Unknown,
    /// Not answered yet: the size is held until it is.
    Pending,
}

/// A measured access to a row, in three parts: who made it, what it is, where.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessWords {
    /// The function making it: `fn_4000`.
    pub who: String,
    /// `4-byte read`, `takes its address`.
    pub what: String,
    /// `+0x8 · at 0x4000 · through the_cache`.
    pub at: String,
}

/// One row: a field, or a gap (`name` `None`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableRow {
    pub offset: u64,
    pub size: u64,
    pub name: Option<String>,
    pub ty: Option<String>,
    /// Its offset and size are a measurement's: shown ◐, never edited.
    pub locked: bool,
    pub sourced: bool,
    /// Its sources, as chips.
    pub cited: Vec<String>,
    /// What the check refuses of it now.
    pub faults: Vec<String>,
    /// The measured accesses to it.
    pub accesses: Vec<AccessWords>,
    /// What a gap's accesses propose: the button's words and the fact it rests on.
    pub proposals: Vec<(String, String)>,
    /// Where it may be split (offsets of the structure), for a kind that splits only there; empty
    /// for any offset inside it.
    pub splits: Vec<u64>,
    /// It may be merged with the row after it.
    pub merges: bool,
}

impl TableRow {
    /// `+0xc`, the key a refusal names it by.
    pub fn key(&self) -> String {
        format!("+{:#x}", self.offset)
    }

    /// What a gap row says: `gap +0x8 · 48 B`.
    pub fn gap_words(&self) -> String {
        format!("gap {} · {} B", self.key(), self.size)
    }
}

/// A table to draw: its kind, the structure's name and size, where it is saved, its rows, and the
/// last refusal, with the row it is about (`+0xc`, `size`) or none for the whole.
#[derive(Clone, Debug)]
pub struct FieldTable {
    pub kind: TableKind,
    pub name: String,
    pub size: u64,
    pub saved: String,
    pub rows: Vec<TableRow>,
    /// The check's contradictions with no row of their own.
    pub faults: Vec<String>,
    pub refusal: Option<(Option<String>, String)>,
}

/// What a person did on a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableAction {
    /// A field's name, type and size typed (an empty type: none).
    Field {
        offset: u64,
        size: u64,
        name: String,
        ty: String,
    },
    /// A field added (its row opened in the table, from a gap or from Add a field).
    Add {
        offset: u64,
        size: u64,
        name: String,
        ty: String,
    },
    Split {
        offset: u64,
        at: u64,
    },
    Merge {
        offset: u64,
    },
    Remove {
        offset: u64,
    },
    /// Proposal `index` of the gap at `offset` taken.
    Take {
        offset: u64,
        index: usize,
    },
    Size(u64),
}

/// The words of the hover hints, one per input.
pub mod hints {
    pub const NAME: &str = "name: the field's C name";
    pub const TYPE: &str = "type: a C type, e.g. int, const char *, int [11]";
    pub const SIZE_FROM_TYPE: &str = "size: bytes, from the type";
    pub const SIZE_TYPED: &str =
        "size: bytes, typed here because the type gives none (no type, or one this tool cannot \
         size)";
    pub const SIZE_MEASURED: &str = "size: bytes, measured: nothing typed settles it";
    pub const OFFSET: &str = "offset: where the field begins in the structure, +0x8 or 8";
    pub const SPLIT_AT: &str =
        "split at offset: an offset inside the field; the bytes from it on are a field of their \
         own";
    pub const STRUCTURE_SIZE: &str =
        "size of the structure (bytes): 0x38 or 56; Enter, or a click elsewhere, sets it";
}

/// The visible label of the structure's size, and its box's.
pub const STRUCTURE_SIZE: &str = "size of the structure (bytes)";
/// The visible label of the split dialog's box, and the box's.
pub const SPLIT_AT: &str = "split at offset";

/// A field's name, type and size, as text.
#[derive(Clone, Debug, Default, PartialEq)]
struct RowText {
    name: String,
    ty: String,
    size: String,
}

/// What is waiting for its type's size before it is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    Row(u64),
    Add,
}

/// What is typed in a table, and what is selected, kept while it is shown.
#[derive(Default)]
pub struct TableDraft {
    /// The structure it was typed for.
    of: String,
    /// Each row's name, type and size as they were when typing began, and as typed: what the row
    /// holds now seeds it again where it changed.
    rows: BTreeMap<u64, (RowText, RowText)>,
    /// The row whose evidence is shown, by its offset.
    pub selected: Option<u64>,
    /// The field being added: its offset as typed, and its name, type and size.
    adding: Option<(String, RowText)>,
    /// The split dialog: the field's offset, and the offset typed.
    split: Option<(u64, String)>,
    /// The structure's size as typed, and the size it was seeded with.
    size: (String, Option<u64>),
    /// A change made while its type's size was not answered: sent once it is.
    waiting: Option<Waiting>,
}

impl TableDraft {
    /// Empty again for another structure.
    pub fn of(&mut self, name: &str) {
        if self.of != name {
            *self = TableDraft {
                of: name.into(),
                ..TableDraft::default()
            };
        }
    }

    /// What is typed is what the structure holds again: after an edit.
    pub fn settled(&mut self) {
        self.rows.clear();
        self.adding = None;
        self.split = None;
        self.size = Default::default();
        self.waiting = None;
    }

    /// The field-adding row opened at `offset`, `size` bytes (a gap's), as Add a field does it.
    pub fn add_at(&mut self, offset: u64, size: u64) {
        self.selected = Some(offset);
        self.adding = Some((
            format!("+{offset:#x}"),
            RowText {
                size: size.to_string(),
                ..RowText::default()
            },
        ));
    }
}

/// `+0x8`, `8`, `0x8` read as a number of bytes.
pub fn number(text: &str) -> Option<u64> {
    let t = text.trim().trim_start_matches('+');
    match t.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16).ok(),
        None => t.parse().ok(),
    }
}

/// A text box with an accessible label and a hover hint.
fn boxed(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    width: f32,
    placeholder: &str,
    hint: &str,
) -> egui::Response {
    let r = ui
        .add(
            egui::TextEdit::singleline(text)
                .desired_width(width)
                .hint_text(placeholder)
                .id_salt(("field-table", label)),
        )
        .on_hover_text(hint);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, label));
    r
}

/// A box showing a size that is not typed: from the type, or measured.
fn shown_size(ui: &mut Ui, label: &str, text: &str, width: f32, hint: &str) {
    let mut shown = text.to_string();
    let r = ui
        .add_enabled(
            false,
            egui::TextEdit::singleline(&mut shown)
                .desired_width(width)
                .id_salt(("field-table", label)),
        )
        .on_disabled_hover_text(hint);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, false, label));
}

/// The size box of a row or of the field being added: shown from the type where it gives one,
/// typed where it does not. Whether it is a typed box, and its response.
fn size_box(
    ui: &mut Ui,
    label: &str,
    typed: &mut RowText,
    width: f32,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<egui::Response> {
    let ty_size = if typed.ty.trim().is_empty() {
        TypeSize::Unknown
    } else {
        size_of(typed.ty.trim())
    };
    match ty_size {
        TypeSize::Known(n) => {
            typed.size = n.to_string();
            let hint = format!("{}: {} is {n}", hints::SIZE_FROM_TYPE, typed.ty.trim());
            shown_size(ui, label, &typed.size, width, &hint);
            None
        }
        TypeSize::Pending => {
            shown_size(ui, label, &typed.size, width, hints::SIZE_FROM_TYPE);
            None
        }
        TypeSize::Unknown => Some(boxed(
            ui,
            label,
            &mut typed.size,
            width,
            "4",
            hints::SIZE_TYPED,
        )),
    }
}

/// The bytes a field of type `ty` holds: the type's where it gives them, else `typed`, else
/// `fallback`; `None` while the type's size is not answered.
fn resolved(
    ty: &str,
    typed: &str,
    fallback: u64,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<u64> {
    let typed = || number(typed).unwrap_or(fallback);
    if ty.trim().is_empty() {
        return Some(typed());
    }
    match size_of(ty.trim()) {
        TypeSize::Known(n) => Some(n),
        TypeSize::Unknown => Some(typed()),
        TypeSize::Pending => None,
    }
}

/// The widths of the table's columns, from the width it has.
struct Widths {
    offset: f32,
    size: f32,
    name: f32,
    ty: f32,
    more: f32,
}

impl Widths {
    fn of(width: f32) -> Widths {
        let (offset, size, more) = (66.0, 44.0, 26.0);
        let rest = (width - offset - size - more - 36.0).max(170.0);
        Widths {
            offset,
            size,
            name: rest * 0.45,
            ty: rest * 0.55,
            more,
        }
    }
}

/// The table drawn: its head, then the rows and the evidence of the row selected.
pub fn field_table(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<TableAction> {
    draft.of(&table.name);
    if draft.adding.is_none()
        && draft
            .selected
            .is_some_and(|s| !table.rows.iter().any(|r| r.offset == s))
    {
        draft.selected = None;
    }
    let mut action = head(ui, t, table, draft);
    ui.add_space(6.0);
    if ui.available_width() >= 620.0 {
        let left = (ui.available_width() * 0.58).max(360.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_width(left);
                action = action.take().or(rows(ui, t, table, draft, size_of));
            });
            // Space, not a separator: a separator in a row takes all the height left, and what is
            // drawn under the table would be pushed out of sight.
            ui.add_space(14.0);
            ui.vertical(|ui| {
                action = action.take().or(evidence(ui, t, table, draft));
            });
        });
    } else {
        action = action.take().or(rows(ui, t, table, draft, size_of));
        ui.separator();
        action = action.take().or(evidence(ui, t, table, draft));
    }
    action.or(split_dialog(ui, t, table, draft))
}

/// The head: the name, the size, the kind and where it is saved; an image's structure's size,
/// edited; the faults and the refusal of the whole.
fn head(ui: &mut Ui, t: &Theme, table: &FieldTable, draft: &mut TableDraft) -> Option<TableAction> {
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&table.name).color(t.bright).strong());
        ui.label(
            RichText::new(format!("{} ({:#x}) bytes", table.size, table.size))
                .size(t.small)
                .color(t.dim),
        );
        chip(ui, t, table.kind.badge(), Tone::Neutral, None);
    });
    ui.label(
        RichText::new(format!("{} · saved in {}", table.kind.words(), table.saved))
            .size(t.small)
            .color(t.soft),
    );
    match table.kind {
        TableKind::Api => {
            ui.label(
                RichText::new("◐ offsets and sizes are measured: only names and types are typed")
                    .size(t.small)
                    .color(t.faint),
            );
        }
        TableKind::Image => {
            let (text, seed) = &mut draft.size;
            if *seed != Some(table.size) {
                *seed = Some(table.size);
                *text = table.size.to_string();
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(STRUCTURE_SIZE).color(t.soft))
                    .on_hover_text(hints::STRUCTURE_SIZE);
                let r = boxed(
                    ui,
                    STRUCTURE_SIZE,
                    text,
                    64.0,
                    "0x38",
                    hints::STRUCTURE_SIZE,
                );
                if r.lost_focus() {
                    if let Some(n) = number(text).filter(|n| *n != table.size) {
                        action = Some(TableAction::Size(n));
                    }
                }
            });
            if let Some(why) = refusal_at(table, "size") {
                refused(ui, t, why);
            }
        }
    }
    for f in &table.faults {
        chip(ui, t, &crate::words::plain(f), Tone::Red, None);
    }
    if let Some((None, why)) = &table.refusal {
        refused(ui, t, why);
    }
    action
}

/// A refusal beside the row or the box it is about (ATL-55.3), in plain words, saying nothing
/// changed.
fn refused(ui: &mut Ui, _t: &Theme, why: &str) {
    crate::blocks::Refused::new(&crate::words::plain(why))
        .precise(&crate::words::precise(why))
        .note(crate::words::NOTHING_CHANGED)
        .show(ui);
}

/// The refusal about the row `key`, if the last one was.
fn refusal_at<'a>(table: &'a FieldTable, key: &str) -> Option<&'a str> {
    table
        .refusal
        .as_ref()
        .filter(|(at, _)| at.as_deref() == Some(key))
        .map(|(_, why)| why.as_str())
}

/// The table's rows: a head of its columns, each field and each gap, the field being added, and
/// Add a field under them.
fn rows(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<TableAction> {
    let w = Widths::of(ui.available_width());
    let mut action = None;
    ui.horizontal(|ui| {
        let col = |ui: &mut Ui, text: &str, width: f32, hint: &str| {
            ui.add_sized(
                [width, 16.0],
                egui::Label::new(RichText::new(text).size(t.small).color(t.dim)),
            )
            .on_hover_text(hint);
        };
        col(ui, "offset", w.offset, "where it begins in the structure");
        col(ui, "size", w.size, hints::SIZE_FROM_TYPE);
        col(ui, "name", w.name, hints::NAME);
        col(ui, "type", w.ty, hints::TYPE);
    });
    ui.separator();
    // The field being added sits after the gap it was opened at, else under the rows.
    let adding_at = draft.adding.as_ref().and_then(|(o, _)| number(o));
    let mut add_shown = false;
    for (i, row) in table.rows.iter().enumerate() {
        match &row.name {
            None => {
                gap_row(ui, t, table, draft, row, &w);
                if adding_at == Some(row.offset) {
                    add_shown = true;
                    action = action.take().or(add_row(ui, t, draft, &w, size_of));
                }
            }
            Some(name) => {
                let typed = field_row(ui, t, table, draft, (i, row, name), &w, size_of);
                action = action.take().or(typed);
            }
        }
    }
    if draft.adding.is_some() && !add_shown {
        action = action.take().or(add_row(ui, t, draft, &w, size_of));
    }
    if table.kind == TableKind::Image && draft.adding.is_none() {
        ui.add_space(4.0);
        if ui
            .button("+ Add a field")
            .on_hover_text("a row opens in the table at the first gap, its offset filled")
            .clicked()
        {
            let (offset, size) = table
                .rows
                .iter()
                .find(|r| r.name.is_none())
                .map_or((table.size, 4), |r| (r.offset, r.size));
            draft.add_at(offset, size);
        }
    }
    if let Some((Some(at), why)) = &table.refusal {
        if at != "size" && !table.rows.iter().any(|r| r.key() == *at) {
            refused(ui, t, &format!("{at}: {why}"));
        }
    }
    action
}

/// A gap's row, dimmed: its offset and `gap +0x8 · 48 B` (each selects it), and `+`, which opens
/// the row of a field added there.
fn gap_row(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
    row: &TableRow,
    w: &Widths,
) {
    let key = row.key();
    let on = draft.selected == Some(row.offset);
    ui.horizontal(|ui| {
        let off = ui
            .add_sized(
                [w.offset, 20.0],
                egui::Button::selectable(on, RichText::new(&key).monospace().color(t.faint)),
            )
            .on_hover_text("show its accesses and what they propose");
        let words = row.gap_words();
        let gap = ui
            .add_sized(
                [w.size + w.name + w.ty + 8.0, 20.0],
                egui::Button::selectable(on, RichText::new(&words).italics().color(t.faint)),
            )
            .on_hover_text("bytes no field names: select it for what its accesses propose");
        if off.clicked() || gap.clicked() {
            draft.selected = Some(row.offset);
        }
        if table.kind == TableKind::Image {
            let r = ui
                .add_sized([w.more, 20.0], egui::Button::new("+"))
                .on_hover_text("add a field here: its row opens with the offset filled");
            let label = format!("Add a field at {key}");
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
            if r.clicked() {
                draft.add_at(row.offset, row.size);
            }
        }
    });
    if let Some(why) = refusal_at(table, &key) {
        refused(ui, t, why);
    }
}

/// A field's row: its offset (selects it), its size (from its type, or typed, or measured), its
/// name and type typed in place, its ⋯ menu; the refusal about it under it.
fn field_row(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
    (i, row, name): (usize, &TableRow, &str),
    w: &Widths,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<TableAction> {
    let key = row.key();
    let on = draft.selected == Some(row.offset);
    let now = RowText {
        name: name.to_string(),
        ty: row.ty.clone().unwrap_or_default(),
        size: row.size.to_string(),
    };
    let (seed, typed) = draft
        .rows
        .entry(row.offset)
        .or_insert_with(|| (now.clone(), now.clone()));
    if *seed != now {
        *seed = now.clone();
        *typed = now.clone();
    }
    let mut action = None;
    let (mut select, mut send, mut split) = (false, false, false);
    ui.horizontal(|ui| {
        let lock = if row.locked { "◐ " } else { "" };
        let off = ui
            .add_sized(
                [w.offset, 20.0],
                egui::Button::selectable(on, RichText::new(format!("{lock}{key}")).monospace()),
            )
            .on_hover_text("show its accesses and sources");
        off.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &key));
        select |= off.clicked();
        let size_label = format!("size {key}");
        if row.locked {
            shown_size(
                ui,
                &size_label,
                &row.size.to_string(),
                w.size,
                hints::SIZE_MEASURED,
            );
        } else if let Some(r) = size_box(ui, &size_label, typed, w.size, size_of) {
            select |= r.gained_focus();
            send |= r.lost_focus();
        }
        let a = boxed(
            ui,
            &format!("name {key}"),
            &mut typed.name,
            w.name,
            "a name",
            hints::NAME,
        );
        let b = boxed(
            ui,
            &format!("type {key}"),
            &mut typed.ty,
            w.ty,
            "int [11]",
            hints::TYPE,
        );
        select |= a.gained_focus() || b.gained_focus();
        send |= a.lost_focus() || b.lost_focus();
        let (more, picked) = egui::containers::menu::MenuButton::new("⋯")
            .ui(ui, |ui| menu(ui, table, (i, row, name)));
        let label = format!("actions {key}");
        more.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        more.on_hover_text("split, merge or remove the field");
        match picked.and_then(|r| r.inner) {
            Some(Menu::Do(a)) => action = Some(a),
            Some(Menu::SplitAsked) => (select, split) = (true, true),
            None => {}
        }
    });
    if split {
        draft.split = Some((row.offset, String::new()));
    }
    if select {
        draft.selected = Some(row.offset);
    }
    if send || draft.waiting == Some(Waiting::Row(row.offset)) {
        let typed = &draft.rows[&row.offset].1;
        let changed = typed.name.trim() != name
            || typed.ty.trim() != row.ty.as_deref().unwrap_or("")
            || (!row.locked && number(&typed.size).is_some_and(|n| n != row.size));
        let size = if row.locked {
            Some(row.size)
        } else {
            resolved(&typed.ty, &typed.size, row.size, size_of)
        };
        match (changed, size) {
            (true, Some(size)) => {
                draft.waiting = None;
                action = Some(TableAction::Field {
                    offset: row.offset,
                    size,
                    name: typed.name.trim().into(),
                    ty: typed.ty.trim().into(),
                });
            }
            (true, None) => draft.waiting = Some(Waiting::Row(row.offset)),
            (false, _) => {
                if draft.waiting == Some(Waiting::Row(row.offset)) {
                    draft.waiting = None;
                }
            }
        }
    }
    if let Some(why) = refusal_at(table, &key) {
        refused(ui, t, why);
    }
    action
}

/// What a ⋯ menu's item did.
enum Menu {
    Do(TableAction),
    SplitAsked,
}

/// A field's ⋯ menu: Split (at a measured offset, or at one asked in the split dialog), Merge with
/// the field after it, Remove.
fn menu(ui: &mut Ui, table: &FieldTable, (i, row, name): (usize, &TableRow, &str)) -> Option<Menu> {
    let key = row.key();
    let mut out = None;
    if row.splits.is_empty()
        && table.kind == TableKind::Image
        && row.size > 1
        && ui
            .button(format!("Split {key}…"))
            .on_hover_text("asks the offset to split at")
            .clicked()
    {
        out = Some(Menu::SplitAsked);
    }
    for p in &row.splits {
        if ui.button(format!("Split at +{p:#x}")).clicked() {
            out = Some(Menu::Do(TableAction::Split {
                offset: row.offset,
                at: *p,
            }));
        }
    }
    let next = table.rows[i + 1..].iter().any(|r| r.name.is_some());
    if row.merges
        && next
        && ui
            .button(format!("Merge {key}"))
            .on_hover_text("with the field after it, under this name")
            .clicked()
    {
        out = Some(Menu::Do(TableAction::Merge { offset: row.offset }));
    }
    if ui
        .button(format!("Remove {key}"))
        .on_hover_text(format!("{name}: its bytes a gap again"))
        .clicked()
    {
        out = Some(Menu::Do(TableAction::Remove { offset: row.offset }));
    }
    if out.is_some() {
        ui.close();
    }
    out
}

/// The row of the field being added: its offset filled, its size from its type (or typed), its
/// name and type; Add the field and Cancel.
fn add_row(
    ui: &mut Ui,
    t: &Theme,
    draft: &mut TableDraft,
    w: &Widths,
    size_of: &dyn Fn(&str) -> TypeSize,
) -> Option<TableAction> {
    let (offset, typed) = draft.adding.as_mut()?;
    let (mut add, mut cancel) = (false, false);
    egui::Frame::new()
        .fill(t.raised)
        .corner_radius(t.radius_small)
        .inner_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                boxed(
                    ui,
                    "new field offset",
                    offset,
                    w.offset - 8.0,
                    "+0x8",
                    hints::OFFSET,
                );
                size_box(ui, "new field size", typed, w.size, size_of);
                let at = number(offset).map_or("field".into(), |o| format!("field_{o:#x}"));
                boxed(
                    ui,
                    "new field name",
                    &mut typed.name,
                    w.name,
                    &at,
                    hints::NAME,
                );
                boxed(
                    ui,
                    "new field type",
                    &mut typed.ty,
                    w.ty,
                    "int",
                    hints::TYPE,
                );
            });
            ui.horizontal(|ui| {
                add |= ui
                    .button("Add the field")
                    .on_hover_text("one edit: the field, written with a reading of the image")
                    .clicked();
                cancel |= ui.button("Cancel").clicked();
            });
        });
    if cancel {
        draft.adding = None;
        draft.waiting = None;
        return None;
    }
    if !add && draft.waiting != Some(Waiting::Add) {
        return None;
    }
    let (offset, typed) = draft.adding.as_ref()?;
    let Some(at) = number(offset) else {
        refused(ui, t, "an offset is a number: +0x8 or 8");
        return None;
    };
    match resolved(&typed.ty, &typed.size, 0, size_of) {
        Some(0) => {
            refused(ui, t, "type a size, or a type that gives one");
            None
        }
        Some(size) => {
            draft.waiting = None;
            let name = Some(typed.name.trim().to_string())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| format!("field_{at:#x}"));
            Some(TableAction::Add {
                offset: at,
                size,
                name,
                ty: typed.ty.trim().into(),
            })
        }
        None => {
            draft.waiting = Some(Waiting::Add);
            None
        }
    }
}

/// The evidence of the row selected: what it is, its sources and faults, its accesses (who, what,
/// where), and a gap's proposals with their Take and the fact each rests on.
fn evidence(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
) -> Option<TableAction> {
    let mut action = None;
    let Some(row) = draft
        .selected
        .and_then(|s| table.rows.iter().find(|r| r.offset == s))
    else {
        ui.label(RichText::new("evidence").color(t.bright).strong());
        ui.label(
            RichText::new("select a row: its accesses, and a gap's proposals")
                .size(t.small)
                .color(t.dim),
        );
        return None;
    };
    let what = match (&row.name, &row.ty) {
        (None, _) => row.gap_words(),
        (Some(n), Some(ty)) => format!("{} · {n} · {ty} · {} B", row.key(), row.size),
        (Some(n), None) => format!("{} · {n} · {} B", row.key(), row.size),
    };
    ui.label(RichText::new(what).color(t.bright).strong());
    if row.locked {
        ui.label(
            RichText::new("◐ its offset and size are measured")
                .size(t.small)
                .color(t.faint),
        );
    }
    ui.horizontal_wrapped(|ui| {
        for c in &row.cited {
            chip(ui, t, c, Tone::Neutral, None);
        }
        if row.name.is_some() && !row.sourced {
            chip(ui, t, "unsourced", Tone::Amber, None);
        }
        for f in &row.faults {
            chip(ui, t, f, Tone::Red, None);
        }
    });
    if table.kind == TableKind::Image || !row.accesses.is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("accesses").color(t.bright).strong());
            ui.label(
                RichText::new("who · what · where, through every instance")
                    .size(t.small)
                    .color(t.dim),
            );
        });
        if row.accesses.is_empty() {
            ui.label(
                RichText::new("no measured access reaches it")
                    .size(t.small)
                    .color(t.dim),
            );
        }
        egui::Grid::new(("field-table-accesses", row.offset))
            .num_columns(3)
            .spacing([10.0, 2.0])
            .show(ui, |ui| {
                for a in &row.accesses {
                    ui.label(RichText::new(&a.who).monospace().color(t.fg));
                    ui.label(RichText::new(&a.what).color(t.soft));
                    ui.label(RichText::new(&a.at).size(t.small).color(t.dim));
                    ui.end_row();
                }
            });
    }
    if row.name.is_none() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("proposals").color(t.bright).strong());
            ui.label(
                RichText::new("the fields its accesses propose")
                    .size(t.small)
                    .color(t.dim),
            );
        });
        if row.proposals.is_empty() {
            ui.label(
                RichText::new("none: no access begins in it")
                    .size(t.small)
                    .color(t.dim),
            );
        }
        for (k, (words, fact)) in row.proposals.iter().enumerate() {
            if ui.button(words).on_hover_text(fact).clicked() {
                action = Some(TableAction::Take {
                    offset: row.offset,
                    index: k,
                });
            }
            ui.add(egui::Label::new(RichText::new(fact).size(t.small).color(t.dim)).wrap());
            ui.add_space(2.0);
        }
    }
    action
}

/// The split dialog: `split at offset`, labelled, inside the field; Split and Cancel.
fn split_dialog(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
) -> Option<TableAction> {
    let offset = draft.split.as_ref()?.0;
    let Some(row) = table
        .rows
        .iter()
        .find(|r| r.offset == offset && r.name.is_some())
    else {
        draft.split = None;
        return None;
    };
    let key = row.key();
    let (lo, hi) = (offset + 1, offset + row.size.max(2) - 1);
    let mut action = None;
    let mut close = false;
    let r = super::dialog(
        ui.ctx(),
        t,
        egui::Id::new(("field-table-split", offset)),
        &format!("Split {key}"),
        "the bytes from the offset on are a field of their own",
        340.0,
        |ui| {
            let Some((_, text)) = draft.split.as_mut() else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(SPLIT_AT).color(t.soft))
                    .on_hover_text(hints::SPLIT_AT);
                let b = boxed(
                    ui,
                    SPLIT_AT,
                    text,
                    80.0,
                    &format!("+{lo:#x}"),
                    hints::SPLIT_AT,
                );
                if b.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    action = number(text).map(|at| TableAction::Split { offset, at });
                }
            });
            ui.label(
                RichText::new(format!("inside the field: +{lo:#x} to +{hi:#x}"))
                    .size(t.small)
                    .color(t.dim),
            );
            ui.horizontal(|ui| {
                if ui.button("Split").clicked() {
                    action = number(text).map(|at| TableAction::Split { offset, at });
                }
                close |= ui.button("Cancel").clicked();
            });
        },
    );
    if close || r.should_close || action.is_some() {
        draft.split = None;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An offset reads as hex with `0x`, as decimal without, a leading `+` dropped. The control:
    /// a word is no number.
    #[test]
    fn an_offset_reads_as_typed() {
        assert_eq!(Some(0xc), number("+0xc"));
        assert_eq!(Some(12), number("12"));
        assert_eq!(None, number("mib"));
    }

    /// A field's size is its type's where the type gives one, else what is typed; none while the
    /// type's size is not answered. The control: an unknown type keeps the size typed.
    #[test]
    fn a_size_follows_the_type() {
        let size_of = |t: &str| match t {
            "const char *" => TypeSize::Known(8),
            "int" => TypeSize::Known(4),
            "Later" => TypeSize::Pending,
            _ => TypeSize::Unknown,
        };
        assert_eq!(Some(8), resolved("const char *", "48", 48, &size_of));
        assert_eq!(Some(4), resolved(" int ", "", 48, &size_of));
        assert_eq!(None, resolved("Later", "4", 48, &size_of));
        assert_eq!(Some(12), resolved("Opaque", "12", 48, &size_of));
        assert_eq!(Some(48), resolved("", "", 48, &size_of));
    }
}
