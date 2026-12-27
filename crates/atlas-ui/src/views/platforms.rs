//! A library on two platforms (ATL-66.8, decision-20), drawn as another firmware read is (board
//! `Firmware`): Functions' material is a banner saying what is compared with the way back, how
//! many functions are on both, on this platform only and on the other only, and the library's
//! functions, each with how it compares and what each platform measures of it in short; its
//! result is the one picked: what the code measures otherwise on each, what both measure alike,
//! the other platform's entry taken in one step (ATL-66.7's take, `Edit::Take`), and its C on both
//! side by side, aligned. Made from atlas-api's `platform_comparison`, `other_sides` and
//! `platform_code`.

use egui::{RichText, Ui};

use atlas_api::{
    Atlas, Command, Compared, Edit, FactOnBoth, FunctionId, PlatformComparison, PlatformFunction,
};

use crate::blocks::{
    CardLook, CardPart, CodeCompare, CompareLine, CompareList, CompareRow, InfoCard,
};
use crate::theme::{Ink, Line, Tokens};
use crate::words;

/// The viewer's own state of the comparison: the function picked in its list, whether its C is
/// shown one column (the lines alike folded) instead of side by side, and a take refused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlatformsView {
    pub picked: Option<FunctionId>,
    pub inline: bool,
    /// A take refused: its function, the edit, the refusal.
    pub refused: Option<(FunctionId, Edit, String)>,
    /// What the last take did, said above the function it was made of.
    pub taken: Option<(FunctionId, String)>,
}

/// What the person asked of the comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformsAsk {
    /// No platform compared any more.
    Stop,
}

impl PlatformsView {
    /// Functions while `library` is compared with the platform `other`: the banner and the list
    /// in the material, the function picked in the result. What the person asked.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        library: &str,
        other: &str,
        material: egui::Rect,
        result: Option<egui::Rect>,
        current: Option<&FunctionId>,
    ) -> Option<PlatformsAsk> {
        if self.picked.is_none() {
            self.picked = current.cloned();
        }
        let cmp = atlas.platform_comparison(atlas.revision(), library, other);
        let mut ask = None;
        crate::blocks::shell::column(ui, material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("platforms-list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let t = Tokens::of(ui.ctx());
                    ui.spacing_mut().item_spacing.y = t.space.section;
                    match &cmp {
                        Ok(c) => {
                            let title = words::beside(c);
                            let body =
                                format!("{} {}", words::beside_body(c), words::platform_counts(c));
                            if crate::views::firmware::banner_of(
                                ui,
                                &title,
                                &body,
                                words::STOP_COMPARING,
                                Line::Solid,
                            ) {
                                ask = Some(PlatformsAsk::Stop);
                            }
                            if let Some(f) = self.list(ui, c) {
                                self.picked = Some(f);
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(words::SAME_MEANS)
                                        .font(t.font(t.text.small))
                                        .color(t.colour.muted),
                                )
                                .wrap(),
                            );
                        }
                        Err(r) => {
                            crate::views::unread(ui, r);
                            if ui
                                .add(
                                    crate::atoms::Button::new(
                                        words::STOP_COMPARING,
                                        crate::atoms::ButtonKind::Secondary,
                                    )
                                    .small(),
                                )
                                .clicked()
                            {
                                ask = Some(PlatformsAsk::Stop);
                            }
                        }
                    }
                });
        });
        if let (Some(rect), Ok(c)) = (result, &cmp) {
            let picked = self
                .picked
                .clone()
                .filter(|p| c.functions.iter().any(|f| f.function == *p))
                .or_else(|| c.functions.first().map(|f| f.function.clone()));
            if let Some(f) = picked.and_then(|p| c.functions.iter().find(|f| f.function == p)) {
                crate::blocks::shell::column(ui, rect, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("platforms-picked")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.picked_ui(ui, atlas, c, f));
                });
            }
        }
        ask
    }

    /// The library's functions on either platform; the one clicked.
    fn list(&self, ui: &mut Ui, c: &PlatformComparison) -> Option<FunctionId> {
        let marks: Vec<(String, Ink)> = c
            .functions
            .iter()
            .map(|f| words::platform_compared(f.compared, &f.facts, &c.platform, &c.other))
            .collect();
        let names: Vec<String> = c
            .functions
            .iter()
            .map(|f| words::entry(&f.name, &f.function, f.named))
            .collect();
        let details: Vec<String> = c
            .functions
            .iter()
            .map(|f| words::row_facts(f.compared, &f.facts, &c.platform, &c.other))
            .collect();
        let picked = self
            .picked
            .clone()
            .or_else(|| c.functions.first().map(|f| f.function.clone()));
        let rows: Vec<CompareRow<'_>> = c
            .functions
            .iter()
            .zip(&marks)
            .zip(&names)
            .zip(&details)
            .map(|(((f, (mark, ink)), name), detail)| CompareRow {
                name,
                mark,
                ink: *ink,
                selected: picked.as_ref() == Some(&f.function),
                named: f.named,
                detail: Some(detail),
            })
            .collect();
        let title = format!("Functions of {}", c.library);
        CompareList::new(&title, &rows)
            .show(ui)
            .map(|k| c.functions[k].function.clone())
    }

    /// The function picked: how it compares, its facts on each platform, the other's entry to
    /// take, its C on both.
    fn picked_ui(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        c: &PlatformComparison,
        f: &PlatformFunction,
    ) {
        let t = Tokens::of(ui.ctx());
        let colour = &t.colour;
        ui.spacing_mut().item_spacing.y = t.space.section;
        let (here, there) = (
            words::platform_words(&c.platform),
            words::platform_words(&c.other),
        );
        let (mark, ink) = words::platform_compared(f.compared, &f.facts, &c.platform, &c.other);
        if let Some((_, said)) = self.taken.as_ref().filter(|(g, _)| *g == f.function) {
            crate::blocks::Confirmation::new(said, crate::blocks::ConfirmationTone::Good).show(ui);
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.tight;
            ui.label(
                RichText::new(words::entry(&f.name, &f.function, f.named))
                    .font(t.bold_in(ui.ctx(), t.text.heading))
                    .color(colour.bright),
            );
            ui.label(
                RichText::new(&mark)
                    .font(t.font(t.text.body))
                    .color(t.ink(ink)),
            );
        });
        let on_both = matches!(f.compared, Compared::Same | Compared::Differs);
        if on_both {
            let pair = |d: &FactOnBoth| {
                (
                    words::fact_words(&d.fact),
                    format!(
                        "{here}: {}   {there}: {}",
                        words::fact_value(&d.fact, &d.here),
                        words::fact_value(&d.fact, &d.there)
                    ),
                )
            };
            let otherwise: Vec<(String, String)> =
                f.facts.iter().filter(|d| d.differs).map(pair).collect();
            let alike: Vec<(String, String)> =
                f.facts.iter().filter(|d| !d.differs).map(pair).collect();
            facts_card(ui, words::MEASURED_OTHERWISE, &otherwise, Ink::Amber);
            facts_card(ui, words::MEASURED_ALIKE, &alike, Ink::Muted);
        } else {
            let (platform, there_side) = match f.compared {
                Compared::Only => (&c.other, true),
                _ => (&c.platform, false),
            };
            let own: Vec<(String, String)> = f
                .facts
                .iter()
                .map(|d| {
                    let v = if there_side { &d.there } else { &d.here };
                    (words::fact_words(&d.fact), words::fact_value(&d.fact, v))
                })
                .collect();
            facts_card(ui, &words::measured_on(platform), &own, Ink::Muted);
        }
        if on_both {
            self.take(ui, atlas, &f.function, (&c.platform, &c.other));
            self.code(ui, &*atlas, &f.function, &c.other);
        } else {
            let missing = match f.compared {
                Compared::Only => &c.platform,
                _ => &c.other,
            };
            ui.label(
                RichText::new(words::no_c_on(missing))
                    .font(t.font(t.text.small))
                    .color(colour.muted),
            );
        }
    }

    /// The other platform's entry of `function`, where it offers one: what it holds and the one
    /// button that takes it (`Edit::Take`); ATL-73: this platform's entry offered to take there
    /// (`Edit::TakeThere`); a refusal in place of the one refused.
    fn take(
        &mut self,
        ui: &mut Ui,
        atlas: &mut dyn Atlas,
        function: &FunctionId,
        (here, other): (&str, &str),
    ) {
        let Ok(sides) = atlas.other_sides(atlas.revision(), function) else {
            return;
        };
        let Some(side) = sides.into_iter().find(|s| s.platform == other) else {
            return;
        };
        // ATL-73: each with the functions it waits on that can be opened.
        let opened = |needs: &[atlas_api::Needed]| -> Vec<FunctionId> {
            needs.iter().filter_map(|n| n.function.clone()).collect()
        };
        let offers: Vec<(Edit, words::TakeWords, Vec<FunctionId>)> = side
            .entry
            .as_ref()
            .map(|e| {
                (
                    Edit::Take {
                        function: function.clone(),
                        from: other.to_string(),
                    },
                    words::take_words(other, Some(here), e),
                    opened(&e.needs),
                )
            })
            .into_iter()
            .chain(side.send.as_ref().map(|e| {
                (
                    Edit::TakeThere {
                        function: function.clone(),
                        to: other.to_string(),
                    },
                    words::send_words(other, Some(here), e),
                    opened(&e.needs),
                )
            }))
            .collect();
        if offers.is_empty() {
            return;
        }
        let t = Tokens::of(ui.ctx());
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.tight;
            ui.label(
                RichText::new(words::entry_on(other))
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(t.colour.bright),
            );
            for (edit, w, needs) in offers {
                let refusal = self
                    .refused
                    .as_ref()
                    .filter(|(f, e, _)| f == function && e.family() == edit.family())
                    .map(|(_, _, r)| r.clone());
                let block = crate::blocks::SideTake {
                    holds: &w.holds,
                    button: w.button.as_deref(),
                    replaces: w.replaces,
                    note: w.note.as_deref(),
                    refusal: refusal.as_deref(),
                    waits: w.waits,
                    opens: &w.opens,
                };
                match block.show(ui) {
                    Some(crate::blocks::SideTaken::Take) => {}
                    Some(crate::blocks::SideTaken::Open(i)) => {
                        if let Some(g) = needs.get(i) {
                            self.picked = Some(g.clone());
                        }
                        continue;
                    }
                    None => continue,
                }
                let against = atlas.revision();
                match atlas.command(Command {
                    against,
                    edit: edit.clone(),
                }) {
                    Ok(a) => {
                        self.refused = None;
                        self.taken = Some((function.clone(), words::applied(&edit, &a.message)));
                    }
                    Err(r) => {
                        self.taken = None;
                        self.refused = Some((function.clone(), edit, words::refusal(&r)));
                    }
                }
            }
        });
    }

    /// `function`'s C on both platforms, side by side unless the viewer folds it to one column.
    fn code(&mut self, ui: &mut Ui, atlas: &dyn Atlas, function: &FunctionId, other: &str) {
        match atlas.platform_code(atlas.revision(), function, other) {
            Ok(cc) => {
                let n = crate::views::firmware::places(&cc);
                let (here, there) = (
                    words::platform_words(&cc.firmware),
                    words::platform_words(&cc.other),
                );
                let what = words::code_differs(&there, n);
                let ink = if n == 0 { Ink::Green } else { Ink::Amber };
                let lines: Vec<CompareLine<'_>> = cc
                    .lines
                    .iter()
                    .map(|l| CompareLine {
                        here: l.here.as_deref(),
                        there: l.there.as_deref(),
                        differs: l.differs,
                    })
                    .collect();
                let side = words::side_by_side(&there, !self.inline);
                let buttons = [side.as_str()];
                if CodeCompare::new(&what, ink, &lines, &here, &there)
                    .side_by_side(!self.inline)
                    .buttons(&buttons)
                    .show(ui)
                    .is_some()
                {
                    self.inline = !self.inline;
                }
            }
            Err(r) => crate::views::unread(ui, &r),
        }
    }
}

/// A card of facts, `pairs` of a fact's words and its values, under `head`; none where empty.
fn facts_card(ui: &mut Ui, head: &str, pairs: &[(String, String)], ink: Ink) {
    if pairs.is_empty() {
        return;
    }
    let pairs: Vec<(&str, &str)> = pairs
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    InfoCard::new(CardLook::Plain)
        .head(head, ink)
        .part(CardPart::Pairs(pairs))
        .show(ui);
}
