//! The functions list (canvas Main's left column): a library's functions in their groups, each
//! group folded or open, narrowed by a view, a set and a search, each name kept whole.

use std::collections::BTreeSet;

use egui::{RichText, Ui};

use atlas_api::{Atlas, FunctionList, ListQuery, ListView, Refusal, Revision};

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
            let answer = atlas.function_list(rev, &q);
            self.list = Some((rev, q, answer));
        }
        match &self.list {
            Some((_, _, l)) => l,
            None => unreachable!("the list was just read"),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, t: &Theme, atlas: &dyn Atlas, sel: &mut Selection) {
        let mut libraries: Vec<String> = atlas
            .functions()
            .into_iter()
            .map(|(f, _)| f.library)
            .collect();
        libraries.dedup();
        let Some(mut library) = sel
            .function
            .as_ref()
            .map(|f| f.library.clone())
            .or_else(|| libraries.first().cloned())
        else {
            ui.label(RichText::new("no library").color(t.dim));
            return;
        };
        let sets = match self.list(atlas, &library) {
            Ok(l) => l.sets.clone(),
            Err(_) => Vec::new(),
        };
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
        ui.horizontal(|ui| {
            ui.spacing_mut().combo_width = 80.0;
            egui::ComboBox::from_label("view")
                .selected_text(self.view.words())
                .show_ui(ui, |ui| {
                    for v in ListView::ALL {
                        ui.selectable_value(&mut self.view, v, v.words());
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
        if sel.function.as_ref().map(|f| &f.library) != Some(&library) {
            // Another library chosen: its first function recorded becomes the subject.
            sel.function = atlas
                .functions()
                .into_iter()
                .find(|(f, _)| f.library == library)
                .map(|(f, _)| f);
            sel.token = None;
            sel.step = None;
        }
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
                ui.label(RichText::new(r.to_string()).color(t.red));
                return;
            }
        };
        ui.label(RichText::new(&list.progress).size(t.small).color(t.dim));
        if let Some(set) = &self.set {
            let n: usize = list.groups.iter().map(|g| g.rows.len()).sum();
            ui.label(
                RichText::new(format!("set {set} · {n} here"))
                    .size(t.small)
                    .color(t.teal),
            );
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
                        g.label,
                        g.rows.len()
                    );
                    let b = ui.add(
                        egui::Button::new(RichText::new(head).color(t.muted))
                            .frame(false)
                            .wrap_mode(egui::TextWrapMode::Extend),
                    );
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
                            let text =
                                RichText::new(&row.name).color(if on { t.bright } else { colour });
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
                                ui.label(RichText::new(tag).size(t.small).color(t.dim));
                            }
                            ui.label(
                                RichText::new(format!("{}%", (row.permille + 5) / 10))
                                    .size(t.small)
                                    .color(t.muted),
                            );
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
