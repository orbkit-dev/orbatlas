//! TypeCard: what a type of the C is, as the decompiler is told it (ATL-23): a structure's fields
//! at their offsets, a typedef's chain, an enum's values, and where it came from. A field's card is
//! its structure's, the field marked. Each type it names is a link. It never takes the keyboard.

use egui::{Align, Id, Layout, Order, Pos2, RichText};

use atlas_api::{Refusal, TypeCard, TypeShape};

use super::pill::badge;
use crate::theme::{bold, Theme};

pub const TYPE_CARD_WIDTH: f32 = 520.0;

/// What the pointer did on a type card: where it was drawn, and the type a link opens.
pub struct TypeCardResponse {
    pub rect: egui::Rect,
    pub link: Option<String>,
    /// Edit structure clicked (ATL-42): the kind of structure the card is, which the Structures
    /// view opens at.
    pub edit: Option<crate::StructureKind>,
}

/// The kind of structure a card is, where the Structures view edits it (ATL-42): one of the
/// image's annotations/, or an API structure of names/; `None` for any other type.
pub fn editable(card: &TypeCard) -> Option<crate::StructureKind> {
    if card.shape != TypeShape::Structure {
        return None;
    }
    if card.from.contains("annotations/") {
        Some(crate::StructureKind::Image)
    } else if card.from.contains("names/") {
        Some(crate::StructureKind::Api)
    } else {
        None
    }
}

/// The words of the card's Edit structure button.
pub const EDIT_STRUCTURE: &str = "Edit structure";

/// The words of a field's line, as the card heads it: `field <name> of <structure>`.
pub fn field_head(name: &str, structure: &str) -> String {
    format!("field {name} of {structure}")
}

/// The words of a field's row: `<name>:`.
pub fn field_row(name: &str) -> String {
    format!("{name}:")
}

/// The words of a card's source line: `from <where>`.
pub fn from_line(from: &str) -> String {
    format!("from {from}")
}

fn shape_word(s: TypeShape) -> &'static str {
    match s {
        TypeShape::Structure => "structure",
        TypeShape::Typedef => "typedef",
        TypeShape::Enum => "enum",
        TypeShape::Opaque => "opaque",
        TypeShape::Base => "the decompiler's own",
        TypeShape::Unknown => "not described",
    }
}

fn bytes(n: u64) -> String {
    if n == 1 {
        "1 byte".into()
    } else {
        format!("{n} bytes")
    }
}

/// The card at `pos`, in the foreground; `field`, a field's name and offset, marks one of a
/// structure's fields.
pub fn type_card(
    ctx: &egui::Context,
    t: &Theme,
    id: Id,
    pos: Pos2,
    card: &Result<TypeCard, Refusal>,
    field: Option<&(String, u64)>,
) -> TypeCardResponse {
    let mut link = None;
    let mut edit = None;
    let r = egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(pos)
        .interactable(true)
        .show(ctx, |ui| {
            t.popup_frame().show(ui, |ui| {
                ui.set_width(TYPE_CARD_WIDTH);
                ui.spacing_mut().item_spacing.y = t.gap;
                match card {
                    Ok(card) => {
                        link = body(ui, t, card, field);
                        if let Some(kind) = editable(card) {
                            let words = match kind {
                                crate::StructureKind::Image => {
                                    "in Structures, this image's · for reading only"
                                }
                                crate::StructureKind::Api => {
                                    "in Structures, API · goes to the header"
                                }
                            };
                            if ui.button(EDIT_STRUCTURE).on_hover_text(words).clicked() {
                                edit = Some(kind);
                            }
                        }
                    }
                    Err(r) => {
                        ui.label(RichText::new(crate::words::refusal(r)).color(t.red));
                    }
                }
            });
        })
        .response;
    TypeCardResponse {
        rect: r.rect,
        link,
        edit,
    }
}

/// A link to the type `to`, drawn as `text`: whether it was clicked.
fn link_to(ui: &mut egui::Ui, t: &Theme, text: &str, to: Option<&String>) -> bool {
    match to {
        // A button without a frame, underlined as a link: the C's own tokens are labels, so a
        // card's link is told from them by its role.
        Some(_) => ui
            .add(
                egui::Button::new(
                    RichText::new(text)
                        .font(t.mono(t.text))
                        .color(t.teal)
                        .underline(),
                )
                .frame(false),
            )
            .clicked(),
        None => {
            ui.label(RichText::new(text).font(t.mono(t.text)).color(t.teal));
            false
        }
    }
}

fn body(
    ui: &mut egui::Ui,
    t: &Theme,
    card: &TypeCard,
    field: Option<&(String, u64)>,
) -> Option<String> {
    let mut link = None;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&card.name)
                .font(t.mono(13.0))
                .family(bold())
                .color(t.bright),
        );
        if let Some(size) = card.size {
            ui.label(RichText::new(bytes(size)).size(t.small).color(t.muted));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            badge(ui, t, shape_word(card.shape));
        });
    });
    // A field's own line first: what it is, where, and its type.
    if let Some((name, offset)) = field {
        ui.label(
            RichText::new(field_head(name, &card.name))
                .family(bold())
                .color(t.green),
        );
        match card.field(*offset, name) {
            Some(f) => {
                ui.horizontal_wrapped(|ui| {
                    if link_to(ui, t, &f.ty, f.link.as_ref()) {
                        link = f.link.clone();
                    }
                    ui.label(
                        RichText::new(format!("at +{:#x} · {}", f.offset, bytes(f.size)))
                            .color(t.soft),
                    );
                    if let Some(s) = &f.spelled {
                        ui.label(RichText::new(format!("spelled {s}")).color(t.dim));
                    }
                });
            }
            None => {
                ui.label(
                    RichText::new(format!(
                        "{} describes no field {name} at +{offset:#x}",
                        card.name
                    ))
                    .color(t.amber),
                );
            }
        }
        ui.separator();
    }
    match card.shape {
        TypeShape::Structure => {
            egui::Grid::new("type-card-fields")
                .num_columns(4)
                .spacing([12.0, 2.0])
                .show(ui, |ui| {
                    for f in &card.fields {
                        let marked = field.is_some_and(|(n, o)| *n == f.name && *o == f.offset);
                        let colour = if marked { t.green } else { t.dim };
                        ui.label(
                            RichText::new(format!("+{:#x}", f.offset))
                                .font(t.mono(t.small))
                                .color(colour),
                        );
                        ui.label(
                            RichText::new(field_row(&f.name))
                                .font(t.mono(t.text))
                                .color(if marked { t.green } else { t.bright }),
                        );
                        ui.horizontal(|ui| {
                            if link_to(ui, t, &f.ty, f.link.as_ref()) {
                                link = f.link.clone();
                            }
                            if let Some(s) = &f.spelled {
                                ui.label(RichText::new(format!("({s})")).color(t.dim));
                            }
                        });
                        ui.label(RichText::new(bytes(f.size)).size(t.small).color(t.muted));
                        ui.end_row();
                    }
                });
        }
        TypeShape::Typedef => {
            for s in &card.chain {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&s.name).font(t.mono(t.text)).color(t.bright));
                    ui.label(RichText::new("→").color(t.muted));
                    let to = atlas_api::type_link(&s.to);
                    if link_to(ui, t, &s.to, to.as_ref()) {
                        link = to;
                    }
                });
            }
            if let Some(base) = &card.base {
                ui.label(
                    RichText::new(format!("base type {base}"))
                        .size(t.small)
                        .color(t.muted),
                );
            }
        }
        TypeShape::Enum => {
            egui::Grid::new("type-card-values")
                .num_columns(2)
                .spacing([12.0, 2.0])
                .show(ui, |ui| {
                    for v in &card.values {
                        ui.label(RichText::new(&v.name).font(t.mono(t.text)).color(t.bright));
                        ui.label(RichText::new(v.value.to_string()).color(t.soft));
                        ui.end_row();
                    }
                });
        }
        TypeShape::Opaque => {
            if let Some(why) = &card.why {
                ui.add(
                    egui::Label::new(RichText::new(crate::words::plain(why)).color(t.amber)).wrap(),
                );
            }
        }
        TypeShape::Base | TypeShape::Unknown => {}
    }
    // Where it comes from, wrapped: a header's path and line can be long.
    let colour = match card.shape {
        TypeShape::Unknown => t.red,
        TypeShape::Base | TypeShape::Opaque => t.amber,
        _ => t.teal,
    };
    ui.add(
        egui::Label::new(RichText::new(crate::words::plain(&from_line(&card.from))).color(colour))
            .wrap(),
    );
    ui.separator();
    ui.label(
        RichText::new("click a type · its card · the pointer away · close")
            .size(t.small)
            .color(t.dim),
    );
    link
}
