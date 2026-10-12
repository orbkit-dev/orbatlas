//! FirmwarePick (board `Firmware`, ATL-55.11): what the top bar's context line opens. The
//! firmwares the store holds, the project's marked as the one the names are for and each other as
//! opening for reading; what to compare with (nothing, or another, which marks what differs); and
//! where the platform and the SDK level are. It takes plain data and returns what was picked.

use egui::{RichText, Sense, Ui, WidgetInfo, WidgetType};

use crate::theme::Tokens;

/// The pick's headings and notes.
pub const LABEL: &str = "What you are looking at";

/// What was picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickAction {
    /// The firmware of this index looked at.
    Firmware(usize),
    /// Compared with the firmware of this index, or with nothing.
    Compare(Option<usize>),
    /// Project, where the platform and the SDK level are.
    Project,
}

pub struct FirmwarePick<'a> {
    firmwares: &'a [&'a str],
    own: usize,
    looked: usize,
    compare: Option<usize>,
    words: [&'a str; 6],
}

impl<'a> FirmwarePick<'a> {
    /// `firmwares`, the project's at `own`, the one looked at, the one compared with; `words`:
    /// Firmware, Compare with, the project's note, another's note, the compare note, the footer.
    pub fn new(
        firmwares: &'a [&'a str],
        own: usize,
        looked: usize,
        compare: Option<usize>,
        words: [&'a str; 6],
    ) -> FirmwarePick<'a> {
        FirmwarePick {
            firmwares,
            own,
            looked,
            compare,
            words,
        }
    }

    pub fn show(self, ui: &mut Ui) -> Option<PickAction> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let [firmware, compare_with, own_note, other_note, compare_note, footer] = self.words;
        let mut out = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.small;
                heading(ui, &t, firmware, false);
                for (i, fw) in self.firmwares.iter().enumerate() {
                    let note = if i == self.own { own_note } else { other_note };
                    if radio(ui, &t, i == self.looked, fw, note) {
                        out = Some(PickAction::Firmware(i));
                    }
                }
                heading(ui, &t, compare_with, true);
                if radio(ui, &t, self.compare.is_none(), crate::words::NOTHING, "") {
                    out = Some(PickAction::Compare(None));
                }
                for (i, fw) in self.firmwares.iter().enumerate() {
                    if i == self.looked {
                        continue;
                    }
                    if radio(ui, &t, self.compare == Some(i), fw, compare_note) {
                        out = Some(PickAction::Compare(Some(i)));
                    }
                }
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(line, 0.0, c.line);
                let r = ui.add(
                    egui::Label::new(
                        RichText::new(footer)
                            .font(t.font(t.text.small))
                            .color(c.soft),
                    )
                    .wrap()
                    .sense(Sense::click()),
                );
                let words = footer.to_string();
                r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &words));
                if r.clicked() {
                    out = Some(PickAction::Project);
                }
            })
            .response;
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, LABEL));
        out
    }
}

/// A heading of the pick, a line beside it after the first (board `Firmware`).
fn heading(ui: &mut Ui, t: &Tokens, words: &str, line: bool) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(words)
                .font(t.bold_in(ui.ctx(), t.text.body))
                .color(t.colour.bright),
        );
        if line {
            let room = ui.available_width();
            let (r, _) = ui.allocate_exact_size(egui::vec2(room, 1.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, t.colour.line);
        }
    });
}

/// A choice: its round mark, its words bright, its note muted; whether it was clicked.
fn radio(ui: &mut Ui, t: &Tokens, on: bool, words: &str, note: &str) -> bool {
    let c = &t.colour;
    let bold = t.bold_in(ui.ctx(), t.text.body);
    let word = ui
        .ctx()
        .fonts_mut(|f| f.layout_no_wrap(words.to_string(), bold, c.bright));
    let note_g = (!note.is_empty()).then(|| {
        ui.ctx()
            .fonts_mut(|f| f.layout_no_wrap(note.to_string(), t.font(t.text.small), c.muted))
    });
    let dot = 14.0;
    let gap = t.space.gap;
    let width = ui.available_width();
    let height = word.size().y.max(dot) + 4.0;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let centre = egui::pos2(rect.left() + dot / 2.0, rect.center().y);
        p.circle_stroke(centre, 6.0, egui::Stroke::new(1.0, c.line_strong));
        if on {
            p.circle_filled(centre, 6.0, c.teal);
            p.circle_filled(centre, 2.5, c.sunken);
        }
        let x = rect.left() + dot + gap;
        let wy = rect.center().y - word.size().y / 2.0;
        let ww = word.size().x;
        p.galley(egui::pos2(x, wy), word, c.bright);
        if let Some(g) = note_g {
            let ny = rect.center().y - g.size().y / 2.0;
            p.galley(egui::pos2(x + ww + gap, ny), g, c.muted);
        }
    }
    let label = if note.is_empty() {
        words.to_string()
    } else {
        format!("{words} {note}")
    };
    r.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, on, &label));
    r.clicked()
}

/// PlatformPick (ATL-66.5, decision-20): what the context line opens above the firmwares where
/// the project holds more than one platform: each with the firmware its names are for, the one the
/// session is on marked; and (ATL-66.8) what to compare with, nothing or another platform, as the
/// firmwares' pick draws it. It takes plain data and returns what was picked, by index.
pub struct PlatformPick<'a> {
    platforms: &'a [&'a str],
    on: usize,
    heading: &'a str,
    compare: Option<(&'a str, &'a str, Option<usize>)>,
}

/// What was picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlatformPicked {
    /// The session put on the platform of this index.
    Platform(usize),
    /// Compared with the platform of this index, or with nothing.
    Compare(Option<usize>),
}

impl<'a> PlatformPick<'a> {
    pub fn new(platforms: &'a [&'a str], on: usize, heading: &'a str) -> PlatformPick<'a> {
        PlatformPick {
            platforms,
            on,
            heading,
            compare: None,
        }
    }

    /// ATL-66.8: the platforms to compare with under `heading`, each with `note`, the one
    /// compared marked.
    pub fn compare(
        mut self,
        heading: &'a str,
        note: &'a str,
        compared: Option<usize>,
    ) -> PlatformPick<'a> {
        self.compare = Some((heading, note, compared));
        self
    }

    pub fn show(self, ui: &mut Ui) -> Option<PlatformPicked> {
        let t = Tokens::of(ui.ctx());
        let c = &t.colour;
        let mut out = None;
        let r = egui::Frame::new()
            .fill(c.raised)
            .stroke(egui::Stroke::new(1.0, c.line_strong))
            .corner_radius(f32::from(t.radius.card))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = t.space.small;
                heading(ui, &t, self.heading, false);
                for (i, p) in self.platforms.iter().enumerate() {
                    if radio(ui, &t, i == self.on, p, "") && i != self.on {
                        out = Some(PlatformPicked::Platform(i));
                    }
                }
                if let Some((words, note, compared)) = self.compare {
                    heading(ui, &t, words, true);
                    if radio(ui, &t, compared.is_none(), crate::words::NOTHING, "") {
                        out = Some(PlatformPicked::Compare(None));
                    }
                    for (i, p) in self.platforms.iter().enumerate() {
                        if i != self.on && radio(ui, &t, compared == Some(i), p, note) {
                            out = Some(PlatformPicked::Compare(Some(i)));
                        }
                    }
                }
            })
            .response;
        let words = self.heading.to_string();
        r.widget_info(|| WidgetInfo::labeled(WidgetType::Other, true, &words));
        out
    }
}
