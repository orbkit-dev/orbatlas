//! ATL-2.6, rebuilt by ATL-15: the constants view (ps4-abi decision-41). On the left every argument
//! callers pass constants to, one compact row each (the function, the argument, its parameter, a
//! badge with its set or its best proposal, and Bind to set… where none is bound), filtered and
//! searched, grouped by library; below them the sets, A new set… at their top. An argument selected
//! shows at once what callers pass and the FreeBSD families proposed for it, each with what it
//! covers and its gaps; a set selected shows its values, each with its origin's chip, its gaps, the
//! C as it reads with it, and its steps. A set is made and bound in one dialog ([`MakeSet`]). And an
//! argument's values row in the function view.

use egui::{RichText, Ui};

use atlas_api::{
    ArgValues, ArgumentDetails, ArgumentRow, Atlas, BindTarget, ConstantList, ConstantSet, Edit,
    Family, FamilyYield, FormFor, FunctionId, HeaderProposal, Refusal, SetKind, Source, SourceLine,
    StepKind,
};

use super::layouts::{library, send};
use super::make_set::MakeSet;
use super::step_panel::{self, StepPanel};
use crate::blocks::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
use crate::components::{chip, dialog, SourceChoice, Tone};
use crate::theme::Theme;
use crate::{LineAt, Selection};

/// What is typed in the view, kept while the set shown is the same.
#[derive(Default)]
struct Draft {
    set: Option<String>,
    own: bool,
    tree: String,
    header: String,
    prefix: String,
    value: String,
    name: String,
    ty: String,
    function: usize,
    param: String,
    returns: bool,
    /// The source a value or a binding is written with: the line offered, or the one form.
    source: Option<SourceChoice>,
    /// The line selected in the code view, as the view was last drawn.
    line: Option<LineAt>,
    family: Option<Result<FamilyYield, String>>,
    headers: Option<Result<Vec<HeaderProposal>, String>>,
    refusal: Option<String>,
}

/// Which arguments the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    /// No set bound.
    NoSet,
    /// No set bound, and something proposed.
    Proposed,
}

/// The dialog asked for an argument whose details have not answered yet: opened once they have.
#[derive(Clone)]
struct Opening {
    argument: (FunctionId, usize),
    family: Option<Family>,
    existing: Option<String>,
}

#[derive(Default)]
pub struct ConstantsView {
    steps: StepPanel,
    draft: Draft,
    /// The argument selected, where one is rather than a set.
    pub argument: Option<(FunctionId, usize)>,
    /// Whether anything was selected yet: the first argument is, when the view first draws.
    chosen: bool,
    pub filter: Filter,
    search: String,
    /// The dialog that makes a set; public for a test's control (ATL-21).
    pub dialog: MakeSet,
    opening: Option<Opening>,
    removing: bool,
    /// Why the dialog asked for an argument did not open, beside that argument's button.
    open_refused: Option<OpenRefused>,
}

/// An argument whose dialog did not open, and why.
type OpenRefused = ((FunctionId, usize), String);

/// The buttons that make a family of names, and that apply one to an argument (section 3: a set
/// of constants is a family of names; a binding, where its names apply).
pub const NEW_FAMILY: &str = "A new family of names…";
pub const APPLY_FAMILY: &str = "Apply a family of names…";
/// The button that makes a family for one argument, its dialog filled from it.
pub const FAMILY_FOR_IT: &str = "A family of names for it…";

/// Whether `row` passes the filter and the search (its function, parameter, type, set or
/// proposal, ignoring case).
fn shown(row: &ArgumentRow, filter: Filter, search: &str) -> bool {
    let pass = match filter {
        Filter::All => true,
        Filter::NoSet => row.set.is_none(),
        Filter::Proposed => row.set.is_none() && row.proposal.is_some(),
    };
    let needle = search.trim().to_lowercase();
    let found = needle.is_empty()
        || [
            Some(&row.function),
            row.param.as_ref(),
            row.ty.as_ref(),
            row.set.as_ref(),
            row.proposal.as_ref(),
        ]
        .into_iter()
        .flatten()
        .any(|w| w.to_lowercase().contains(&needle));
    pass && found
}

/// An argument's label in the list and its details: `clock_gettime · argument 1`.
fn label(row: &ArgumentRow) -> String {
    format!(
        "{} · {}",
        row.function,
        crate::words::argument(row.argument.1)
    )
}

/// What the list and the details do, picked while they draw.
enum Pick {
    Set(String),
    Argument((FunctionId, usize)),
    /// The dialog for an argument: a family asked for, or a set that exists to bind.
    Dialog(Opening),
    NewSet,
}

impl ConstantsView {
    /// Show the argument `argument` (ATL-55.7: a number's Open this argument in Constants).
    pub fn open_argument(&mut self, argument: (FunctionId, usize)) {
        self.argument = Some(argument);
        self.chosen = true;
    }

    /// Show `set`: from a link elsewhere (an argument's values row).
    pub fn open(&mut self, sel: &mut Selection, set: &str) {
        sel.set = Some(set.into());
        self.argument = None;
        self.chosen = true;
        self.steps = StepPanel::default();
        self.draft = Draft::default();
    }

    /// The dialog that removes the set shown, and its bindings.
    #[allow(clippy::too_many_arguments)]
    fn remove_dialog(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        library: &str,
        set: Option<&Result<ConstantSet, Refusal>>,
        _status: &mut Option<String>,
    ) {
        if let Some(Ok(s)) = set {
            let r = dialog(
                ui.ctx(),
                t,
                egui::Id::new("remove-set"),
                "Remove the family of names",
                &s.name,
                360.0,
                |ui| {
                    ui.label(format!(
                        "Remove {} and every place its names apply to?",
                        s.name
                    ));
                    ui.horizontal(|ui| {
                        let yes = ui.button("Remove").clicked();
                        let no = ui.button("Cancel").clicked();
                        (yes, no)
                    })
                    .inner
                },
            );
            let (yes, no) = r.inner;
            if yes {
                let e = Edit::ConstantRemove {
                    library: library.to_string(),
                    set: s.name.clone(),
                };
                match send(atlas, e) {
                    Ok(_) => sel.set = None,
                    Err(r) => self.draft.refusal = Some(crate::words::refusal(&r)),
                }
            }
            if yes || no || r.should_close {
                self.removing = false;
            }
        } else {
            self.removing = false;
        }
    }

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
        let list = atlas.constants(rev, &library);
        // The argument selected must be of the library shown.
        if self
            .argument
            .as_ref()
            .is_some_and(|(f, _)| f.library != library)
        {
            self.argument = None;
            self.chosen = false;
        }
        if !self.chosen {
            if let Ok(l) = &list {
                self.chosen = true;
                if sel.set.is_none() {
                    self.argument = l.arguments.first().map(|r| r.argument.clone());
                }
                if self.argument.is_none() && sel.set.is_none() {
                    sel.set = l
                        .groups
                        .iter()
                        .filter(|g| g.id != "proposed")
                        .flat_map(|g| &g.rows)
                        .next()
                        .map(|r| r.name.clone());
                }
            }
        }
        let set = sel
            .set
            .clone()
            .filter(|_| self.argument.is_none())
            .map(|s| atlas.constant_set(rev, &library, &s));
        let details = self
            .argument
            .clone()
            .map(|a| atlas.constant_argument(rev, &a));
        // The draft is made for a set once its answer is in, not while it is Loading (ATL-19).
        if self.draft.set != sel.set && !set.as_ref().is_some_and(crate::cache::loading) {
            self.draft = Draft {
                set: sel.set.clone(),
                ..Draft::default()
            };
            if let Some(Ok(s)) = &set {
                if let Some(f) = &s.from {
                    self.draft.tree.clone_from(&f.tree);
                    self.draft.header.clone_from(&f.header);
                    self.draft.prefix.clone_from(&f.prefix);
                } else {
                    self.draft.tree = "11".into();
                }
            }
        }
        let (mut pick, mut pick_steps, mut pick_middle): (
            Option<Pick>,
            Option<Pick>,
            Option<Pick>,
        ) = (None, None, None);
        let (filter, search, argument) = (&mut self.filter, &mut self.search, &self.argument);
        let (steps_panel, draft, removing) = (&mut self.steps, &mut self.draft, &mut self.removing);
        let open_refused = self.open_refused.as_ref();
        let shown_sel = &*sel;
        super::layouts::columns(
            ui,
            "constants",
            cols,
            |ui| {
                list_ui(
                    ui,
                    t,
                    (&library, &list, shown_sel),
                    (argument.as_ref(), open_refused),
                    (filter, search),
                    &mut pick,
                )
            },
            |ui| match (&set, &details) {
                (_, Some(d)) => argument_steps(ui, t, d, open_refused, &mut pick_steps),
                (None, None) => {
                    ui.label(RichText::new("select a family of names or an argument").color(t.dim));
                }
                (Some(Err(r)), None) => {
                    ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                }
                (Some(Ok(s)), None) => {
                    if steps_panel.list(ui, t, &s.steps) {
                        draft.refusal = None;
                    }
                    ui.separator();
                    if let Some(i) = steps_panel.shown(&s.steps) {
                        let step = &s.steps.steps[i];
                        if steps_panel.tabs(ui, t, step) {
                            draft.line = shown_sel.line.clone();
                            let jump = fill(ui, t, atlas, s, step.kind, draft, status, removing);
                            if let Some(kind) = jump {
                                steps_panel.picked =
                                    s.steps.steps.iter().position(|x| x.kind == kind);
                            }
                        } else {
                            evidence(ui, t, s, step.kind);
                        }
                    }
                }
            },
            |ui| match (&set, &details) {
                (_, Some(d)) => argument_details(ui, t, d, &mut pick_middle),
                (Some(Ok(s)), None) => middle(ui, t, s),
                (Some(Err(r)), None) => {
                    ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                }
                (None, None) => {
                    ui.label(
                        RichText::new(
                            "select a family of names, or an argument callers pass constants to",
                        )
                        .color(t.dim),
                    );
                }
            },
        );
        if self.removing {
            self.remove_dialog(ui, t, atlas, sel, &library, set.as_ref(), status);
        }
        match pick.or(pick_steps).or(pick_middle) {
            Some(Pick::Set(name)) => self.open(sel, &name),
            Some(Pick::Argument(a)) => {
                self.argument = Some(a);
                self.chosen = true;
                self.steps = StepPanel::default();
            }
            Some(Pick::Dialog(o)) => {
                self.open_refused = None;
                self.opening = Some(o);
            }
            Some(Pick::NewSet) => self.dialog.open_new(&library),
            None => {}
        }
        // The dialog asked for an argument opens once its details have answered.
        if let Some(o) = self.opening.clone() {
            match atlas.constant_argument(atlas.revision(), &o.argument) {
                Err(Refusal::Loading) => {}
                Err(r) => {
                    // ATL-55.3: beside the argument's button that asked for it, not in the
                    // status bar.
                    self.open_refused = Some((o.argument.clone(), crate::words::refusal(&r)));
                    self.opening = None;
                }
                Ok(d) => {
                    self.dialog
                        .open_for(&d, o.family.as_ref(), o.existing.as_deref());
                    self.opening = None;
                }
            }
        }
        let line = sel.line.clone();
        if let Some(made) = self.dialog.ui(ui.ctx(), t, atlas, status, line.as_ref()) {
            // A set made for no argument is shown; one made for an argument leaves it shown, bound.
            if self.argument.is_none() || !made.bound {
                self.open(sel, &made.set);
            }
        }
    }
}

/// The queue's search, its scope's question and its groups' titles (board `Constants`).
pub const SEARCH: &str = "Find an argument or a family";
pub const SCOPE: &str = "Show the arguments of";
pub const FAMILIES: &str = "Families of names";

/// The queue (ATL-55.6, board `Constants`): the arguments callers pass numbers to, your move
/// where no family's names apply to it, ready where one does; then the families of names, A new
/// family at their foot.
fn list_ui(
    ui: &mut Ui,
    t: &Theme,
    (library, list, sel): (&str, &Result<ConstantList, Refusal>, &Selection),
    (argument, refused): (Option<&(FunctionId, usize)>, Option<&OpenRefused>),
    (filter, search): (&mut Filter, &mut String),
    pick: &mut Option<Pick>,
) {
    let l = match list {
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
            return;
        }
        Ok(l) => l,
    };
    let key_of = |a: &(FunctionId, usize)| format!("arg:{}/{}/{}", a.0.library, a.0.function, a.1);
    let rows: Vec<&ArgumentRow> = l
        .arguments
        .iter()
        .filter(|r| shown(r, *filter, search))
        .collect();
    let arg_row = |r: &&ArgumentRow| {
        let param = [r.ty.as_deref(), r.param.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let note = match (&r.set, &r.proposal) {
            (Some(s), _) => format!("names come from {s}"),
            (None, Some(p)) => format!("names could come from {p} · {} values passed", r.passed),
            (None, None) => format!("no family yet · {} values passed", r.passed),
        };
        QueueRow {
            key: key_of(&r.argument),
            title: label(r),
            side: None,
            note,
            tag: None,
            selected: argument == Some(&r.argument),
            hover: (!param.is_empty()).then_some(param),
        }
    };
    let moves: Vec<QueueRow> = rows
        .iter()
        .filter(|r| r.set.is_none())
        .map(arg_row)
        .collect();
    let ready: Vec<QueueRow> = rows
        .iter()
        .filter(|r| r.set.is_some())
        .map(arg_row)
        .collect();
    let needle = search.trim().to_lowercase();
    let families: Vec<QueueRow> = l
        .groups
        .iter()
        .filter(|g| g.id != "proposed")
        .flat_map(|g| g.rows.iter().map(move |r| (g, r)))
        .filter(|(_, r)| needle.is_empty() || r.name.to_lowercase().contains(&needle))
        .map(|(g, r)| QueueRow {
            key: format!("set:{}", r.name),
            title: r.name.clone(),
            side: None,
            note: format!(
                "{} · {}",
                crate::words::plain(&r.badge),
                crate::words::constant_group(&g.id, &g.label)
            ),
            tag: None,
            selected: argument.is_none() && sel.set.as_deref() == Some(r.name.as_str()),
            hover: Some(crate::words::plain(&r.sub)),
        })
        .collect();
    let group =
        |title: &str, note: &str, tone: RowTone, rows: Vec<QueueRow>, apart: bool| QueueGroup {
            key: title.to_lowercase(),
            title: title.into(),
            count: rows.len(),
            note: note.into(),
            tone,
            rows,
            folded: false,
            apart,
        };
    let groups = vec![
        group(
            "Your move",
            "Numbers in the code that could read as names.",
            RowTone::Move,
            moves,
            false,
        ),
        group(
            "Ready",
            "A family's names apply to it.",
            RowTone::Ready,
            ready,
            true,
        ),
        group(
            FAMILIES,
            "What the arguments above draw their names from. Open one to see or add values.",
            RowTone::Plain,
            families,
            false,
        ),
    ];
    let scope = QueueScope {
        label: SCOPE.into(),
        choices: vec![super::functions::library_choice(library)],
        chosen: 0,
        menus: vec![Vec::new()],
        menu_first: vec![false],
        note: "Arguments and fields whose callers pass plain numbers.".into(),
        note_hover: None,
    };
    let typed = search.clone();
    match Queue::new("constants", &groups)
        .scope(Some(&scope))
        .search(SEARCH, &typed)
        .show(ui)
    {
        Some(QueueAction::Open(k)) => {
            if let Some(name) = k.strip_prefix("set:") {
                *pick = Some(Pick::Set(name.to_string()));
            } else if let Some(r) = l.arguments.iter().find(|r| key_of(&r.argument) == k) {
                *pick = Some(Pick::Argument(r.argument.clone()));
            }
        }
        Some(QueueAction::Search(text)) => *search = text,
        _ => {}
    }
    // The argument worked on, unbound: its dialog, and why it did not open under it (ATL-55.3).
    if let Some(r) = argument
        .and_then(|a| l.arguments.iter().find(|r| r.argument == *a))
        .filter(|r| r.set.is_none())
    {
        if ui
            .add(
                crate::atoms::Button::new(APPLY_FAMILY, crate::atoms::ButtonKind::Secondary)
                    .small(),
            )
            .clicked()
        {
            *pick = Some(Pick::Dialog(Opening {
                argument: r.argument.clone(),
                family: None,
                existing: None,
            }));
        }
        if let Some((_, why)) = refused.filter(|(a, _)| *a == r.argument) {
            crate::blocks::Refused::new(why).show(ui);
        }
    }
    if ui
        .add(crate::atoms::Button::new(NEW_FAMILY, crate::atoms::ButtonKind::Secondary).small())
        .clicked()
    {
        *pick = Some(Pick::NewSet);
    }
}

/// The dialog for `d`'s argument, filled with what is proposed.
fn bind_to_set(d: &ArgumentDetails) -> Opening {
    Opening {
        argument: d.row.argument.clone(),
        family: None,
        existing: None,
    }
}

/// An argument's steps: its set's, where one is bound; else the one thing to do, and what the
/// dialog will be filled with.
fn argument_steps(
    ui: &mut Ui,
    t: &Theme,
    d: &Result<ArgumentDetails, Refusal>,
    refused: Option<&OpenRefused>,
    pick: &mut Option<Pick>,
) {
    let d = match d {
        Ok(d) => d,
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.dim));
            return;
        }
    };
    if let Some(set) = &d.row.set {
        ui.label(
            RichText::new(format!(
                "{set}'s names apply to it: its steps are the family's"
            ))
            .color(t.soft),
        );
        if ui.button(format!("Open the family {set}")).clicked() {
            *pick = Some(Pick::Set(set.clone()));
        }
        return;
    }
    ui.label(RichText::new("next: a family of names for these values").color(t.bright));
    let m = &d.make;
    let mut words = match (&m.existing, &m.from) {
        (Some(s), _) => format!("proposed: apply {s}, which names every value passed"),
        (None, Some(f)) => format!(
            "proposed: a new family {} of FreeBSD {} {} {}*",
            m.name, f.tree, f.header, f.prefix
        ),
        (None, None) => format!("proposed: a new family {} of your own values", m.name),
    };
    if m.existing.is_none() {
        if let Some((tg, w)) = m.targets.first() {
            words.push_str(&format!(
                ", its names applying to {}",
                crate::words::target_said(tg, w)
            ));
        }
    }
    ui.add(egui::Label::new(RichText::new(words).color(t.fg)).wrap());
    if ui.button(APPLY_FAMILY).clicked() {
        *pick = Some(Pick::Dialog(bind_to_set(d)));
    }
    if let Some((_, why)) = refused.filter(|(a, _)| *a == d.row.argument) {
        crate::blocks::Refused::new(why).show(ui);
    }
}

/// An argument whole: what callers pass and the names its set gives them, the FreeBSD families its
/// parameter proposes with what each covers, and the sets that exist.
fn argument_details(
    ui: &mut Ui,
    t: &Theme,
    d: &Result<ArgumentDetails, Refusal>,
    pick: &mut Option<Pick>,
) {
    let d = match d {
        Ok(d) => d,
        Err(r) => {
            ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
            return;
        }
    };
    let r = &d.row;
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label(r)).color(t.bright).strong());
        let param = [r.ty.as_deref(), r.param.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        if !param.is_empty() {
            ui.label(RichText::new(param).monospace().color(t.soft));
        }
    });
    match &r.set {
        Some(set) => {
            let via = if r.via.as_deref() == Some("type") {
                "through its type"
            } else {
                "its own"
            };
            ui.label(RichText::new(format!("{set} · {via}")).color(t.fg));
            if !d.gaps.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "not named: {} — each stays a number in the C",
                        d.gaps.join(", ")
                    ))
                    .color(t.red),
                );
            }
        }
        None => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("no family names them").color(t.dim));
                if ui.button(FAMILY_FOR_IT).clicked() {
                    *pick = Some(Pick::Dialog(bind_to_set(d)));
                }
            });
        }
    }
    ui.add_space(6.0);
    ui.label(RichText::new("what callers pass").color(t.bright));
    egui::Grid::new("argument-passed")
        .num_columns(3)
        .spacing([12.0, 2.0])
        .show(ui, |ui| {
            for h in ["value", "sites", "name"] {
                ui.label(RichText::new(h).size(t.small).color(t.muted));
            }
            ui.end_row();
            for p in &d.passed {
                ui.label(RichText::new(&p.words).monospace().color(t.purple));
                ui.label(
                    RichText::new(p.sites.to_string())
                        .size(t.small)
                        .color(t.dim),
                );
                match &p.name {
                    Some(n) => ui.label(RichText::new(n).monospace().color(t.fg)),
                    None => ui.label(RichText::new("—").color(t.dim)),
                };
                ui.end_row();
            }
        });
    ui.add_space(6.0);
    ui.label(RichText::new("FreeBSD families proposed").color(t.bright));
    if d.families.is_empty() {
        ui.label(
            RichText::new("none: the parameter's type and name propose no header's #defines")
                .size(t.small)
                .color(t.dim),
        );
    }
    for f in &d.families {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} {}*", f.family.header, f.family.prefix))
                    .monospace()
                    .color(t.fg),
            );
            match &f.none {
                Some(none) => {
                    ui.label(
                        RichText::new(crate::words::plain(none))
                            .size(t.small)
                            .color(t.red),
                    );
                }
                None => {
                    let mut words = format!("{} #defines", f.defines);
                    if !f.covers.is_empty() {
                        words.push_str(&format!(" · covers {}", f.covers.join(", ")));
                    }
                    if !f.misses.is_empty() {
                        words.push_str(&format!(" · no name for {}", f.misses.join(", ")));
                    }
                    ui.label(RichText::new(words).size(t.small).color(t.soft));
                    if r.set.is_none() && ui.small_button("A new family from it…").clicked() {
                        *pick = Some(Pick::Dialog(Opening {
                            argument: r.argument.clone(),
                            family: Some(f.family.clone()),
                            existing: None,
                        }));
                    }
                }
            }
        });
        ui.label(
            RichText::new(format!("from {}", crate::words::plain(&f.why)))
                .size(t.tiny)
                .color(t.faint),
        );
    }
    let covering: Vec<_> = d.sets.iter().filter(|s| s.covers > 0).collect();
    if !covering.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new("families that exist").color(t.bright));
        for s in covering {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} · names {} of {}",
                        s.set,
                        s.covers,
                        d.passed.len()
                    ))
                    .color(t.fg),
                );
                if r.set.is_none() && ui.small_button(format!("Apply {}…", s.set)).clicked() {
                    *pick = Some(Pick::Dialog(Opening {
                        argument: r.argument.clone(),
                        family: None,
                        existing: Some(s.set.clone()),
                    }));
                }
            });
        }
    }
}

/// The set's values, its gaps, the C as it reads with it, and where it is used.
fn middle(ui: &mut Ui, t: &Theme, s: &ConstantSet) {
    let kind = match s.kind {
        SetKind::Enum => "enum",
        SetKind::Flags => "flags",
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&s.name).color(t.bright).strong());
        ui.label(
            RichText::new(format!("{kind} · {} values", s.values.len()))
                .size(t.small)
                .color(t.dim),
        );
        let source = if s.source.is_empty() {
            "no values yet"
        } else {
            &s.source
        };
        let source = crate::words::plain(source);
        chip(ui, t, &source, Tone::Neutral, Some(&source));
    });
    let bound = if s.bindings.is_empty() {
        "its names apply to nothing yet".to_string()
    } else {
        format!(
            "names apply to: {}",
            s.used_by
                .iter()
                .map(|u| crate::words::plain(&u.label))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    ui.label(RichText::new(bound).size(t.small).color(t.dim));
    if let Some(u) = &s.unread {
        ui.label(
            RichText::new(format!(
                "its FreeBSD family was not read: {}",
                crate::words::plain(u)
            ))
            .color(t.red),
        );
    }
    egui::Grid::new("set-values")
        .num_columns(4)
        .spacing([12.0, 4.0])
        .striped(false)
        .show(ui, |ui| {
            for h in ["value", "name", "from", "passed by callers"] {
                ui.label(RichText::new(h).size(t.small).color(t.muted));
            }
            ui.end_row();
            for v in &s.values {
                ui.label(RichText::new(&v.words).monospace().color(t.purple));
                ui.label(RichText::new(&v.name).monospace().color(t.fg));
                let tone = if v.origin == "freebsd" {
                    Tone::Teal
                } else {
                    Tone::Green
                };
                let from = crate::words::plain(&v.from);
                chip(ui, t, &from, tone, Some(&from));
                let passed = if v.sites > 0 {
                    format!("{} site(s): {}", v.sites, v.passed_to.join(", "))
                } else {
                    "—".into()
                };
                ui.label(RichText::new(passed).size(t.small).color(t.dim));
                ui.end_row();
            }
            for g in &s.gaps {
                ui.label(RichText::new(&g.words).monospace().color(t.purple));
                ui.label(RichText::new("has no name").color(t.red));
                ui.label(
                    RichText::new("it stays a number in the C until you name it")
                        .size(t.small)
                        .color(t.dim),
                );
                ui.label(
                    RichText::new(format!("{} site(s): {}", g.sites, g.passed_to.join(", ")))
                        .size(t.small)
                        .color(t.dim),
                );
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("what the decompiler's C shows").color(t.bright));
        ui.label(
            RichText::new("each call, with the family's names")
                .size(t.small)
                .color(t.dim),
        );
    });
    if s.preview.is_empty() {
        ui.label(RichText::new("no call site passes it a constant").color(t.dim));
    }
    for line in &s.preview {
        ui.label(RichText::new(line).monospace().color(t.soft));
    }
    ui.add_space(8.0);
    ui.label(RichText::new("used by").color(t.bright));
    if s.used_by.is_empty() {
        ui.label(RichText::new("nothing yet: say what its names apply to").color(t.dim));
    }
    for u in &s.used_by {
        let via = if u.via == "type" {
            "through its type"
        } else {
            "its own"
        };
        ui.label(RichText::new(format!("{} ({via})", crate::words::plain(&u.label))).color(t.fg));
    }
}

fn evidence(ui: &mut Ui, t: &Theme, s: &ConstantSet, kind: StepKind) {
    match kind {
        StepKind::Values | StepKind::Gaps => {
            for v in &s.values {
                ui.label(
                    RichText::new(format!("{} {} — {}", v.words, v.name, v.from))
                        .size(t.small)
                        .color(t.fg),
                );
            }
            for g in &s.gaps {
                ui.label(
                    RichText::new(format!(
                        "{}: passed by {}, no name",
                        g.words,
                        g.passed_to.join(", ")
                    ))
                    .size(t.small)
                    .color(t.red),
                );
            }
        }
        StepKind::Bind => {
            for u in &s.used_by {
                ui.label(
                    RichText::new(format!("{} ({})", crate::words::plain(&u.label), u.via))
                        .size(t.small)
                        .color(t.fg),
                );
            }
        }
        _ => {
            ui.label(
                RichText::new("Only what bears on this step.")
                    .size(t.small)
                    .color(t.faint),
            );
        }
    }
}

impl Draft {
    /// The source asked for `of`, the set's first offered line shown first; drawn.
    fn ask_source(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &dyn Atlas,
        of: FormFor,
        offered: Option<SourceLine>,
    ) {
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()));
        c.about(of, offered);
        c.ui(ui, t, atlas, None, self.line.as_ref());
    }

    /// The source picked, or why not, kept as the draft's refusal.
    fn picked(&mut self) -> Option<Source> {
        match self.source.as_ref().map(|c| c.source()) {
            Some(Ok((s, _))) => Some(s),
            Some(Err(r)) => {
                self.refusal = Some(crate::words::refusal(&r));
                None
            }
            None => {
                self.refusal = Some("source: no source is picked".into());
                None
            }
        }
    }
}

fn run(atlas: &mut dyn Atlas, e: Edit, d: &mut Draft, _status: &mut Option<String>) -> bool {
    match send(atlas, e) {
        Ok(_) => {
            d.refusal = None;
            true
        }
        Err(r) => {
            d.refusal = Some(crate::words::refusal(&r));
            false
        }
    }
}

/// The step's Fill in; the step to show next, where one is asked for.
#[allow(clippy::too_many_arguments)]
fn fill(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    kind: StepKind,
    d: &mut Draft,
    status: &mut Option<String>,
    removing: &mut bool,
) -> Option<StepKind> {
    let (library, set) = (s.library.clone(), s.name.clone());
    let mut jump = None;
    match kind {
        StepKind::SetName => {
            ui.label(
                RichText::new(
                    "the family's name is the decompiler's enum's; one that applies to a type is named after the type",
                )
                .color(t.soft),
            );
            if ui.button("Remove the family…").clicked() {
                *removing = true;
            }
        }
        StepKind::SetKind => {
            ui.label(RichText::new("one value at a time, or values OR'd together").color(t.soft));
            ui.horizontal(|ui| {
                for (k, label) in [(SetKind::Enum, "enum"), (SetKind::Flags, "flags")] {
                    if ui.selectable_label(s.kind == k, label).clicked() && s.kind != k {
                        let e = Edit::ConstantKind {
                            library: library.clone(),
                            set: set.clone(),
                            kind: k,
                        };
                        run(atlas, e, d, status);
                    }
                }
            });
        }
        StepKind::Values => values_form(ui, t, atlas, s, d, status),
        StepKind::Bind => bind_form(ui, t, atlas, s, d, status),
        StepKind::Gaps => {
            ui.label(
                RichText::new("a value no name covers stays a number in the C until you name it")
                    .color(t.soft),
            );
            for g in &s.gaps {
                ui.label(
                    RichText::new(format!(
                        "○ {} — passed by {}",
                        g.words,
                        g.passed_to.join(", ")
                    ))
                    .color(t.fg),
                );
            }
            if !s.gaps.is_empty() && ui.button("Name them among the values").clicked() {
                d.own = true;
                d.value = s.gaps[0].words.clone();
                jump = Some(StepKind::Values);
            }
        }
        _ => {
            ui.label(RichText::new("When the rest is done.").color(t.dim));
        }
    }
    if let Some(r) = &d.refusal {
        ui.add(egui::Label::new(RichText::new(r).color(t.red)).wrap());
    }
    jump
}

/// The argument a family is held to: the first the set is bound to.
fn held_to(s: &ConstantSet) -> Option<(FunctionId, usize)> {
    s.used_by.iter().find_map(|u| u.argument.clone())
}

fn values_form(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let (library, set) = (s.library.clone(), s.name.clone());
    ui.label(RichText::new("Where do the values come from?").color(t.soft));
    ui.horizontal(|ui| {
        if ui.selectable_label(!d.own, "A FreeBSD header").clicked() {
            d.own = false;
        }
        if ui.selectable_label(d.own, "My own values").clicked() {
            d.own = true;
        }
    });
    let rev = atlas.revision();
    if !d.own {
        step_panel::field(ui, "tree", &mut d.tree, "11 or 9");
        step_panel::field(ui, "header", &mut d.header, "sys/sys/time.h");
        step_panel::field(ui, "prefix", &mut d.prefix, "CLOCK_");
        let at = held_to(s);
        // A query still loading (ATL-13) is asked again each frame until it answers.
        let still = Refusal::Loading.to_string();
        let headers_loading = matches!(&d.headers, Some(Err(w)) if *w == still);
        let family_loading = matches!(&d.family, Some(Err(w)) if *w == still);
        ui.horizontal_wrapped(|ui| {
            if let Some(at) = &at {
                if ui.button("Propose headers").clicked() || headers_loading {
                    d.headers = Some(
                        atlas
                            .constant_headers(rev, &library, d.tree.trim(), at)
                            .map_err(|r| crate::words::refusal(&r)),
                    );
                }
            }
            if ui.button("What it yields").clicked() || family_loading {
                let family = Family {
                    tree: d.tree.trim().into(),
                    header: d.header.trim().into(),
                    prefix: d.prefix.trim().into(),
                };
                d.family = Some(
                    atlas
                        .constant_family(rev, &library, &family, at.as_ref())
                        .map_err(|r| crate::words::refusal(&r)),
                );
            }
        });
        let mut take = None;
        match &d.headers {
            Some(Ok(hs)) if hs.is_empty() => {
                ui.label(
                    RichText::new("no header defines a family named for the parameter")
                        .color(t.dim),
                );
            }
            Some(Ok(hs)) => {
                for h in hs {
                    let label = format!("{} — {}* ({})", h.header, h.prefix, h.defines);
                    if ui.button(label).clicked() {
                        take = Some(h.clone());
                    }
                }
            }
            Some(Err(r)) => {
                ui.label(RichText::new(r).color(t.red));
            }
            None => {}
        }
        if let Some(h) = take {
            d.header = h.header;
            d.prefix = h.prefix;
        }
        match &d.family {
            Some(Ok(y)) => match &y.none {
                Some(none) => {
                    ui.label(RichText::new(none).color(t.red));
                }
                None => {
                    let (first, last) = (y.members.first(), y.members.last());
                    if let (Some(f), Some(l)) = (first, last) {
                        let mut words = format!(
                            "{} #defines at {}:{}–{} · {} {} … {} {}",
                            y.members.len(),
                            y.family.header,
                            f.2,
                            l.2,
                            f.1,
                            f.0,
                            l.1,
                            l.0
                        );
                        if !y.covers.is_empty() {
                            words.push_str(&format!(" · they cover {}", y.covers.join(", ")));
                        }
                        if !y.misses.is_empty() {
                            words.push_str(&format!(" · not {}", y.misses.join(", ")));
                        }
                        ui.add(
                            egui::Label::new(RichText::new(words).size(t.small).color(t.fg)).wrap(),
                        );
                    }
                }
            },
            Some(Err(r)) => {
                ui.label(RichText::new(r).color(t.red));
            }
            None => {}
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Set the values").clicked() {
                let e = Edit::ConstantFrom {
                    library: library.clone(),
                    set: set.clone(),
                    from: Some(Family {
                        tree: d.tree.trim().into(),
                        header: d.header.trim().into(),
                        prefix: d.prefix.trim().into(),
                    }),
                };
                run(atlas, e, d, status);
            }
            if s.from.is_some() && ui.button("Take the family away").clicked() {
                let e = Edit::ConstantFrom {
                    library: library.clone(),
                    set: set.clone(),
                    from: None,
                };
                run(atlas, e, d, status);
            }
        });
        ui.label(
            RichText::new("cites the pinned tree's header, never typed")
                .size(t.small)
                .color(t.faint),
        );
    } else {
        let own: Vec<_> = s.values.iter().filter(|v| v.origin == "yours").collect();
        if own.is_empty() {
            ui.label(RichText::new("no values of your own yet").color(t.dim));
        }
        for v in own {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("{} {}", v.words, v.name)).monospace());
                ui.label(RichText::new(&v.from).size(t.small).color(t.dim));
                if ui.button(format!("Remove {}", v.words)).clicked() {
                    let e = Edit::ConstantRemoveValue {
                        library: library.clone(),
                        set: set.clone(),
                        value: v.value,
                    };
                    run(atlas, e, d, status);
                }
            });
        }
        step_panel::field(ui, "value", &mut d.value, "16 or 0x10");
        step_panel::field(ui, "value's name", &mut d.name, "SCE_CLOCK_…");
        let of = FormFor::ConstantValue {
            library: library.clone(),
            set: set.clone(),
        };
        d.ask_source(ui, t, &*atlas, of, s.steps.sources.first().cloned());
        if ui.button("Add the value").clicked() {
            match parse_value(&d.value) {
                None => d.refusal = Some("value: a number, 16 or 0x10".into()),
                Some(value) => {
                    if let Some(source) = d.picked() {
                        let e = Edit::ConstantValue {
                            library: library.clone(),
                            set: set.clone(),
                            value,
                            name: d.name.trim().into(),
                            source,
                        };
                        run(atlas, e, d, status);
                    }
                }
            }
        }
    }
}

fn parse_value(text: &str) -> Option<i64> {
    let t = text.trim();
    match t.strip_prefix("0x") {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => t.parse().ok(),
    }
}

fn bind_form(
    ui: &mut Ui,
    t: &Theme,
    atlas: &mut dyn Atlas,
    s: &ConstantSet,
    d: &mut Draft,
    status: &mut Option<String>,
) {
    let (library, set) = (s.library.clone(), s.name.clone());
    ui.add(
        egui::Label::new(
            RichText::new(
                "What does the set name? A type: every parameter and field of it, everywhere. \
                 One parameter, field or return: for a plain int. A parameter's own set wins \
                 over its type's.",
            )
            .color(t.soft),
        )
        .wrap(),
    );
    for b in &s.bindings {
        if ui
            .button(format!(
                "No longer apply to {}",
                crate::words::plain(&b.label)
            ))
            .clicked()
        {
            let e = Edit::ConstantUnbind {
                library: library.clone(),
                set: set.clone(),
                target: b.target.clone(),
            };
            run(atlas, e, d, status);
        }
        ui.horizontal_wrapped(|ui| {
            for src in &b.sources {
                let tone = match src {
                    atlas_api::Source::Freebsd { .. } => Tone::Teal,
                    _ => Tone::Green,
                };
                chip(ui, t, &src.words(), tone, Some(&src.words()));
            }
        });
    }
    let functions: Vec<(FunctionId, String)> = atlas
        .functions()
        .into_iter()
        .filter(|(f, _)| f.library == library)
        .collect();
    step_panel::field(ui, "type", &mut d.ty, "a type: clockid_t");
    ui.label(RichText::new("or a function's").size(t.small).color(t.dim));
    if !functions.is_empty() {
        d.function = d.function.min(functions.len() - 1);
        egui::ComboBox::new("bind-function", "function")
            .selected_text(&functions[d.function].1)
            .show_ui(ui, |ui| {
                for (i, (_, name)) in functions.iter().enumerate() {
                    ui.selectable_value(&mut d.function, i, name);
                }
            });
    }
    ui.horizontal(|ui| {
        step_panel::field(ui, "argument", &mut d.param, "0");
        ui.checkbox(&mut d.returns, "its return");
    });
    let of = FormFor::Binding {
        library: library.clone(),
        set: set.clone(),
    };
    d.ask_source(ui, t, &*atlas, of, s.steps.sources.first().cloned());
    if ui.button("Apply the names").clicked() {
        let target = if !d.ty.trim().is_empty() {
            Some(BindTarget::Type {
                ty: d.ty.trim().into(),
            })
        } else if let Some((f, _)) = functions.get(d.function) {
            if d.returns {
                Some(BindTarget::Returns {
                    function: f.clone(),
                })
            } else {
                d.param.trim().parse().ok().map(|param| BindTarget::Param {
                    function: f.clone(),
                    param,
                })
            }
        } else {
            None
        };
        match target {
            None => d.refusal = Some("a type, or a function's argument or return".into()),
            Some(target) => {
                if let Some(source) = d.picked() {
                    let e = Edit::ConstantBind {
                        library,
                        set,
                        target,
                        source,
                    };
                    run(atlas, e, d, status);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- the function view's row

/// An argument's values rows, under the function's steps: the set bound to it, through its type
/// or its own, with a link to it; or what callers pass and the sets proposed, those covering most
/// first, each bound from here.
#[derive(Default)]
pub struct ValuesRows {
    /// The set to bind to an argument, `(position, set)`, while its source is picked.
    binding: Option<(usize, String)>,
    source: Option<SourceChoice>,
    refusal: Option<String>,
    /// A set a link asked to open, taken by the shell.
    pub open: Option<String>,
    /// The dialog that makes a set for the argument (ATL-15), and the argument it is asked for
    /// while its details have not answered.
    dialog: MakeSet,
    opening: Option<(FunctionId, usize)>,
}

impl ValuesRows {
    /// The values row of argument `position` of `function`, where it has one: drawn in that
    /// argument's step of the function view (ATL-2.6 AC2).
    pub fn arg(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        (function, position): (&FunctionId, usize),
        status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let rev = atlas.revision();
        let Ok(values) = atlas.arg_values(rev, function) else {
            return;
        };
        for v in values.iter().filter(|v| v.position == position) {
            self.row(ui, t, atlas, v, status, line);
        }
        if let Some(a) = self.opening.clone() {
            match atlas.constant_argument(atlas.revision(), &a) {
                Err(Refusal::Loading) => {}
                Err(r) => {
                    self.refusal = Some(crate::words::refusal(&r));
                    self.opening = None;
                }
                Ok(d) => {
                    self.dialog.open_for(&d, None, None);
                    self.opening = None;
                }
            }
        }
        self.dialog.ui(ui.ctx(), t, atlas, status, line);
    }

    /// The button that opens the dialog making a family for `v`'s argument.
    fn make_button(&mut self, ui: &mut Ui, v: &ArgValues) {
        if ui.button(FAMILY_FOR_IT).clicked() {
            self.opening = Some((v.function.clone(), v.position));
            self.refusal = None;
        }
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        atlas: &mut dyn Atlas,
        v: &ArgValues,
        _status: &mut Option<String>,
        line: Option<&LineAt>,
    ) {
        let passed = if v.passed.is_empty() {
            String::new()
        } else {
            format!(" · callers pass {}", v.passed.join(", "))
        };
        ui.label(
            RichText::new(format!("{} values", crate::words::argument(v.position))).color(t.muted),
        );
        if let Some(set) = &v.set {
            let via = if v.via.as_deref() == Some("type") {
                "through its type"
            } else {
                "its own"
            };
            ui.label(
                RichText::new(format!("{set} · {via} · {} names{passed}", v.names)).color(t.fg),
            );
            if !v.gaps.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "not named: {} — each stays a number in the C",
                        v.gaps.join(", ")
                    ))
                    .color(t.red),
                );
            }
            if ui.button(format!("Open the family {set}")).clicked() {
                self.open = Some(set.clone());
            }
            return;
        }
        ui.label(RichText::new(format!("none{passed}")).color(t.fg));
        if v.proposals.is_empty() {
            ui.label(
                RichText::new("no family of names yet: make one for it")
                    .size(t.small)
                    .color(t.faint),
            );
            self.make_button(ui, v);
            if let Some(r) = &self.refusal {
                crate::blocks::Refused::new(r).show(ui);
            }
            return;
        }
        self.make_button(ui, v);
        ui.label(
            RichText::new("apply a family… (those covering what callers pass first)")
                .size(t.small)
                .color(t.dim),
        );
        for (set, covers) in &v.proposals {
            let label = format!("Apply {set} — covers {covers} of {}", v.passed.len());
            if ui.button(label).clicked() {
                self.binding = Some((v.position, set.clone()));
                self.refusal = None;
            }
        }
        let Some((position, set)) = self.binding.clone().filter(|(p, _)| *p == v.position) else {
            return;
        };
        let rev = atlas.revision();
        let library = v.function.library.clone();
        let offered = atlas
            .constant_set(rev, &library, &set)
            .ok()
            .and_then(|s| s.steps.sources.first().cloned());
        let of = FormFor::Binding {
            library: library.clone(),
            set: set.clone(),
        };
        let c = self
            .source
            .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()));
        c.about(of, offered);
        c.ui(ui, t, &*atlas, None, line);
        if ui
            .button(format!(
                "Apply {set} to {}",
                crate::words::argument(position)
            ))
            .clicked()
        {
            let picked = self.source.as_ref().map(|c| c.source());
            if let Some(Err(r)) = &picked {
                self.refusal = Some(crate::words::refusal(r));
            }
            if let Some(Ok((src, _))) = picked {
                let e = Edit::ConstantBind {
                    library,
                    set,
                    target: BindTarget::Param {
                        function: v.function.clone(),
                        param: position,
                    },
                    source: src,
                };
                match send(atlas, e) {
                    Ok(_) => self.binding = None,
                    Err(r) => self.refusal = Some(crate::words::refusal(&r)),
                }
            }
        }
        if let Some(r) = &self.refusal {
            crate::blocks::Refused::new(r)
                .note(crate::words::NOTHING_CHANGED)
                .show(ui);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_in_decimal_or_hex() {
        assert_eq!(parse_value("16"), Some(16));
        assert_eq!(parse_value(" 0x10 "), Some(16));
        // Control: a word is no value.
        assert_eq!(parse_value("sixteen"), None);
    }
}
