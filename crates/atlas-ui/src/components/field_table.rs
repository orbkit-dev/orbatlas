//! FieldTable (ATL-42): a structure's fields over its bytes, one row each, and each run of bytes no
//! field names a gap, edited in place. One component for both kinds of structure, each with its
//! own rules ([`TableKind`]): an API structure's offsets and sizes are a measurement's, locked, its
//! names and types a person's; an image's structure is a person's whole. The head always says which
//! kind it is and where it is saved. It changes nothing itself: what a person did is returned as a
//! [`TableAction`], which the view makes one edit.

use std::collections::BTreeMap;

use egui::{RichText, Ui};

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
            TableKind::Image => "annotations · this image",
        }
    }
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
    /// The measured accesses to it, in words.
    pub accesses: Vec<String>,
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
}

/// A table to draw: its kind, the structure's name and size, where it is saved, its rows, and the
/// last refusal, with the row it is about (`+0xc`) or none for the whole.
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
    /// A field's name and type typed (an empty type: none).
    Field {
        offset: u64,
        size: u64,
        name: String,
        ty: String,
    },
    /// A field added (`+ field at…`, or Make a field here filled in).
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

/// A field's name and type, as text.
type NameType = (String, String);

/// What is typed in a table, kept while it is shown.
#[derive(Default)]
pub struct TableDraft {
    /// The structure it was typed for.
    of: String,
    /// Each row's name and type as they were when typing began, and as typed: what the row holds
    /// now seeds it again where it changed.
    rows: BTreeMap<u64, (NameType, NameType)>,
    /// `+ field at…`: offset, size, name, type.
    pub add: [String; 4],
    pub size: String,
    /// Each row's split point as typed.
    split: BTreeMap<u64, String>,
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
        self.split.clear();
        self.add = Default::default();
        self.size.clear();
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

/// A text box with an accessible label.
fn boxed(ui: &mut Ui, label: &str, text: &mut String, width: f32, hint: &str) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(width)
            .hint_text(hint)
            .id_salt(("field-table", label)),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, label));
    r
}

/// Whether a box was left with what it holds to be applied: Enter pressed in it, or focus moved
/// away from it.
fn committed(r: &egui::Response) -> bool {
    r.lost_focus()
}

/// The table drawn: its head, its rows, `+ field at…` and the size for an image's structure.
pub fn field_table(
    ui: &mut Ui,
    t: &Theme,
    table: &FieldTable,
    draft: &mut TableDraft,
) -> Option<TableAction> {
    draft.of(&table.name);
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
    if table.kind == TableKind::Api {
        ui.label(
            RichText::new("◐ offsets and sizes are measured: only names and types are typed")
                .size(t.small)
                .color(t.faint),
        );
    }
    for f in &table.faults {
        chip(ui, t, f, Tone::Red, None);
    }
    if let Some((None, why)) = &table.refusal {
        ui.add(egui::Label::new(RichText::new(format!("× {why}")).color(t.red)).wrap());
    }
    ui.add_space(4.0);
    // One block per row, wrapped to the tab's width: the offset and size, then the name and the
    // type (or the gap and its proposals), then what may be done to it, then what it rests on.
    {
        {
            for (i, row) in table.rows.iter().enumerate() {
                let key = row.key();
                let lock = if row.locked { "◐ " } else { "" };
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{lock}{key}"))
                            .monospace()
                            .color(t.dim),
                    );
                    ui.label(
                        RichText::new(format!("{} B", row.size))
                            .monospace()
                            .color(t.dim),
                    );
                });
                match &row.name {
                    None => {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(format!("gap {key}, {} bytes", row.size))
                                    .color(t.muted),
                            );
                            for (k, (words, fact)) in row.proposals.iter().enumerate() {
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button(words).on_hover_text(fact).clicked() {
                                        action = Some(TableAction::Take {
                                            offset: row.offset,
                                            index: k,
                                        });
                                    }
                                    ui.label(RichText::new(fact).size(t.small).color(t.dim));
                                });
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            if table.kind == TableKind::Image
                                && ui
                                    .button(format!("Make a field here {key}"))
                                    .on_hover_text("fill in + field at… with the gap")
                                    .clicked()
                            {
                                draft.add = [
                                    key.clone(),
                                    row.size.to_string(),
                                    format!("field_{:#x}", row.offset),
                                    String::new(),
                                ];
                            }
                        });
                    }
                    Some(name) => {
                        let now = (name.clone(), row.ty.clone().unwrap_or_default());
                        let (seed, (n, ty)) = draft
                            .rows
                            .entry(row.offset)
                            .or_insert_with(|| (now.clone(), now.clone()));
                        if *seed != now {
                            *seed = now.clone();
                            (*n, *ty) = now.clone();
                        }
                        let mut typed = None;
                        ui.horizontal_wrapped(|ui| {
                            let a = boxed(ui, &format!("name {key}"), n, 140.0, "a name");
                            let b = boxed(ui, &format!("type {key}"), ty, 140.0, "int [11]");
                            if (committed(&a) || committed(&b))
                                && (n.trim() != name
                                    || ty.trim() != row.ty.as_deref().unwrap_or(""))
                            {
                                typed = Some(TableAction::Field {
                                    offset: row.offset,
                                    size: row.size,
                                    name: n.trim().into(),
                                    ty: ty.trim().into(),
                                });
                            }
                        });
                        if typed.is_some() {
                            action = typed;
                        }
                        ui.horizontal_wrapped(|ui| {
                            let s = draft.split.entry(row.offset).or_default();
                            if row.splits.is_empty() && table.kind == TableKind::Image {
                                boxed(ui, &format!("split {key} at"), s, 52.0, "+0x10");
                                if ui.button(format!("Split {key}")).clicked() {
                                    if let Some(at) = number(s) {
                                        action = Some(TableAction::Split {
                                            offset: row.offset,
                                            at,
                                        });
                                    }
                                }
                            }
                            for p in &row.splits {
                                if ui.button(format!("Split at +{p:#x}")).clicked() {
                                    action = Some(TableAction::Split {
                                        offset: row.offset,
                                        at: *p,
                                    });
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
                                action = Some(TableAction::Merge { offset: row.offset });
                            }
                            if ui
                                .button(format!("Remove {key}"))
                                .on_hover_text(format!("{name}: its bytes a gap again"))
                                .clicked()
                            {
                                action = Some(TableAction::Remove { offset: row.offset });
                            }
                        });
                    }
                }
                // Under the row: its sources, its faults, its accesses, the refusal about it.
                let refused = table
                    .refusal
                    .as_ref()
                    .filter(|(at, _)| at.as_deref() == Some(key.as_str()))
                    .map(|(_, why)| why.clone());
                let quiet = row.cited.is_empty()
                    && row.faults.is_empty()
                    && row.accesses.is_empty()
                    && refused.is_none();
                if !quiet {
                    ui.vertical(|ui| {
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
                        for a in &row.accesses {
                            ui.label(RichText::new(a).size(t.small).color(t.dim));
                        }
                        if let Some(why) = refused {
                            ui.add(
                                egui::Label::new(RichText::new(format!("× {why}")).color(t.red))
                                    .wrap(),
                            );
                        }
                    });
                }
            }
        }
    }
    if table.kind == TableKind::Image {
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("+ field at").color(t.soft));
            let [o, s, n, ty] = &mut draft.add;
            boxed(ui, "field at", o, 52.0, "+0x8");
            boxed(ui, "field size", s, 40.0, "4");
            boxed(ui, "field name", n, 110.0, "len");
            boxed(ui, "field type", ty, 100.0, "int");
            if ui.button("Add the field").clicked() {
                if let (Some(offset), Some(size)) = (number(o), number(s)) {
                    action = Some(TableAction::Add {
                        offset,
                        size,
                        name: n.trim().into(),
                        ty: ty.trim().into(),
                    });
                }
            }
        });
        if let Some((Some(at), why)) = &table.refusal {
            if !table.rows.iter().any(|r| r.key() == *at) {
                ui.add(
                    egui::Label::new(RichText::new(format!("× {at}: {why}")).color(t.red)).wrap(),
                );
            }
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("size").color(t.soft));
            boxed(
                ui,
                "structure size",
                &mut draft.size,
                60.0,
                &format!("{:#x}", table.size),
            );
            if ui.button("Set the size").clicked() {
                if let Some(size) = number(&draft.size) {
                    action = Some(TableAction::Size(size));
                }
            }
        });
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
}
