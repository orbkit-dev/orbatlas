//! ATL-45, the split panel, a window since ATL-49 (the token menu's Split… opens it): a local's
//! definitions with their uses (a register's), or a stack slot's ranges with their address spans
//! and inferred types, all read from the instructions; the person names each (several may share a
//! name: one variable), and Apply writes the split in one edit, one undo step.

use std::collections::BTreeMap;

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, Command, Edit, FormFor, LocalId, Part, Refusal, Revision, SplitPanel, SplitPart, Storage,
};

use crate::components::{window, SourceChoice};
use crate::theme::Theme;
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

fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str) -> egui::Response {
    let r = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(150.0)
            .hint_text(hint)
            .id_salt(label),
    );
    let l = label.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, &l));
    r.on_hover_text(label)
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

    /// The split window (ATL-49), opened by the token menu's Split…: the local's answer at `rev`,
    /// its rows, the source, Apply. Esc, its ✕ and Apply close it.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        t: &Theme,
        atlas: &mut dyn Atlas,
        rev: Revision,
        line: Option<&LineAt>,
    ) -> Done {
        let (answer, at) = crate::cache::answered(rev, || atlas.split_panel(rev, &self.local));
        let title = match &answer {
            Ok(p) => format!("Split {}", p.variable),
            Err(_) => "Split".into(),
        };
        let about = format!("{} · for reading only", words(&self.local.storage));
        // The rows scroll within most of the screen; the source and Apply stay under them.
        let rows = (ctx.content_rect().height() * 0.6 - 160.0).max(120.0);
        let r = window(
            ctx,
            t,
            egui::Id::new("split-window"),
            &title,
            &about,
            640.0,
            |ui| {
                let p = match answer {
                    Ok(p) => p,
                    Err(Refusal::Loading) => {
                        ui.label(RichText::new("Loading…").color(t.dim));
                        return Done::None;
                    }
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(&r)).color(t.red));
                        return Done::None;
                    }
                };
                self.fill(&p, at);
                egui::ScrollArea::vertical()
                    .id_salt("split-rows")
                    .max_height(rows)
                    .show(ui, |ui| self.rows(ui, t, &p));
                if let Some(source) = &mut self.source {
                    source.ui(ui, t, atlas, self.refusal.as_ref(), line);
                }
                if let Some(r) = &self.refusal {
                    crate::blocks::Refused::new(&crate::words::refusal(r))
                        .precise(&crate::words::refusal_precise(r))
                        .note(crate::words::NOTHING_CHANGED)
                        .show(ui);
                }
                let apply =
                    egui::Button::new(RichText::new("Apply the split").color(t.bg).strong())
                        .fill(t.green);
                if ui
                    .add(apply)
                    .on_hover_text("every name and type of the window, in one edit")
                    .clicked()
                {
                    return self.apply(atlas, &p, at);
                }
                Done::None
            },
        );
        if r.should_close {
            Done::Closed
        } else {
            r.inner
        }
    }

    fn rows(&mut self, ui: &mut Ui, t: &Theme, p: &SplitPanel) {
        let small = |s: String| RichText::new(s).size(t.small).color(t.soft);
        if let Some(why) = &p.why {
            ui.label(
                RichText::new(crate::words::plain(why))
                    .size(t.small)
                    .color(t.amber),
            );
        }
        ui.add(egui::Label::new(small(crate::words::plain(&p.follows))).wrap());
        // Definitions, grouped by their key: decomp joins those of one key.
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
            let here = self
                .here
                .is_some_and(|h| defs.iter().any(|d| d.tokens.contains(&h)));
            let frame = egui::Frame::new()
                .inner_margin(egui::Margin::same(4))
                .stroke(if here {
                    egui::Stroke::new(1.0, t.amber)
                } else {
                    egui::Stroke::new(1.0, t.line)
                });
            frame.show(ui, |ui| {
                for d in &defs {
                    ui.label(
                        RichText::new(format!("{:#x} ← {}  ({})", d.at, d.what, d.register))
                            .color(t.fg),
                    );
                    for u in &d.uses {
                        ui.label(small(format!("    → {:#x} {}", u.at, u.what)));
                    }
                }
                let first = defs[0];
                let how = if first.decomp {
                    "decomp splits it"
                } else {
                    "display only: decomp keeps it in no register"
                };
                let mut info = format!("definition {} · {how}", n + 1);
                if defs.len() > 1 {
                    info.push_str(" · decomp joins these at a merge point: one name");
                }
                if let Some((ty, why)) = &first.inferred {
                    info.push_str(&format!(" · inferred {ty} ({why})"));
                }
                ui.label(small(info));
                if first.key.is_none() {
                    return;
                }
                let row = Row::Key(k.clone());
                ui.horizontal(|ui| {
                    ui.label(RichText::new("name").color(t.muted));
                    let name = self.names.entry(row.clone()).or_default();
                    let r = field(
                        ui,
                        &format!("name of the definition at {:#x}", first.at),
                        name,
                        "a C name",
                    );
                    if here && !r.has_focus() && self.refusal.is_none() {
                        r.request_focus();
                    }
                    ui.label(RichText::new("type").color(t.muted));
                    let hint = first
                        .inferred
                        .as_ref()
                        .map_or("a C type".to_string(), |(ty, _)| ty.clone());
                    let ty = self.types.entry(row).or_default();
                    field(
                        ui,
                        &format!("type of the definition at {:#x}", first.at),
                        ty,
                        &hint,
                    );
                });
            });
        }
        if !p.unplaced.is_empty() {
            let lines: Vec<String> = p
                .unplaced
                .iter()
                .map(|(l, _)| format!("{}", l + 1))
                .collect();
            ui.label(small(format!(
                "also printed on line(s) {}, which no definition the instructions give holds",
                lines.join(", ")
            )));
        }
        if !p.taken.is_empty() {
            let taken: Vec<String> = p
                .taken
                .iter()
                .map(|u| format!("{} at {:#x}", u.what, u.at))
                .collect();
            ui.label(small(format!(
                "its address is passed to {}",
                taken.join(", ")
            )));
        }
        for r in &p.ranges {
            let frame = egui::Frame::new()
                .inner_margin(egui::Margin::same(4))
                .stroke(egui::Stroke::new(1.0, t.line));
            frame.show(ui, |ui| {
                let state = if r.saved { "approved" } else { "proposed" };
                let inferred = r
                    .inferred
                    .as_ref()
                    .map_or("no type inferred".to_string(), |(ty, why)| {
                        format!("{ty} ({why})")
                    });
                ui.label(
                    RichText::new(format!(
                        "{:#x} – {:#x} · {inferred} · {state}",
                        r.from, r.to
                    ))
                    .color(t.fg),
                );
                for u in &r.uses {
                    ui.label(small(format!("    {:#x} {}", u.at, u.what)));
                }
                let row = Row::Range(r.from, r.to);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("name").color(t.muted));
                    let name = self.names.entry(row.clone()).or_default();
                    field(
                        ui,
                        &format!("name of the range from {:#x}", r.from),
                        name,
                        "a C name",
                    );
                    ui.label(RichText::new("type").color(t.muted));
                    let ty = self.types.entry(row).or_default();
                    field(
                        ui,
                        &format!("type of the range from {:#x}", r.from),
                        ty,
                        "a C type",
                    );
                });
            });
        }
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
