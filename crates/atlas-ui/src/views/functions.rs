//! The functions list (canvas Main's left column): a library's functions in their groups, each
//! group folded or open, narrowed by a view, a set and a search, each name kept whole.

use std::collections::BTreeSet;

use egui::{RichText, Ui};

use atlas_api::{Atlas, FunctionId, FunctionList, ListQuery, ListView, Refusal, Revision};

use crate::theme::Theme;
use crate::Selection;

pub struct FunctionsView {
    /// The view, the set and the search asked for; the library is the selected function's.
    pub view: ListView,
    pub set: Option<String>,
    pub search: String,
    /// The groups folded.
    pub closed: BTreeSet<String>,
    /// A name is drawn whole, however long; a test turns it off as its control.
    pub names_whole: bool,
    /// A library picked in the list's own picker, for the shell to open (ATL-14), as the project
    /// view's Open does.
    pub open: Option<String>,
    /// Why the library picked did not open: under the picker (ATL-55.3).
    pub refused: Option<String>,
    list: Option<(Revision, ListQuery, Result<FunctionList, Refusal>)>,
}

impl Default for FunctionsView {
    fn default() -> FunctionsView {
        FunctionsView {
            view: ListView::All,
            set: None,
            search: String::new(),
            closed: BTreeSet::new(),
            names_whole: true,
            open: None,
            refused: None,
            list: None,
        }
    }
}

impl FunctionsView {
    pub fn query(&self, library: &str) -> ListQuery {
        ListQuery {
            library: library.into(),
            view: self.view,
            set: self.set.clone(),
            search: self.search.trim().to_string(),
        }
    }

    /// The list asked for, read again when the query or the revision changed.
    pub fn list(&mut self, atlas: &dyn Atlas, library: &str) -> &Result<FunctionList, Refusal> {
        let q = self.query(library);
        let rev = atlas.revision();
        let fresh = matches!(&self.list, Some((r, lq, a)) if *r == rev && *lq == q && !crate::cache::loading(a));
        if !fresh {
            let (answer, at) = crate::cache::answered(rev, || atlas.function_list(rev, &q));
            self.list = Some((at, q, answer));
        }
        match &self.list {
            Some((_, _, l)) => l,
            None => unreachable!("the list was just read"),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &mut Selection) {
        let launched = libraries_of(&atlas.functions());
        let Some(mut library) = sel
            .function
            .as_ref()
            .map(|f| f.library.clone())
            .or_else(|| launched.first().cloned())
        else {
            ui.label(RichText::new("no library").color(t.dim));
            return;
        };
        // The list first (ATL-31): asked before the project, it never waits behind it.
        let sets = match self.list(atlas, &library) {
            Ok(l) => l.sets.clone(),
            Err(_) => Vec::new(),
        };
        // Every library the project measures, and those the functions listed name.
        let mut libraries: Vec<String> = match atlas.project(atlas.revision()) {
            Ok(p) => p.libraries.into_iter().map(|l| l.library).collect(),
            Err(_) => Vec::new(),
        };
        for l in launched {
            if !libraries.contains(&l) {
                libraries.push(l);
            }
        }
        let shown = library.clone();
        ui.spacing_mut().combo_width = 110.0;
        ui.horizontal(|ui| {
            egui::ComboBox::from_label("library")
                .selected_text(&library)
                .show_ui(ui, |ui| {
                    for l in &libraries {
                        ui.selectable_value(&mut library, l.clone(), l);
                    }
                });
        });
        if let Some(why) = &self.refused {
            crate::blocks::Refused::new(why).show(ui);
        }
        if library != shown {
            // Another library picked: the shell opens it at its first function (ATL-14); until
            // it has, the list stays the one shown.
            self.open = Some(library.clone());
            library = shown;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().combo_width = 80.0;
            egui::ComboBox::from_label("view")
                .selected_text(crate::words::list_view(self.view))
                .show_ui(ui, |ui| {
                    for v in ListView::ALL {
                        ui.selectable_value(&mut self.view, v, crate::words::list_view(v));
                    }
                });
            egui::ComboBox::from_label("set")
                .selected_text(self.set.as_deref().unwrap_or("none"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.set, None, "none");
                    for s in &sets {
                        ui.selectable_value(&mut self.set, Some(s.clone()), s);
                    }
                });
        });
        let r = ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("a name or a NID")
                .desired_width(f32::INFINITY)
                .id_salt("functions-search"),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, "search"));
        let names_whole = self.names_whole;
        let closed = self.closed.clone();
        let list = match self.list(atlas, &library) {
            Ok(l) => l.clone(),
            Err(r) => {
                ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                return;
            }
        };
        ui.label(
            RichText::new(crate::words::tally(&list.tally))
                .size(t.small)
                .color(t.dim),
        )
        .on_hover_text(crate::words::precise(&list.progress));
        if let Some(set) = self.set.clone() {
            let n: usize = list.groups.iter().map(|g| g.rows.len()).sum();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("set {set} · {n} here"))
                        .size(t.small)
                        .color(t.teal),
                );
                if ui
                    .small_button("clear the set")
                    .on_hover_text("list every function again")
                    .clicked()
                {
                    self.set = None;
                }
            });
        }
        let mut fold = None;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for (gi, g) in list.groups.iter().enumerate() {
                    let open = !closed.contains(&g.group) && !g.rows.is_empty();
                    let head = format!(
                        "{} {} {} {}",
                        if open { "▾" } else { "▸" },
                        gi + 1,
                        crate::words::group(&g.group),
                        g.rows.len()
                    );
                    let mut b = ui.add(
                        egui::Button::new(RichText::new(head).color(t.muted))
                            .frame(false)
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
                    if let Some(d) = crate::words::group_detail(&g.group) {
                        b = b.on_hover_text(d);
                    }
                    if b.clicked() {
                        fold = Some(g.group.clone());
                    }
                    if !open {
                        continue;
                    }
                    for row in &g.rows {
                        let on = sel.function.as_ref() == Some(&row.function);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (m, c) = if row.named {
                                ("✓", t.green)
                            } else {
                                ("·", t.faint)
                            };
                            ui.label(RichText::new(m).color(c));
                            let colour = if row.contradiction {
                                t.red
                            } else if row.named {
                                t.fg
                            } else {
                                t.muted
                            };
                            let entry = crate::words::entry(&row.name, &row.function, row.named);
                            let text =
                                RichText::new(entry).color(if on { t.bright } else { colour });
                            let mut label = egui::Button::selectable(on, text);
                            label = if names_whole {
                                label.wrap_mode(egui::TextWrapMode::Extend)
                            } else {
                                label.truncate()
                            };
                            let r = if names_whole {
                                ui.add(label)
                            } else {
                                ui.add_sized([90.0, 18.0], label)
                            };
                            let r = r.on_hover_text(&row.function.function);
                            if r.clicked() {
                                sel.function = Some(row.function.clone());
                                sel.token = None;
                                sel.step = None;
                            }
                            if let Some(tag) = &row.tag {
                                ui.label(
                                    RichText::new(crate::words::plain(tag))
                                        .size(t.small)
                                        .color(t.dim),
                                );
                            }
                            // ATL-39: an unexported function has no progress: its callers.
                            let after = match row.callers {
                                Some(n) => format!("← {n}"),
                                None => format!("{}%", (row.permille + 5) / 10),
                            };
                            let r = ui.label(RichText::new(after).size(t.small).color(t.muted));
                            if let Some(n) = row.callers {
                                r.on_hover_text(format!(
                                    "{n} direct call(s) and jump(s) of the image reach it"
                                ));
                            }
                        });
                    }
                }
            });
        if let Some(g) = fold {
            if !self.closed.remove(&g) {
                self.closed.insert(g);
            }
        }
    }
}

/// The libraries `functions` name, in their order, once each.
fn libraries_of(functions: &[(FunctionId, String)]) -> Vec<String> {
    let mut libraries: Vec<String> = Vec::new();
    for (f, _) in functions {
        if !libraries.contains(&f.library) {
            libraries.push(f.library.clone());
        }
    }
    libraries
}

/// The first function of `library` as its list shows it (ATL-14): what opening a library shows,
/// asked as every query is, so [`Refusal::Loading`] until it has answered; a library that lists
/// none is refused.
pub fn first_of(atlas: &dyn Atlas, library: &str) -> Result<FunctionId, Refusal> {
    let list = atlas.function_list(atlas.revision(), &ListQuery::of(library))?;
    list.groups
        .iter()
        .flat_map(|g| &g.rows)
        .map(|r| r.function.clone())
        .next()
        .ok_or_else(|| Refusal::NotFound {
            why: format!("{library} lists no function"),
        })
}
