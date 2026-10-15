//! egui's id clashes as a test finds them: two controls given one id in a frame are drawn with a
//! warning over them (`First use of widget ID …`, `Second use …`, `Double use …`), painted as
//! text on the frame's shapes; each such text the last frame drew. The warning is drawn only
//! while egui's `warn_on_id_clash` is on (with debug assertions, as the tests build): off, this
//! fails, never finds nothing.

use egui::epaint::Shape;
use egui_kittest::Harness;

/// The id clashes the last frame of `h` drew, by egui's own words.
pub fn id_clashes<S>(h: &Harness<'_, S>) -> Vec<String> {
    assert!(
        h.ctx.options(|o| o.warn_on_id_clash),
        "egui does not warn of id clashes here: the tests build with debug assertions"
    );
    fn texts(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) => out.push(t.galley.text().to_string()),
            Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for s in &h.output().shapes {
        texts(&s.shape, &mut out);
    }
    out.retain(|t| t.contains(" use of ") && t.contains(" ID "));
    out
}
