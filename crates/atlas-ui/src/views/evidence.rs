//! The evidence column (board `Main`, ATL-55.6 restyled): what bears on the step the card shows,
//! one entry each: who says so, what, and where it comes from; nothing else (ATL-55.12b: the facts
//! of the code open from their line over the C, and what the token selected rests on is said
//! under the C, [`facts_list`] and [`token_said`]).

use egui::{RichText, Ui};

use atlas_api::{Atlas, EvidenceEntry, StepAt, Where};

use super::step_model;
use crate::theme::Tokens;
use crate::Selection;

/// The column's title, and what it is for.
pub const TITLE: &str = "Evidence";
pub fn for_step(step: &str) -> String {
    format!("for this step: {step}")
}
/// The note under the entries.
pub const ONLY: &str = "Only what bears on this step. Click an entry to jump to its line or page.";
/// What it says where nothing bears on the step.
pub const NOTHING: &str = "nothing bears on this step";

/// The accessible name of the facts' line over the C, which opens their list under it
/// (ATL-55.12b: moved out of the evidence column, which board `Main` keeps to the step).
pub const FACTS: &str = "Facts of its code";

pub fn evidence(ui: &mut Ui, _t: &Tokens, atlas: &dyn Atlas, sel: &mut Selection) {
    let tk = Tokens::of(ui.ctx());
    let Some(f) = sel.function.clone() else {
        crate::views::quiet(ui, "choose a function");
        return;
    };
    let f = &f;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = tk.space.card_gap;
            let steps = atlas.steps(atlas.revision(), f).ok();
            // ATL-55.4: the step the card shows, else the one jumped to, else the current.
            let shown = steps.as_ref().and_then(|steps| {
                sel.shown_step
                    .as_ref()
                    .filter(|(g, _)| g == f)
                    .map(|(_, i)| *i)
                    .or(sel.step)
                    .or(steps.current)
                    .filter(|i| *i < steps.steps.len())
            });
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = tk.space.tight;
                ui.label(
                    RichText::new(TITLE)
                        .font(tk.bold_in(ui.ctx(), tk.text.body))
                        .color(tk.colour.bright),
                );
                if let (Some(steps), Some(i)) = (&steps, shown) {
                    ui.label(
                        RichText::new(for_step(&crate::words::step(&steps.steps[i])))
                            .font(tk.font(tk.text.small))
                            .color(tk.colour.teal),
                    );
                }
            });
            if let Some(i) = shown {
                let at = StepAt {
                    function: f.clone(),
                    step: i,
                };
                match atlas.step_evidence(atlas.revision(), &at) {
                    Ok(entries) => evidence_blocks(ui, atlas, sel, &entries),
                    Err(r) => {
                        crate::views::unread(ui, &r);
                    }
                }
            }
            ui.add(
                egui::Label::new(
                    RichText::new(ONLY)
                        .font(tk.font(tk.text.small))
                        .color(tk.colour.muted),
                )
                .wrap(),
            );
        });
}

/// Every fact of the function's code (the summary, ATL-30), each going to the line it is seen
/// on, or reading the function it names as a call followed is: what the facts' line over the C
/// opens.
pub fn facts_list(ui: &mut Ui, atlas: &dyn Atlas, sel: &mut Selection, f: &atlas_api::FunctionId) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let Ok(s) = atlas.summary(atlas.revision(), f) else {
        return;
    };
    if f.function.starts_with("fn_") {
        if let Ok(i) = atlas.internal(atlas.revision(), f) {
            if let Some(d) = &i.description {
                super::annotate::description(ui, d);
            }
        }
    }
    if let Some(d) = &s.demangled {
        ui.label(d);
    }
    if s.sections.iter().all(|x| x.entries.is_empty()) && s.same.is_none() {
        return;
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = tk.space.tight;
        if let Some(same) = &s.same {
            same_code(ui, same, sel);
        }
        for section in &s.sections {
            for e in &section.entries {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = tk.space.small;
                    ui.label(
                        RichText::new(crate::words::summary_section(section.kind))
                            .font(tk.font(tk.text.small))
                            .color(c.muted),
                    );
                    let text = RichText::new(&e.text).font(tk.font(tk.text.small));
                    let r = match e.line.or(e.function.as_ref().map(|_| 0)) {
                        Some(_) => {
                            ui.add(egui::Label::new(text.color(c.teal)).sense(egui::Sense::click()))
                        }
                        None => ui.label(text.color(c.bright)),
                    };
                    // Labelled apart from the C's tokens of the same text.
                    let label = format!("summary: {}", e.text);
                    r.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                    });
                    if r.clicked() {
                        if let Some(g) = &e.function {
                            sel.follow = Some(g.clone());
                        } else if let Some(line) = e.line {
                            sel.scroll = Some(line);
                            sel.token = Some(atlas_api::TokenAt {
                                function: f.clone(),
                                line,
                                token: 0,
                            });
                        }
                    }
                    if !e.detail.is_empty() {
                        ui.label(
                            RichText::new(crate::words::plain(&e.detail))
                                .font(tk.font(tk.text.small))
                                .color(c.soft),
                        );
                    }
                });
            }
        }
    });
}

/// ATL-100.7 (decision-31): each known function with the same code, its level, and below
/// identical each reference that differs; a click on one whose library the project measures reads
/// its code as a call followed is. Evidence, never a name: nothing here names the function.
fn same_code(ui: &mut Ui, same: &atlas_api::SameCode, sel: &mut Selection) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let small = |t: &str| RichText::new(t).font(tk.font(tk.text.small));
    for m in &same.same {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = tk.space.small;
            ui.label(small(crate::words::SAME_CODE).color(c.muted))
                .on_hover_text(crate::words::NOT_A_NAME);
            let words = crate::words::same_as(m);
            let r = match &m.opens {
                Some(_) => ui
                    .add(egui::Label::new(small(&words).color(c.teal)).sense(egui::Sense::click())),
                None => ui.label(small(&words).color(c.bright)),
            };
            let label = format!("same code: {words}");
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
            if r.clicked() {
                if let Some(g) = &m.opens {
                    sel.follow = Some(g.clone());
                }
            }
            ui.label(small(crate::words::same_level(m.level)).color(c.soft))
                .on_hover_text(crate::words::same_level_hover(m.level));
        });
        for d in &m.differs {
            ui.add(
                egui::Label::new(
                    small(&format!("  {}", crate::words::same_difference(d))).color(c.amber),
                )
                .wrap(),
            );
        }
    }
    for rest in crate::words::same_code_rest(same) {
        ui.add(egui::Label::new(small(&rest).color(c.soft)).wrap());
    }
}

/// The line of `code` an address is seen on: the line printing that instruction, else the
/// nearest line that prints one.
pub fn line_of(code: &atlas_api::FunctionC, address: u64) -> Option<usize> {
    code.lines
        .iter()
        .position(|l| l.addresses.contains(&address))
        .or_else(|| {
            // The nearest line that prints an instruction.
            code.lines
                .iter()
                .enumerate()
                .filter_map(|(i, l)| {
                    let d = l.addresses.iter().map(|a| a.abs_diff(address)).min()?;
                    Some((d, i))
                })
                .min()
                .map(|(_, i)| i)
        })
}

/// What clicking an entry's place does: the line of the C it is seen on, scrolled to and
/// selected; FreeBSD's page, opened in the evidence's place. `None` where the place is no jump
/// (another module's code, a console's log).
fn jump_of(at: &Where, code: Option<&atlas_api::FunctionC>) -> Option<Jump> {
    match at {
        Where::Code { address, .. } => line_of(code?, *address).map(Jump::Line),
        Where::Page { page, .. } if !page.section.is_empty() => Some(Jump::Page(page.clone())),
        Where::Site { opens: Some(f), .. } => Some(Jump::Function(f.clone())),
        _ => None,
    }
}

enum Jump {
    Line(usize),
    Page(atlas_api::PageId),
    /// Another function's code, read as a call followed is (a caller's site).
    Function(atlas_api::FunctionId),
}

/// How many of an entry's places are listed, each its own line; the rest are counted.
pub const PLACES: usize = 4;

/// The accessible label of an entry's place, apart from the C's tokens of the same text.
pub fn place_label(text: &str) -> String {
    format!("evidence: {text}")
}

/// The evidence of a step, one entry each (board `Main`): who says so, as its kind's word and
/// colour; the fact, in one sentence; and where it is seen, which goes there when clicked: the
/// line of the C, or FreeBSD's page. All it rests on is on hover.
pub fn evidence_blocks(
    ui: &mut Ui,
    atlas: &dyn Atlas,
    sel: &mut Selection,
    entries: &[EvidenceEntry],
) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    if entries.is_empty() {
        ui.label(
            RichText::new(NOTHING)
                .font(tk.font(tk.text.small))
                .color(c.muted),
        );
        return;
    }
    let code = sel
        .function
        .as_ref()
        .and_then(|f| atlas.function_c(atlas.revision(), f).ok());
    let sentences = crate::words::entries(entries);
    for (e, text) in entries.iter().zip(sentences) {
        let r = egui::Frame::new()
            .fill(c.bg)
            .stroke(egui::Stroke::new(1.0, c.line))
            .corner_radius(tk.radius.frame)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = tk.space.tight;
                if let Some(o) = e.origin {
                    let kind = step_model::kind_of(o);
                    let look = tk.source(kind);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = tk.space.small;
                        ui.label(
                            RichText::new(kind.words())
                                .font(tk.font(tk.text.small))
                                .color(tk.tone(look.tone)),
                        );
                        // Board StepVariants: the proposal not picked stays, marked so.
                        if matches!(
                            e.fact,
                            atlas_api::Fact::Suggestion {
                                chosen: Some(false),
                                ..
                            }
                        ) {
                            ui.label(
                                RichText::new(crate::words::NOT_CHOSEN)
                                    .font(tk.font(tk.text.small))
                                    .color(c.muted),
                            );
                        }
                    });
                }
                ui.add(
                    egui::Label::new(RichText::new(text).font(tk.font(tk.text.small)).color(c.fg))
                        .wrap(),
                );
                // Several places are a short list, each its own jump (ATL-55.12b); a count of
                // values names its steps.
                let places: Vec<(String, Option<Jump>)> = match &e.fact {
                    atlas_api::Fact::Sourced { .. } => {
                        vec![(crate::words::entry_place(e), None)]
                    }
                    _ => {
                        let mut seen: Vec<String> = Vec::new();
                        let mut out = Vec::new();
                        for w in &e.at {
                            let p = crate::words::place(w);
                            if !seen.contains(&p) {
                                seen.push(p.clone());
                                out.push((p, jump_of(w, code.as_ref())));
                            }
                        }
                        if out.len() > PLACES {
                            let more = out.len() - PLACES + 1;
                            out.truncate(PLACES - 1);
                            out.push((format!("and {more} more"), None));
                        }
                        out
                    }
                };
                for (place, jump) in places.into_iter().filter(|(p, _)| !p.is_empty()) {
                    let shown = RichText::new(&place).font(tk.font(tk.text.small));
                    let r = match &jump {
                        Some(_) => ui.add(
                            egui::Label::new(shown.color(c.teal).underline())
                                .wrap()
                                .sense(egui::Sense::click()),
                        ),
                        None => ui.add(egui::Label::new(shown.color(c.muted)).wrap()),
                    };
                    if jump.is_some() {
                        let label = place_label(&place);
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label)
                        });
                    }
                    if r.clicked() {
                        match jump {
                            Some(Jump::Line(line)) => {
                                if let Some(f) = sel.function.clone() {
                                    sel.scroll = Some(line);
                                    sel.token = Some(atlas_api::TokenAt {
                                        function: f,
                                        line,
                                        token: 0,
                                    });
                                }
                            }
                            Some(Jump::Page(page)) => sel.page = Some(page),
                            Some(Jump::Function(f)) => sel.follow = Some(f),
                            None => {}
                        }
                    }
                }
            })
            .response;
        if !e.precise.is_empty() {
            r.on_hover_text(crate::words::precise(&e.precise));
        }
    }
}

/// What the token selected in the C rests on, as the C marks it, one line under the C
/// (ATL-55.12b: moved from the evidence column; the function's own is the C's prototype comment).
/// Nothing where no token is selected, or it rests on nothing the C marks.
pub fn token_said(ui: &mut Ui, code: &atlas_api::FunctionC, sel: &Selection) {
    let tk = Tokens::of(ui.ctx());
    let c = &tk.colour;
    let Some(tok) = sel
        .token
        .as_ref()
        .filter(|at| at.function == code.function)
        .and_then(|at| code.lines.get(at.line)?.tokens.get(at.token))
    else {
        return;
    };
    let Some(s) = &tok.said else { return };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = tk.space.small;
        ui.label(
            RichText::new(&tok.text)
                .font(tk.font(tk.text.small))
                .color(c.bright),
        );
        ui.label(
            RichText::new(&s.mark)
                .font(tk.font(tk.text.small))
                .color(said(c, &s.kind)),
        );
        ui.label(
            RichText::new(crate::words::plain(&s.words))
                .font(tk.font(tk.text.small))
                .color(c.soft),
        )
        .on_hover_text(crate::words::precise(&s.words));
    });
}

/// A mark's colour by what it rests on (●, ◐, ◑, ◌, ○): a name of names/ green, libc's or a
/// wrapper's teal, a measurement or a guess amber, anything else muted.
fn said(c: &crate::theme::tokens::Colours, kind: &str) -> egui::Color32 {
    match kind {
        "names" => c.green,
        "libc" | "wrapper" => c.teal,
        "measured" | "libc_unchecked" | "guess" => c.amber,
        _ => c.muted,
    }
}
