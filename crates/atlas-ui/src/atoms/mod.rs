//! The redesign's atoms (docs/ui/redesign.md 5.2, 5.3; ATL-55.2): Tag, Badge, KeyHint and its
//! two-sided row, DiffLine, Button and Field; ATL-55.13: Check, the tick box, and Select, a choice of a few. Each takes plain data, draws from
//! [`crate::theme::Tokens`] alone and returns a response or what the person did; none of them
//! applies anything, and none names a type of atlas-api. Every one has an accessible label, which
//! is what the tests find it by.

pub mod badge;
pub mod button;
pub mod check;
pub mod diff_line;
pub mod field;
pub mod key_hint;
pub mod select;
pub mod tag;

pub use badge::Badge;
pub use button::{beside, Button, ButtonKind};
pub use check::Check;
pub use diff_line::{DiffLine, Mark};
pub use field::{Field, FieldAction, FieldOutput, Refusal};
pub use key_hint::{HintRow, KeyHint};
pub use select::Select;
pub use tag::Tag;

use egui::epaint::tessellator::path::rounded_rectangle;
use egui::epaint::CornerRadiusF32;
use egui::{Color32, Painter, Rect, Shape, Stroke};

use crate::theme::Line;

/// A rounded border, whole or in dashes (the boards' `1px solid` and `1px dashed`).
pub(crate) fn border(painter: &Painter, rect: Rect, radius: u8, colour: Color32, line: Line) {
    let stroke = Stroke::new(1.0, colour);
    // Half a point in, so the one-point line lies on whole pixels as the boards' borders do.
    let rect = rect.shrink(0.5);
    match line {
        Line::Solid => {
            painter.rect_stroke(rect, f32::from(radius), stroke, egui::StrokeKind::Middle);
        }
        Line::Dashed => {
            let mut path = Vec::new();
            rounded_rectangle(&mut path, rect, CornerRadiusF32::same(f32::from(radius)));
            if let Some(first) = path.first().copied() {
                path.push(first);
            }
            painter.extend(Shape::dashed_line(&path, stroke, 3.0, 3.0));
        }
    }
}
