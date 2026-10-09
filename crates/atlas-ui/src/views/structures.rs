//! ATL-42: the Structures view, which replaced the Layouts view. Two sections that are never one:
//! the **API structures** (names/, measured, in the headers: their offsets and sizes locked by the
//! measurement, the steps of each) and **this image's structures** (annotations/, a reading aid for
//! one image that reaches no header: edited whole). Each selected structure is the one field table
//! component ([`crate::components::field_table`]) with its kind's rules, its head saying which kind
//! it is and where it is saved. Every change is one of atlas-api's commands, one undo step.

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, Edit, FunctionId, ImageStructure, Layout, Part, Refusal, Source, StructureAt,
    StructureChange, TypeSizeAt,
};

use super::layouts::{self, columns, image_of, library, list_head, send, LayoutsView};
use super::step_panel;
use crate::blocks::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
use crate::components::{
    field_table, AccessWords, FieldTable, TableAction, TableDraft, TableKind, TableRow, TypeSize,
};
use crate::theme::Theme;
use crate::{Selection, StructureKind};

/// The queue's scope question (board `Structures`), and the group of this image's structures,
/// which move to Module state in stage 7.
pub const SCOPE: &str = "Show the structures of";
pub const IMAGE_SECTION: &str = "This image's structures";
/// What the queue says under its groups (board `Structures`).
pub const FOOTER: &str = "The structures of the groups above go into a header. This image's \
                          structures only help you read it: they reach no header.";

#[derive(Default)]
pub struct StructuresView {
    pub api: LayoutsView,
    api_table: TableDraft,
    image: TableDraft,
    /// The last edit of an image's structure refused: the field it is about, and why.
    refused: Option<(Option<String>, String)>,
    /// The last edit of an API structure's field table refused.
    api_refused: Option<(Option<String>, String)>,
}

/// The function an image's structures are asked by: the one selected where it is of `library`,
/// else any of it.
fn image_function(atlas: &dyn Atlas, sel: &Selection, library: &str) -> Option<FunctionId> {
    sel.function
        .clone()
        .filter(|f| f.library == library)
        .or_else(|| image_of(atlas, library))
}

impl StructuresView {
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        status: &mut Option<String>,
        cols: &crate::blocks::Columns,
    ) {
        let Some(library) = library(atlas, sel) else {
            ui.label(RichText::new("no library").color(t.dim));
            return;
        };
        let rev = atlas.revision();
        let layouts = atlas.layouts(rev, &library);
        let image = image_function(atlas, sel, &library);
        let structures = image.as_ref().map(|f| atlas.image_structures(rev, f));
        // A structure asked by its name (a type card's Edit structure): its layout key, and the
        // image's structure decomp is told as `<name>_t` by its own name.
        if let (Some(want), Ok(l)) = (sel.layout.clone(), &layouts) {
            if !l.rows.iter().any(|r| r.key == want) {
                if let Some(r) = l.rows.iter().find(|r| r.name.as_deref() == Some(&want)) {
                    sel.layout = Some(r.key.clone());
                }
            }
        }
        if let (Some(want), Some(Ok(l))) = (sel.image_structure.clone(), &structures) {
            let mut name = want.as_str();
            while !l.structures.iter().any(|s| s.name == name) {
                match name.strip_suffix("_t") {
                    Some(n) => name = n,
                    None => break,
                }
            }
            if name != want && l.structures.iter().any(|s| s.name == name) {
                sel.image_structure = Some(name.to_string());
            }
        }
        if sel.layout.is_none() && sel.image_structure.is_none() {
            sel.layout = layouts
                .as_ref()
                .ok()
                .and_then(|l| l.rows.first())
                .map(|r| r.key.clone());
        }
        let kind = sel.structures;
        let key = sel.layout.clone();
        let chosen_image = sel.image_structure.clone();
        let (layout, steps) = match (kind, &key) {
            (StructureKind::Api, Some(k)) => {
                (Some(atlas.layout(rev, k)), Some(atlas.layout_steps(rev, k)))
            }
            _ => (None, None),
        };
        let table = match (kind, &image, &chosen_image) {
            (StructureKind::Image, Some(f), Some(name)) => Some(atlas.image_structure(
                rev,
                &StructureAt {
                    function: f.clone(),
                    name: name.clone(),
                },
            )),
            _ => None,
        };
        let mut pick: Option<(StructureKind, String)> = None;
        let mut done: Option<TableAction> = None;
        let mut shaped = None;
        let shape_refused = self.api.shape_refused.clone();
        let (api_table, image_table) = (&mut self.api_table, &mut self.image);
        let (api_refused, refused) = (self.api_refused.clone(), self.refused.clone());
        let mut list = |ui: &mut Ui| {
            pick = pick.take().or(lists(
                ui,
                t,
                &layouts,
                &structures,
                (kind, key.as_deref(), chosen_image.as_deref()),
            ));
        };
        match kind {
            StructureKind::Api => columns(
                ui,
                "structures",
                cols,
                &mut list,
                |ui| {
                    self_api_steps(
                        ui,
                        t,
                        atlas,
                        &mut self.api,
                        &steps,
                        &layout,
                        &key,
                        sel,
                        status,
                    )
                },
                |ui| match &layout {
                    None => {
                        ui.label(RichText::new("select a structure").color(t.dim));
                    }
                    Some(Err(r)) => {
                        ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                    }
                    Some(Ok(l)) => {
                        done = layouts::middle(ui, t, l, api_table, api_refused.as_ref());
                        shaped = layouts::shape(ui, t, l, shape_refused.as_deref());
                    }
                },
            ),
            // An image's structure has no steps: its table, and its instances under it.
            StructureKind::Image => {
                // A field's size follows its type (ATL-44): the size the check holds it to, asked
                // of the image; none for no type, or a type it cannot size.
                let atlas_ro: &dyn Atlas = atlas;
                let size_of = |spelling: &str| -> TypeSize {
                    let Some(f) = &image else {
                        return TypeSize::Unknown;
                    };
                    let at = TypeSizeAt {
                        function: f.clone(),
                        spelling: spelling.trim().to_string(),
                    };
                    match atlas_ro.field_type_size(rev, &at) {
                        Ok(Some(n)) => TypeSize::Known(n),
                        Err(Refusal::Loading) => TypeSize::Pending,
                        Ok(None) | Err(_) => TypeSize::Unknown,
                    }
                };
                layouts::columns_two(ui, "structures", cols, &mut list, |ui| match &table {
                    None => {
                        ui.label(RichText::new("select a structure").color(t.dim));
                    }
                    Some(Err(r)) => {
                        ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                    }
                    Some(Ok(s)) => {
                        done = field_table(
                            ui,
                            t,
                            &image_view(s, refused.clone()),
                            image_table,
                            &size_of,
                        );
                        ui.add_space(10.0);
                        instances(ui, t, &table);
                    }
                })
            }
        }
        if let Some(e) = shaped {
            match send(atlas, e) {
                Ok(_) => self.api.shape_refused = None,
                Err(r) => self.api.shape_refused = Some(crate::words::refusal(&r)),
            }
        }
        if let Some(action) = done {
            match kind {
                StructureKind::Api => {
                    if let (Some(Ok(l)), Some(Ok(steps))) = (&layout, &steps) {
                        let source = steps.sources.first().map(|s| s.pick.clone());
                        let edit = api_edit(l, &action, source);
                        self.api_refused = self.apply(atlas, edit, status, true);
                    }
                }
                StructureKind::Image => {
                    if let Some(Ok(s)) = &table {
                        let edit = image_edit(s, &action);
                        self.refused = self.apply(atlas, edit, status, false);
                    }
                }
            }
        }
        if let Some((k, name)) = pick {
            sel.structures = k;
            match k {
                StructureKind::Api => {
                    sel.layout = Some(name);
                    self.api.steps = Default::default();
                    self.api.draft = Default::default();
                    self.api.shape_refused = None;
                }
                StructureKind::Image => sel.image_structure = Some(name),
            }
            self.refused = None;
            self.api_refused = None;
        }
    }

    /// `edit` sent: the status says what it did, the table's draft settles; or the refusal, with
    /// the field it is about.
    fn apply(
        &mut self,
        atlas: &mut dyn Atlas,
        edit: Result<Edit, (Option<String>, String)>,
        status: &mut Option<String>,
        api: bool,
    ) -> Option<(Option<String>, String)> {
        let edit = match edit {
            Ok(e) => e,
            Err(why) => return Some(why),
        };
        let _ = status;
        match send(atlas, edit) {
            Ok(_) => {
                if api {
                    self.api_table.settled();
                } else {
                    self.image.settled();
                }
                None
            }
            Err(Refusal::Refused { field, why }) => Some((field, why)),
            Err(r) => Some((None, crate::words::refusal(&r))),
        }
    }
}

/// The queue (ATL-55.6, board `Structures`): the API structures in the queue's groups, then this
/// image's structures, for reading only. The structure clicked, with its kind.
fn lists(
    ui: &mut Ui,
    t: &Theme,
    layouts: &Result<atlas_api::Layouts, Refusal>,
    structures: &Option<Result<atlas_api::ImageStructures, Refusal>>,
    (kind, key, chosen): (StructureKind, Option<&str>, Option<&str>),
) -> Option<(StructureKind, String)> {
    let mut groups = Vec::new();
    let mut library = String::new();
    match layouts {
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
        }
        Ok(l) => {
            library = l.library.clone();
            groups.extend(api_groups(
                l,
                (kind == StructureKind::Api).then_some(key).flatten(),
            ));
        }
    }
    match structures {
        Some(Ok(l)) => groups.push(QueueGroup {
            key: "image".into(),
            title: IMAGE_SECTION.into(),
            count: l.structures.len(),
            note: if l.structures.is_empty() {
                "None yet: Name… on a global lays one over its data.".into()
            } else {
                "For reading only: they reach no header.".into()
            },
            tone: RowTone::Plain,
            rows: l
                .structures
                .iter()
                .map(|s| QueueRow {
                    key: format!("image:{}", s.name),
                    title: s.name.clone(),
                    side: None,
                    note: format!(
                        "{} bytes · {} fields · {} instances",
                        s.size, s.fields, s.instances
                    ),
                    tag: None,
                    selected: kind == StructureKind::Image && chosen == Some(s.name.as_str()),
                    hover: Some(l.path.clone()),
                })
                .collect(),
            folded: false,
            apart: true,
        }),
        Some(Err(r)) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
        }
        None => {}
    }
    let scope = QueueScope {
        label: SCOPE.into(),
        choices: vec![super::functions::library_choice(&library)],
        chosen: 0,
        menus: vec![Vec::new()],
        menu_first: vec![false],
        note: format!("Every structure an exported function of {library} takes or returns."),
        note_hover: layouts
            .as_ref()
            .ok()
            .map(|l| crate::words::plain(&l.progress)),
    };
    let action = Queue::new("structures", &groups)
        .scope(Some(&scope))
        .show(ui);
    ui.add(egui::Label::new(RichText::new(FOOTER).size(t.small).color(t.muted)).wrap());
    match action {
        Some(QueueAction::Open(k)) => match k.split_once(':') {
            Some(("image", name)) => Some((StructureKind::Image, name.to_string())),
            Some(("api", key)) => Some((StructureKind::Api, key.to_string())),
            _ => None,
        },
        _ => None,
    }
}

/// The API structures in the queue's groups (board `Structures`): conflicts where there are any,
/// your move, later, ready. What is left of each is not in atlas-api's list yet (ATL-55.6 gap).
pub fn api_groups(l: &atlas_api::Layouts, selected: Option<&str>) -> Vec<QueueGroup> {
    let notes = [
        ("Conflicts", "A name of yours disagrees with a measurement."),
        ("Your move", "Only a decision of yours is missing."),
        (
            "Later",
            "No access measured yet, so there is nothing to lay out.",
        ),
        ("Ready", "In the header, signed off by you."),
    ];
    crate::words::QUEUE_GROUPS
        .iter()
        .filter_map(|(title, ids, _)| {
            let note = notes.iter().find(|(n, _)| n == title)?.1;
            let rows: Vec<QueueRow> = l
                .rows
                .iter()
                .filter(|r| {
                    if *title == "Conflicts" {
                        r.contradiction
                    } else {
                        !r.contradiction && ids.contains(&r.group.as_str())
                    }
                })
                .map(|r| QueueRow {
                    key: format!("api:{}", r.key),
                    title: r.name.clone().unwrap_or_else(|| {
                        crate::words::layout_row(&r.key).unwrap_or_else(|| r.key.clone())
                    }),
                    side: None,
                    note: if r.contradiction {
                        "conflicts with what is measured".into()
                    } else {
                        String::new()
                    },
                    tag: r.name.is_none().then(|| "no name yet".to_string()),
                    selected: selected == Some(r.key.as_str()),
                    hover: Some(r.key.clone()),
                })
                .collect();
            let (tone, folded, always) = match *title {
                "Conflicts" => (RowTone::Conflict, false, false),
                "Your move" => (RowTone::Move, false, true),
                "Ready" => (RowTone::Ready, true, true),
                _ => (RowTone::Plain, true, true),
            };
            if rows.is_empty() && !always {
                return None;
            }
            let apart = folded;
            let folded = folded && !rows.iter().any(|r| r.selected);
            Some(QueueGroup {
                key: ids.join("+"),
                title: title.to_string(),
                count: rows.len(),
                note: note.into(),
                tone,
                rows,
                folded,
                apart,
            })
        })
        .collect()
}

/// The steps of the API structure shown, with the step's Fill in and its Evidence.
#[allow(clippy::too_many_arguments)]
fn self_api_steps(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    view: &mut LayoutsView,
    steps: &Option<Result<atlas_api::StepList, Refusal>>,
    layout: &Option<Result<Layout, Refusal>>,
    key: &Option<String>,
    sel: &Selection,
    status: &mut Option<String>,
) {
    match steps {
        None => {
            ui.label(RichText::new("select a structure").color(t.dim));
        }
        Some(Err(r)) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
        }
        Some(Ok(list)) => {
            if view.steps.list(ui, t, list) {
                view.draft = Default::default();
            }
            ui.separator();
            if let Some(i) = view.steps.shown(list) {
                let step = &list.steps[i];
                // The draft is seeded from the layout: not while it is Loading (ATL-19).
                let waiting = layout.as_ref().is_some_and(crate::cache::loading);
                if waiting {
                    ui.label(RichText::new(Refusal::Loading.to_string()).color(t.dim));
                } else if view.steps.tabs(ui, t, step) {
                    let layout = layout.as_ref().and_then(|l| l.as_ref().ok());
                    if let Some(k) = key {
                        let line = sel.line.clone();
                        view.fill(
                            ui,
                            t,
                            atlas,
                            (k, i),
                            step,
                            list,
                            layout,
                            status,
                            line.as_ref(),
                        );
                    }
                } else {
                    step_panel::evidence(ui, t, step);
                }
            }
        }
    }
}

/// The instances of the image's structure shown, and what the check says of it.
fn instances(ui: &mut Ui, t: &Theme, table: &Option<Result<ImageStructure, Refusal>>) {
    let Some(Ok(s)) = table else {
        ui.label(RichText::new("select a structure").color(t.dim));
        return;
    };
    list_head(
        ui,
        t,
        "instances",
        "globals of this structure, each its own name",
    );
    if s.instances.is_empty() {
        ui.label(RichText::new("none: a local's type, held to no access").color(t.dim));
    }
    for i in &s.instances {
        let count = if i.count > 1 {
            format!(" · an array of {}", i.count)
        } else {
            String::new()
        };
        ui.label(
            RichText::new(format!("{} at {:#x}{count}", i.name, i.at))
                .monospace()
                .color(t.fg),
        );
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(
            "A field is the structure's: every instance has it, and decomp is told the \
             structure once, so the C of every instance follows.",
        )
        .size(t.small)
        .color(t.faint),
    );
}

/// An image's structure as the field table shows it: every part a person's.
pub fn image_view(s: &ImageStructure, refusal: Option<(Option<String>, String)>) -> FieldTable {
    let faults_of = |key: Option<&str>| -> Vec<String> {
        s.faults
            .iter()
            .filter(|f| f.field.as_deref() == key)
            .map(|f| format!("{}: {}", f.code, f.message))
            .collect()
    };
    FieldTable {
        kind: TableKind::Image,
        name: s.at.name.clone(),
        size: s.size,
        saved: s.path.clone(),
        rows: s
            .rows
            .iter()
            .map(|r| TableRow {
                offset: r.offset,
                size: r.size,
                name: r.name.clone(),
                ty: r.ty.clone(),
                locked: false,
                sourced: r.sourced,
                cited: Vec::new(),
                faults: faults_of(Some(&r.key())),
                accesses: r.accesses.iter().map(access_words).collect(),
                proposals: r
                    .proposals
                    .iter()
                    .map(|p| {
                        let ty = p.ty.as_ref().map_or(String::new(), |t| format!(": {t}"));
                        (format!("Take {}{ty}", p.name), p.fact.clone())
                    })
                    .collect(),
                splits: Vec::new(),
                merges: true,
            })
            .collect(),
        faults: faults_of(None),
        refusal,
    }
}

/// A measured access in three parts: who made it, what it is (`4-byte read`, `takes its
/// address`), where (`+0x8 · at 0x4000 · through the_cache`).
pub fn access_words(a: &atlas_api::FieldAccess) -> AccessWords {
    let what = match (a.width, a.access.as_str()) {
        (_, "address") => "takes its address".to_string(),
        (Some(w), kind) => format!("{w}-byte {kind}"),
        (None, kind) => kind.to_string(),
    };
    AccessWords {
        who: a.function.clone(),
        what,
        at: format!("+{:#x} · at {:#x} · through {}", a.offset, a.at, a.instance),
    }
}

/// What a person did on an image's table, as the one edit that makes it.
pub fn image_edit(
    s: &ImageStructure,
    action: &TableAction,
) -> Result<Edit, (Option<String>, String)> {
    let ty = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
    let change = match action.clone() {
        TableAction::Field {
            offset,
            size,
            name,
            ty: typed,
        }
        | TableAction::Add {
            offset,
            size,
            name,
            ty: typed,
        } => StructureChange::Field {
            offset,
            size,
            name,
            ty: ty(&typed),
            source: s.reading(offset, size),
        },
        TableAction::Split { offset, at } => StructureChange::Split {
            offset,
            at,
            name: format!("field_{at:#x}"),
            source: s.reading(at, 1),
        },
        TableAction::Merge { offset } => StructureChange::Merge { offset },
        TableAction::Remove { offset } => StructureChange::Remove { offset },
        TableAction::Size(size) => StructureChange::Size { size },
        TableAction::Take { offset, index } => {
            return s
                .rows
                .iter()
                .find(|r| r.offset == offset)
                .and_then(|r| r.proposals.get(index))
                .map(|p| p.edit.clone())
                .ok_or((Some(format!("+{offset:#x}")), "no such proposal".into()));
        }
    };
    Ok(Edit::Restructure {
        function: s.at.function.clone(),
        structure: s.at.name.clone(),
        change,
    })
}

/// What a person did on an API structure's table, as the one edit that makes it: a field's name
/// or type with the step list's first source, a merge or a removal. Its offsets are measured: an
/// API structure takes no field at an offset typed, and no size.
pub fn api_edit(
    l: &Layout,
    action: &TableAction,
    source: Option<Source>,
) -> Result<Edit, (Option<String>, String)> {
    let at = |offset: u64| Some(format!("+{offset:#x}"));
    let field = |offset: u64| {
        l.fields
            .iter()
            .find(|f| f.offset == offset)
            .ok_or((at(offset), "no field there".to_string()))
    };
    let sourced = |offset: u64| {
        source
            .clone()
            .ok_or((at(offset), "no source is offered for it".to_string()))
    };
    Ok(match action.clone() {
        TableAction::Field {
            offset, name, ty, ..
        } => {
            let f = field(offset)?;
            let source = sourced(offset)?;
            if name != f.name {
                Edit::Field {
                    layout: l.key.clone(),
                    index: f.index,
                    part: Part::Name,
                    text: name,
                    source,
                }
            } else {
                Edit::Field {
                    layout: l.key.clone(),
                    index: f.index,
                    part: Part::Type,
                    text: ty,
                    source,
                }
            }
        }
        TableAction::Split { at: point, .. } => Edit::Split {
            layout: l.key.clone(),
            at: point,
        },
        TableAction::Merge { offset } => Edit::Merge {
            layout: l.key.clone(),
            index: field(offset)?.index,
        },
        TableAction::Remove { offset } => Edit::RemoveField {
            layout: l.key.clone(),
            index: field(offset)?.index,
        },
        TableAction::Add { offset, .. } | TableAction::Take { offset, .. } => {
            return Err((
                at(offset),
                "an API structure's offsets are measured: a field is split where an access \
                 begins"
                    .into(),
            ))
        }
        TableAction::Size(_) => {
            return Err((
                Some("size".into()),
                "an API structure's size is measured: nothing typed settles it".into(),
            ))
        }
    })
}
