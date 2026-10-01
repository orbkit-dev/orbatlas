//! What the UI tests share: atlas-ui over atlas-fake's recording in a kittest harness, and the
//! pointer and key helpers. The recording holds Sony's code as decompiled C and lives under
//! ~/.cache/orbatlas-spike; a test that finds it missing fails and says how to make it.
#![allow(dead_code)]

pub mod probe;

use atlas_fake::Fake;
use atlas_ui::AtlasUi;
use egui::{Event, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;

pub const SIZE: (f32, f32) = (1440.0, 900.0);

/// Somewhere on the page that is neither a popup nor a token: the functions list, below its row.
pub const OUTSIDE: Pos2 = Pos2::new(150.0, 600.0);

pub fn fake() -> Fake {
    Fake::load_spike().unwrap_or_else(|e| panic!("{e}"))
}

pub fn app() -> AtlasUi {
    AtlasUi::new(Box::new(fake()))
}

pub fn harness_of(app: AtlasUi) -> Harness<'static, AtlasUi> {
    harness_sized(app, SIZE)
}

/// A harness of another size: a tall one draws a long view whole, so every row is labelled.
pub fn harness_sized(app: AtlasUi, size: (f32, f32)) -> Harness<'static, AtlasUi> {
    let mut h = Harness::builder()
        .with_size(size)
        .wgpu()
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(2);
    h
}

pub fn harness() -> Harness<'static, AtlasUi> {
    harness_of(app())
}

pub fn has(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

pub fn right_click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click_secondary();
    h.run_steps(2);
}

/// A press and release of the primary button at `pos`.
pub fn press_at(h: &mut Harness<'_, AtlasUi>, pos: Pos2) {
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        });
    }
    h.run_steps(2);
}

pub fn shot(h: &mut Harness<'_, AtlasUi>, name: &str) {
    let dir = atlas_fake::spike_dir().join("shots");
    std::fs::create_dir_all(&dir).expect("the shots directory");
    let image = h.render().expect("wgpu renders the page");
    let path = dir.join(format!("{name}.png"));
    image.save(&path).expect("the shot is written");
    println!("shot: {}", path.display());
}
