//! Another firmware (board `Firmware`, ATL-55.11): read for itself, or compared while the person
//! works in the project's. The project's firmware is the one its names are for and is fixed
//! (docs/ui/redesign.md 11.7); another opens for reading only. Reading it, Functions shows a
//! dashed banner with the way back and the library's functions there, each with how it compares,
//! and the one picked: its facts that differ and its C beside the project's. Comparing, the code
//! says where it differs, the result whether the declaration fits the other firmware, and the
//! queue marks each function. Made from atlas-api's `firmware_comparison` and `code_comparison`.

use egui::{RichText, Ui};

use atlas_api::{Atlas, CodeComparison, Compared, FirmwareComparison, FunctionId, Refusal};

use crate::atoms::{Button, ButtonKind};
use crate::blocks::{CodeCompare, CompareLine, CompareList, CompareRow};
use crate::theme::{Ink, Line, Tokens};
use crate::words;

/// What the person looks at: the project's firmware, another read, or another compared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Looking {
    Own,
    Reading { own: String, other: String },
    Comparing { own: String, other: String },
}

/// The viewer's own state of another firmware: the function picked in its list, and whether the
/// C is shown side by side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FirmwareView {
    pub picked: Option<FunctionId>,
    pub side: bool,
}

/// What the person asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirmwareAsk {
    /// Back to the project's firmware.
    Back,
    /// No firmware compared any more.
    Stop,
}

/// The firmware the project's names are for: the project's, else the first the library offers
/// (the newest, the declared one).
pub fn own(atlas: &dyn Atlas, versions: &atlas_api::Versions) -> Option<String> {
    atlas
        .project(atlas.revision())
        .ok()
        .and_then(|p| p.firmware)
        .or_else(|| versions.firmwares.first().map(|c| c.id.clone()))
}

/// What is looked at, from the viewer's pick and the project's firmware.
pub fn looking(own: Option<&str>, firmware: &str, compare: Option<&str>) -> Looking {
    let Some(own) = own else {
        return Looking::Own;
    };
    if !firmware.is_empty() && firmware != own {
        return Looking::Reading {
            own: own.into(),
            other: firmware.into(),
        };
    }
    match compare {
        Some(other) if other != own => Looking::Comparing {
            own: own.into(),
            other: other.into(),
        },
        _ => Looking::Own,
    }
}

/// The C compared as the block draws it.
fn lines(cc: &CodeComparison) -> Vec<CompareLine<'_>> {
    cc.lines
        .iter()
        .map(|l| CompareLine {
            here: l.here.as_deref(),
            there: l.there.as_deref(),
            differs: l.differs,
        })
        .collect()
}

/// How many places the C differs in: each run of lines that differ is one.
pub fn places(cc: &CodeComparison) -> usize {
    let mut n = 0;
    let mut inside = false;
    for l in &cc.lines {
        if l.differs && !inside {
            n += 1;
        }
        inside = l.differs;
    }
    n
}

/// The dashed banner of another firmware read (board `Firmware`): what it means and the way
/// back; whether Back was pressed.
fn banner(ui: &mut Ui, own: &str, other: &str) -> bool {
    let title = words::looking_at(other);
    let body = words::looking_body(own, other);
    let back = words::back_to(own);
    banner_of(ui, &title, &body, &back, Line::Dashed)
}

/// A banner over a list compared (board `Firmware`): its title, what it means, one button and
/// its border; whether the button was pressed. ATL-66.8's two platforms draw it too.
pub fn banner_of(ui: &mut Ui, title: &str, body: &str, back: &str, border: Line) -> bool {
    let t = Tokens::of(ui.ctx());
    let c = &t.colour;
    let r = egui::Frame::new()
        .fill(c.raised)
        .corner_radius(f32::from(t.radius.card))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = t.space.gap;
            ui.label(
                RichText::new(title)
                    .font(t.bold_in(ui.ctx(), t.text.body))
                    .color(c.bright),
            );
            ui.add(
                egui::Label::new(RichText::new(body).font(t.font(t.text.small)).color(c.soft))
                    .wrap(),
            );
            ui.add(Button::new(back, ButtonKind::Secondary).small())
                .clicked()
        });
    crate::atoms::border(
        ui.painter(),
        r.response.rect,
        t.radius.card,
        c.line_strong,
        border,
    );
    r.inner
}

impl FirmwareView {
    /// Functions while another firmware is read: the banner and the library's functions there
    /// in the material, the one picked compared in the result. What the person asked.
    #[allow(clippy::too_many_arguments)]
    pub fn reading(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        library: &str,
        own: &str,
        other: &str,
        material: egui::Rect,
        result: Option<egui::Rect>,
        current: Option<&FunctionId>,
    ) -> Option<FirmwareAsk> {
        // The function worked on is the one compared first.
        if self.picked.is_none() {
            self.picked = current.cloned();
        }
        let rev = atlas.revision();
        let cmp = atlas.firmware_comparison(rev, library, other);
        let mut ask = None;
        crate::blocks::shell::column(ui, material, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("firmware-reading")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let t = Tokens::of(ui.ctx());
                    ui.spacing_mut().item_spacing.y = t.space.section;
                    if banner(ui, own, other) {
                        ask = Some(FirmwareAsk::Back);
                    }
                    match &cmp {
                        Ok(c) => {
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
                        Err(r) => crate::views::unread(ui, r),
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
                        .id_salt("firmware-picked")
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.picked_ui(ui, atlas, f, own, other));
                });
            }
        }
        ask
    }

    /// The list of the library's functions at the other firmware; the one clicked.
    fn list(&self, ui: &mut Ui, c: &FirmwareComparison) -> Option<FunctionId> {
        let marks: Vec<(String, Ink)> = c
            .functions
            .iter()
            .map(|f| words::compared(f.compared, &c.firmware, &c.other))
            .collect();
        let names: Vec<String> = c
            .functions
            .iter()
            .map(|f| words::entry(&f.name, &f.function, f.named))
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
            .map(|((f, (mark, ink)), name)| CompareRow {
                name,
                mark,
                ink: *ink,
                selected: picked.as_ref() == Some(&f.function),
                named: f.named,
                detail: None,
            })
            .collect();
        let title = words::functions_in(&c.other);
        CompareList::new(&title, &rows)
            .show(ui)
            .map(|k| c.functions[k].function.clone())
    }

    /// The function picked: how it compares, each fact that differs, its C beside the project's.
    fn picked_ui(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        f: &atlas_api::ComparedFunction,
        own: &str,
        other: &str,
    ) {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        ui.spacing_mut().item_spacing.y = t.space.section;
        let (mark, ink) = words::compared(f.compared, own, other);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = t.space.tight;
            ui.label(
                RichText::new(words::entry(&f.name, &f.function, f.named))
                    .font(t.bold_in(ui.ctx(), t.text.heading))
                    .color(c.bright),
            );
            ui.label(
                RichText::new(&mark)
                    .font(t.font(t.text.body))
                    .color(t.ink(ink)),
            );
        });
        if !f.facts.is_empty() {
            let pairs: Vec<(String, String)> = f
                .facts
                .iter()
                .map(|d| {
                    let v = |x: &Option<String>| x.clone().unwrap_or_else(|| "—".into());
                    (
                        words::fact_words(&d.fact),
                        format!("{own}: {}   {other}: {}", v(&d.here), v(&d.there)),
                    )
                })
                .collect();
            let pairs: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(a, b)| (a.as_str(), b.as_str()))
                .collect();
            crate::blocks::InfoCard::new(crate::blocks::CardLook::Plain)
                .head("What the code measures otherwise", Ink::Muted)
                .part(crate::blocks::CardPart::Pairs(pairs))
                .show(ui);
        }
        if matches!(f.compared, Compared::Same | Compared::Differs) {
            self.code(ui, atlas, &f.function, own, other, false);
        }
    }

    /// The C at the project's firmware beside the other's, with its buttons where it is compared
    /// while working: Show side by side, Stop comparing.
    pub fn code(
        &mut self,
        ui: &mut Ui,
        atlas: &dyn Atlas,
        function: &FunctionId,
        own: &str,
        other: &str,
        working: bool,
    ) -> Option<FirmwareAsk> {
        let rev = atlas.revision();
        match atlas.code_comparison(rev, function, other) {
            Ok(cc) => {
                let n = places(&cc);
                let what = words::code_differs(other, n);
                let ink = if n == 0 { Ink::Green } else { Ink::Amber };
                let lines = lines(&cc);
                let side = words::side_by_side(other, self.side);
                let buttons = [side.as_str(), words::STOP_COMPARING];
                let block =
                    CodeCompare::new(&what, ink, &lines, own, other).side_by_side(self.side);
                let block = if working {
                    block.buttons(&buttons)
                } else {
                    block.buttons(&buttons[..1])
                };
                match block.show(ui) {
                    Some(0) => {
                        self.side = !self.side;
                        None
                    }
                    Some(_) => Some(FirmwareAsk::Stop),
                    None => None,
                }
            }
            Err(Refusal::Loading) => {
                crate::views::unread(ui, &Refusal::Loading);
                None
            }
            Err(r) => {
                crate::views::unread(ui, &r);
                (working
                    && ui
                        .add(Button::new(words::STOP_COMPARING, ButtonKind::Secondary).small())
                        .clicked())
                .then_some(FirmwareAsk::Stop)
            }
        }
    }
}

/// What the result says of `function`'s declaration at `other`, while it is compared.
pub fn result_words(
    atlas: &dyn Atlas,
    function: &FunctionId,
    other: &str,
) -> Option<(String, Ink)> {
    let c = atlas
        .firmware_comparison(atlas.revision(), &function.library, other)
        .ok()?;
    let f = c.functions.iter().find(|f| f.function == *function)?;
    Some(match f.compared {
        Compared::Same => (words::fits(other), Ink::Green),
        Compared::Differs => (words::differs_at(other, &f.facts), Ink::Amber),
        Compared::Absent => (format!("{} is not in {other}.", f.name), Ink::Red),
        Compared::Only => (format!("{} is only in {other}.", f.name), Ink::Blue),
    })
}

/// The queue's short mark of each function of `library` compared with `other`.
pub fn marks(atlas: &dyn Atlas, library: &str, other: &str) -> Vec<(FunctionId, String)> {
    match atlas.firmware_comparison(atlas.revision(), library, other) {
        Ok(c) => c
            .functions
            .iter()
            .map(|f| (f.function.clone(), words::compared_mark(f.compared, other)))
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_firmware_is_read_or_compared_never_the_project_s() {
        assert_eq!(looking(Some("11.00"), "11.00", None), Looking::Own);
        assert_eq!(
            looking(Some("11.00"), "9.00", Some("9.00")),
            Looking::Reading {
                own: "11.00".into(),
                other: "9.00".into()
            }
        );
        assert_eq!(
            looking(Some("11.00"), "11.00", Some("9.00")),
            Looking::Comparing {
                own: "11.00".into(),
                other: "9.00".into()
            }
        );
        // Control: the project's own firmware compared with itself compares nothing.
        assert_eq!(looking(Some("11.00"), "11.00", Some("11.00")), Looking::Own);
    }
}
