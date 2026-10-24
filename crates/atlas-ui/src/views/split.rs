//! ATL-45, the split panel, a window since ATL-49 (the token menu's Split… opens it): a local's
//! definitions with their uses (a register's), or a stack slot's ranges with their address spans
//! and inferred types, all read from the instructions; the person names each (several may share a
//! name: one variable), and Apply writes the split in one edit, one undo step.

use std::collections::BTreeMap;

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, Command, Edit, FormFor, LocalId, Part, Refusal, Revision, SplitPanel, SplitPart, Storage,
};

use crate::components::SourceChoice;
use crate::theme::Tokens;
use crate::LineAt;

/// One row of the panel the person names: a definition's key (several definitions decomp joins
/// share one), or a range of the slot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Row {
    Key(String),
    Range(u64, u64),
}

/// The split panel of one local: what is typed in it, and the revision it is made against.
pub struct SplitView {
    pub local: LocalId,
    names: BTreeMap<Row, String>,
    types: BTreeMap<Row, String>,
    /// The revision whose answer filled the fields.
    filled: Option<Revision>,
    source: Option<SourceChoice>,
    pub refusal: Option<Refusal>,
    /// The token 'Split here' was asked on: its row is marked.
    pub here: Option<(usize, usize)>,
    trial: super::customize::PendingTrial,
}

/// A group of the panel as drawn: its title, a tag, what it is, its fields, and the row it names.
struct SplitRow {
    title: String,
    tag: Option<&'static str>,
    text: String,
    name: String,
    ty: String,
    name_key: String,
    type_key: String,
    name_label: String,
    type_label: String,
    here: bool,
    row: Row,
}

/// What the panel did this frame.
pub enum Done {
    None,
    Closed,
    Applied(String),
}

fn words(s: &Storage) -> String {
    s.words()
}

impl SplitView {
    pub fn new(local: LocalId) -> SplitView {
        SplitView {
            local,
            names: BTreeMap::new(),
            types: BTreeMap::new(),
            filled: None,
            source: None,
            refusal: None,
            here: None,
            trial: Default::default(),
        }
    }

    /// The fields filled from `p`, answered at `at`, where they were not from that answer yet: a
    /// person's names and types, a range's inferred type.
    fn fill(&mut self, p: &SplitPanel, at: Revision) {
        if self.filled == Some(at) {
            return;
        }
        self.filled = Some(at);
        self.names.clear();
        self.types.clear();
        for d in &p.definitions {
            let Some(k) = &d.key else { continue };
            let row = Row::Key(words(k));
            if let Some(n) = &d.name {
                self.names.insert(row.clone(), n.clone());
            }
            if let Some(ty) = &d.ty {
                self.types.insert(row, ty.clone());
            }
        }
        for r in &p.ranges {
            let row = Row::Range(r.from, r.to);
            if let Some(n) = &r.name {
                self.names.insert(row.clone(), n.clone());
            }
            let ty =
                r.ty.clone()
                    .or_else(|| r.inferred.as_ref().map(|(t, _)| t.clone()));
            if let Some(ty) = ty {
                self.types.insert(row, ty);
            }
        }
        let of = FormFor::Local {
            local: self.local.clone(),
            part: Part::Name,
        };
        match &mut self.source {
            Some(s) => s.about(of, p.source.clone()),
            None => self.source = Some(SourceChoice::new(of, p.source.clone())),
        }
    }

    /// The split panel (board `Split`, ATL-55.7), opened by the token menu's Split…: the local's
    /// answer at `rev`, each value or stretch of stack a group with its name and type, the
    /// source, Apply the split. Esc and Cancel close it.
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Tokens,
        atlas: &mut dyn Atlas,
        rev: Revision,
        line: Option<&LineAt>,
        changes: Option<&str>,
    ) -> Done {
        use crate::blocks::{EditPanel, PanelAction, PanelPart, SourceRow};
        let (answer, at) = crate::cache::answered(rev, || atlas.split_panel(rev, &self.local));
        let p = match answer {
            Ok(p) => p,
            Err(Refusal::Loading) => {
                ui.label(
                    RichText::new("Loading…")
                        .font(t.font(t.text.body))
                        .color(t.colour.muted),
                );
                return Done::None;
            }
            Err(r) => {
                crate::blocks::Refused::new(&crate::words::refusal(&r))
                    .precise(&crate::words::refusal_precise(&r))
                    .show(ui);
                if ui
                    .add(crate::atoms::Button::new(
                        "Close",
                        crate::atoms::ButtonKind::Secondary,
                    ))
                    .clicked()
                {
                    return Done::Closed;
                }
                return Done::None;
            }
        };
        self.fill(&p, at);
        super::customize::trial_refusal(ui, self.tried(atlas));
        // ATL-55.14: the source panel in the panel's place while it is open.
        if let Some(s) = &mut self.source {
            let ask = crate::components::Ask::default();
            if s.panel_ui(ui, &*atlas, &ask, self.refusal.as_ref(), line)
                .drawn()
            {
                return Done::None;
            }
        }
        let title = format!("Split {}", p.variable);
        let rows = self.rows(&p);
        let mut parts: Vec<PanelPart<'_>> = Vec::new();
        for r in &rows {
            parts.push(PanelPart::Group {
                title: &r.title,
                tag: r.tag,
                text: &r.text,
                fields: vec![
                    crate::blocks::PanelField::new(&r.name_key, "name", &r.name)
                        .accessible(&r.name_label),
                    crate::blocks::PanelField::new(&r.type_key, "type", &r.ty)
                        .accessible(&r.type_label),
                ],
                marked: r.here,
            });
        }
        let notes = self.notes(&p);
        for n in &notes {
            parts.push(PanelPart::Text(n));
        }
        let general = self.refusal.as_ref().map(crate::words::refusal);
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let about = match &p.why {
            Some(why) => crate::words::plain(why),
            None => crate::words::plain(&p.follows),
        };
        let (kind, text, open) = self
            .source
            .as_ref()
            .map(crate::components::source_words)
            .unwrap_or((None, String::new(), true));
        let action = EditPanel::new(
            egui::Id::new(("split", &self.local)),
            &title,
            crate::theme::Destination::Reading,
        )
        .about(Some(&about))
        .parts(parts)
        .source(Some(SourceRow {
            kind,
            text: &text,
            required: true,
            open,
        }))
        .apply("Apply the split", None)
        .changed(changes)
        .show(ui);
        match action {
            Some(PanelAction::Edited(k, text)) => {
                if let Some(r) = rows.iter().find(|r| r.name_key == k) {
                    self.names.insert(r.row.clone(), text);
                } else if let Some(r) = rows.iter().find(|r| r.type_key == k) {
                    self.types.insert(r.row.clone(), text);
                }
                self.refusal = None;
                Done::None
            }
            Some(PanelAction::ChangeSource) => {
                if let Some(s) = &mut self.source {
                    s.toggle();
                }
                Done::None
            }
            Some(PanelAction::Apply) => self.apply(atlas, &p, at),
            Some(PanelAction::Cancel) => Done::Closed,
            _ => Done::None,
        }
    }

    /// The groups of the panel: each definition's key (definitions decomp joins share one), each
    /// range of the slot, with what it is and its fields.
    fn rows(&self, p: &SplitPanel) -> Vec<SplitRow> {
        let mut out = Vec::new();
        let mut keys: Vec<String> = Vec::new();
        for d in &p.definitions {
            let k = d.key.as_ref().map(words).unwrap_or_default();
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        for (n, k) in keys.iter().enumerate() {
            let defs: Vec<_> = p
                .definitions
                .iter()
                .filter(|d| d.key.as_ref().map(words).unwrap_or_default() == *k)
                .collect();
            let first = defs[0];
            if first.key.is_none() {
                continue;
            }
            let here = self
                .here
                .is_some_and(|h| defs.iter().any(|d| d.tokens.contains(&h)));
            let mut text = defs
                .iter()
                .map(|d| {
                    let uses: Vec<String> = d
                        .uses
                        .iter()
                        .map(|u| format!("{} at {:#x}", u.what, u.at))
                        .collect();
                    let mut s =
                        format!("written at {:#x} by {}", d.at, crate::words::plain(&d.what));
                    if !uses.is_empty() {
                        s.push_str(&format!(", then {}", uses.join(", ")));
                    }
                    s
                })
                .collect::<Vec<_>>()
                .join("; ");
            if defs.len() > 1 {
                text.push_str(". The decompiler joins these: one name.");
            }
            if !first.decomp {
                text.push_str(" Shown only: the decompiler keeps it in no register.");
            }
            let row = Row::Key(k.clone());
            out.push(SplitRow {
                title: format!("Value {}", n + 1),
                tag: first.inferred.as_ref().map(|_| "type proposed"),
                text,
                name: self.names.get(&row).cloned().unwrap_or_default(),
                ty: self.types.get(&row).cloned().unwrap_or_default(),
                name_key: format!("name:{k}"),
                type_key: format!("type:{k}"),
                name_label: format!("name of the definition at {:#x}", first.at),
                type_label: format!("type of the definition at {:#x}", first.at),
                here,
                row,
            });
        }
        for (n, r) in p.ranges.iter().enumerate() {
            let row = Row::Range(r.from, r.to);
            let order = ["First", "Second", "Third", "Fourth", "Fifth"];
            let title = match order.get(n) {
                Some(o) => format!("{o} use, {:#x} to {:#x}", r.from, r.to),
                None => format!("Use {}, {:#x} to {:#x}", n + 1, r.from, r.to),
            };
            let mut text = r
                .uses
                .iter()
                .map(|u| format!("{} at {:#x}", u.what, u.at))
                .collect::<Vec<_>>()
                .join(", ");
            if let Some((ty, why)) = &r.inferred {
                if !text.is_empty() {
                    text.push_str(". ");
                }
                text.push_str(&format!("{ty}: {}", crate::words::plain(why)));
            }
            if r.saved {
                text.push_str(" (approved)");
            }
            out.push(SplitRow {
                title,
                tag: r.inferred.as_ref().map(|_| "type proposed"),
                text,
                name: self.names.get(&row).cloned().unwrap_or_default(),
                ty: self.types.get(&row).cloned().unwrap_or_default(),
                name_key: format!("name:{:x}-{:x}", r.from, r.to),
                type_key: format!("type:{:x}-{:x}", r.from, r.to),
                name_label: format!("name of the range from {:#x}", r.from),
                type_label: format!("type of the range from {:#x}", r.from),
                here: false,
                row,
            });
        }
        out
    }

    /// What the panel says under its groups: lines no definition holds, calls the slot's address
    /// is passed to.
    fn notes(&self, p: &SplitPanel) -> Vec<String> {
        let mut out = Vec::new();
        if !p.unplaced.is_empty() {
            let lines: Vec<String> = p
                .unplaced
                .iter()
                .map(|(l, _)| format!("{}", l + 1))
                .collect();
            out.push(format!(
                "It is also printed on line(s) {}, which no definition the instructions give holds.",
                lines.join(", ")
            ));
        }
        if !p.taken.is_empty() {
            let taken: Vec<String> = p
                .taken
                .iter()
                .map(|u| format!("{} at {:#x}", u.what, u.at))
                .collect();
            out.push(format!(
                "Its address is passed to {}. To change the declaration too, give the variable a union type in Rename or retype.",
                taken.join(", ")
            ));
        }
        out
    }

    /// The parts the fields make: each row named, or named before and emptied (taken back).
    pub fn parts(&self, p: &SplitPanel) -> Vec<SplitPart> {
        let mut out = Vec::new();
        let ty = |row: &Row| {
            self.types
                .get(row)
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
        };
        let mut seen = Vec::new();
        for d in &p.definitions {
            let Some(k) = &d.key else { continue };
            if seen.contains(k) {
                continue;
            }
            seen.push(k.clone());
            let row = Row::Key(words(k));
            let name = self.names.get(&row).map_or("", |n| n.trim());
            if name.is_empty() && d.name.is_none() {
                continue;
            }
            out.push(SplitPart {
                storage: k.clone(),
                range: None,
                name: name.to_string(),
                ty: ty(&row),
            });
        }
        for r in &p.ranges {
            let row = Row::Range(r.from, r.to);
            let name = self.names.get(&row).map_or("", |n| n.trim());
            if name.is_empty() && r.name.is_none() {
                continue;
            }
            out.push(SplitPart {
                storage: self.local.storage.clone(),
                range: Some((r.from, r.to)),
                name: name.to_string(),
                ty: ty(&row),
            });
        }
        out
    }

    pub(crate) fn tried(
        &self,
        atlas: &dyn Atlas,
    ) -> Option<Result<Vec<atlas_api::CodeLine>, Refusal>> {
        self.filled?;
        let p = atlas.split_panel(atlas.revision(), &self.local).ok()?;
        let parts = self.parts(&p);
        if parts.is_empty() {
            return None;
        }
        let source = match super::customize::trial_source(self.source.as_ref()?) {
            Ok(source) => source,
            Err(r) => return Some(Err(r)),
        };
        Some(self.trial.read(
            atlas,
            atlas_api::TrialAsk::Edits {
                function: self.local.function.clone(),
                edit: Box::new(Edit::SplitLocal {
                    function: self.local.function.clone(),
                    parts,
                    source,
                }),
            },
        ))
    }

    fn apply(&mut self, atlas: &mut dyn Atlas, p: &SplitPanel, at: Revision) -> Done {
        let source = match self.source.as_ref().map(SourceChoice::source) {
            Some(Ok((s, _))) => s,
            Some(Err(r)) => {
                self.refusal = Some(r);
                return Done::None;
            }
            None => return Done::None,
        };
        let parts = self.parts(p);
        if parts.is_empty() {
            self.refusal = Some(Refusal::Refused {
                field: Some("name".into()),
                why: "name a definition or a range first".into(),
            });
            return Done::None;
        }
        let edit = Edit::SplitLocal {
            function: self.local.function.clone(),
            parts,
            source,
        };
        match atlas.command(Command { against: at, edit }) {
            Ok(a) => {
                self.refusal = None;
                self.filled = None;
                Done::Applied(a.message)
            }
            Err(r) => {
                self.refusal = Some(r);
                Done::None
            }
        }
    }
}
