//! ATL-55.2: the redesign's atoms, drawn by the gallery from hand-written view models (no project,
//! no recording), one snapshot per atom with every state of it (tests/snapshots/). `cargo xtask
//! screenshots` writes them; every other run holds the committed images to what the gallery
//! draws, pixel for pixel. The atoms are found by their labels, return what the person did and
//! keep what is typed under the caller's id; the modules of the redesign name no atlas-api type
//! and no colour of their own. Every check with its control.

mod support;

use std::path::{Path, PathBuf};

use atlas_ui::atoms::{Field, FieldAction, HintRow, Refusal};
use atlas_ui::gallery::{prepare, sized, SECTIONS};
use atlas_ui::theme::Tokens;
use egui::accesskit::Role;
use egui::Id;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use support::images;

/// Set to `write` by `cargo xtask screenshots`: the images are written, not compared.
const WRITE: &str = "ORBATLAS_SCREENSHOTS";

fn snapshots() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots")
}

/// A section of the gallery alone, at its size, over the boards' tokens.
fn harness_of(name: &str) -> Harness<'static> {
    let s = SECTIONS
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no section {name}"));
    // The fonts are the context's from the frame after they are set: the first frame sets them.
    let mut fresh = true;
    let mut h = Harness::builder()
        .with_size((s.width + 64.0, 2000.0))
        .wgpu()
        .build_ui(move |ui| {
            if std::mem::take(&mut fresh) {
                prepare(ui.ctx());
                return;
            }
            // The harness's own margin, under the page too.
            let bg = Tokens::of(ui.ctx()).colour.bg;
            let all = ui.ctx().content_rect();
            ui.ctx()
                .layer_painter(egui::LayerId::background())
                .rect_filled(all, 0.0, bg);
            sized(ui, s);
        });
    h.run_steps(2);
    h.fit_contents();
    h.run_steps(2);
    h
}

/// Every section drawn now, by its name, as its PNG's bytes.
fn drawn() -> Vec<(String, Vec<u8>)> {
    SECTIONS
        .iter()
        .map(|s| {
            let mut h = harness_of(s.name);
            let image = h.render().expect("wgpu renders the section");
            (s.name.to_string(), images::png(&image))
        })
        .collect()
}

/// The committed snapshots are what the gallery draws, one per atom, and nothing else is there.
/// The controls: the same images with one removed, one replaced by another's and one added each
/// fail.
#[test]
fn the_gallery_s_snapshots_are_what_it_draws() {
    let shots = drawn();
    if std::env::var(WRITE).as_deref() == Ok("write") {
        images::write(&snapshots(), &shots);
    }
    let shots: Vec<(String, image::RgbImage)> = shots
        .into_iter()
        .map(|(n, png)| (n, images::rgb_of(&png)))
        .collect();
    let found = images::differences(&shots, &snapshots(), "snapshots");
    assert!(
        found.is_empty(),
        "tests/snapshots/ is not what the gallery draws (cargo xtask screenshots writes it):\n{}",
        found.join("\n")
    );
    images::controls(&shots, &snapshots(), "snapshots");
}

fn has<S>(h: &Harness<'_, S>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// Every state of every atom is found by the words it shows: the three kinds, the two badges, a
/// key and a menu's row, a line of a difference with its sign, a field by its label with its
/// value, a refusal and its fixes. The control: words no section draws are not found.
#[test]
fn every_atom_is_found_by_its_words() {
    let found = [
        ("tag", &["measured", "FreeBSD", "you", "amber"][..]),
        (
            "badge",
            &[
                "goes to the header",
                "for reading only",
                "a name here goes to the header",
            ][..],
        ),
        (
            "key-hint",
            &["Enter", "Ctrl+K", "Follow it", "Take the name away"][..],
        ),
        (
            "diff-line",
            &[
                "- int sceTinyTakesMode();",
                "+ int sceTinyTakesMode(int mode);",
                "int sceTinyTakesPath(const char *path);",
            ][..],
        ),
        ("button", &["Undo my edit", "Use uint64_t"][..]),
        (
            "field",
            &[
                "Not a C name: it cannot start with a digit.",
                "Split at +12 first",
            ][..],
        ),
    ];
    for (name, labels) in found {
        let h = harness_of(name);
        for label in labels {
            assert!(has(&h, label), "{name}: {label:?} is not found");
        }
        assert!(
            !has(&h, "sceTinyNothing"),
            "{name}: words never drawn are found"
        );
    }
    let h = harness_of("field");
    let value = h
        .query_all_by_role_and_label(Role::TextInput, "size")
        .next()
        .and_then(|n| n.value());
    assert_eq!(value.as_deref(), Some("32"));
    assert!(h
        .query_all_by_role_and_label(Role::TextInput, "count")
        .next()
        .is_none());
}

/// A field drawn over `value`, with `refusal`, keyed by `id`; what it returned, every frame.
struct Form {
    id: Id,
    value: String,
    refused: bool,
    actions: Vec<FieldAction>,
}

fn form(value: &str, refused: bool) -> Harness<'static, Form> {
    let state = Form {
        id: Id::new("test.field"),
        value: value.into(),
        refused,
        actions: vec![],
    };
    let mut h = Harness::builder().with_size((560.0, 200.0)).build_ui_state(
        |ui, f: &mut Form| {
            let refusal = f.refused.then_some(Refusal {
                text: "uint32_t is 4 bytes. The code reads 8 here.",
                fixes: &["Use uint64_t", "Split at +12 first"],
            });
            let out = Field::new(f.id, "type", &f.value).refusal(refusal).show(ui);
            f.actions.extend(out.action);
        },
        state,
    );
    h.run_steps(2);
    h
}

/// A refusal sits under its field, and its fixes return which one was chosen; the field applies
/// none. The control: the same field not refused draws neither the words nor the fixes.
#[test]
fn a_refused_field_says_why_under_it_and_returns_the_fix_chosen() {
    let mut h = form("uint32_t", true);
    let input = h
        .query_all_by_role_and_label(Role::TextInput, "type")
        .next()
        .expect("the input")
        .rect();
    let why = h
        .get_by_label("uint32_t is 4 bytes. The code reads 8 here.")
        .rect();
    assert!(
        why.top() >= input.bottom(),
        "the refusal is under its input"
    );
    assert!(
        (why.left() - input.left()).abs() < 1.0,
        "and lined up with it: {why:?} {input:?}"
    );
    h.get_by_label("Split at +12 first").click();
    h.run_steps(2);
    assert_eq!(h.state().actions, vec![FieldAction::Fix(1)]);
    assert_eq!(h.state().value, "uint32_t", "the field applies nothing");

    let h = form("uint32_t", false);
    assert!(!has(&h, "uint32_t is 4 bytes. The code reads 8 here."));
    assert!(!has(&h, "Use uint64_t"));
}

/// What is typed is kept under the caller's id and returned as typed; Enter returns it submitted;
/// a new value from the view model wins over it. The controls: another id keeps nothing typed,
/// and the value unchanged keeps the typing.
#[test]
fn typed_text_is_kept_under_the_caller_s_id_until_the_value_changes() {
    let value = |h: &Harness<'_, Form>| {
        h.query_all_by_role_and_label(Role::TextInput, "type")
            .next()
            .and_then(|n| n.value())
    };
    let mut h = form("int", false);
    h.get_by_role_and_label(Role::TextInput, "type").focus();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, "type")
        .type_text("32_t");
    h.run_steps(2);
    assert_eq!(value(&h).as_deref(), Some("int32_t"));
    assert_eq!(
        h.state().actions.last(),
        Some(&FieldAction::Edited("int32_t".into()))
    );
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(
        h.state().actions.last(),
        Some(&FieldAction::Submitted("int32_t".into()))
    );
    // The value unchanged: the typing stays.
    h.run_steps(2);
    assert_eq!(value(&h).as_deref(), Some("int32_t"));
    // Another id: nothing typed under it.
    h.state_mut().id = Id::new("test.other");
    h.run_steps(2);
    assert_eq!(value(&h).as_deref(), Some("int"));
    // Back to the first, its typing is still there; a new value from the view model wins.
    h.state_mut().id = Id::new("test.field");
    h.run_steps(2);
    assert_eq!(value(&h).as_deref(), Some("int32_t"));
    h.state_mut().value = "uint64_t".into();
    h.run_steps(2);
    assert_eq!(value(&h).as_deref(), Some("uint64_t"));
}

/// A menu's row that cannot be chosen says why and is not clicked; one that can is. The control
/// is the row that can.
#[test]
fn a_row_not_to_be_chosen_says_why_and_is_not_clicked() {
    let mut h = Harness::builder().with_size((400.0, 120.0)).build_ui_state(
        |ui, clicked: &mut Vec<&'static str>| {
            if ui.add(HintRow::new("Follow it").hint("Enter")).clicked() {
                clicked.push("Follow it");
            }
            if ui
                .add(HintRow::new("Take the name away").disabled("it has none"))
                .clicked()
            {
                clicked.push("Take the name away");
            }
        },
        Vec::new(),
    );
    h.run_steps(2);
    h.get_by_label("Take the name away").click();
    h.run_steps(2);
    assert!(h.state().is_empty(), "a disabled row was clicked");
    h.get_by_label("Follow it").click();
    h.run_steps(2);
    assert_eq!(h.state(), &vec!["Follow it"]);
}

// ---- what the redesign's modules may name.

/// The redesign's modules: the atoms, the blocks (ATL-55.3), the gallery and the theme's tokens.
fn redesign_sources() -> Vec<(PathBuf, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("theme/tokens.rs")];
    for dir in ["atoms", "blocks", "gallery"] {
        let mut more: Vec<PathBuf> = std::fs::read_dir(src.join(dir))
            .unwrap_or_else(|e| panic!("src/{dir}: {e}"))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "rs"))
            .collect();
        more.sort();
        files.extend(more);
    }
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?}: {e}"));
            (p, text)
        })
        .collect()
}

/// What in `text` the redesign's modules may not hold: a type of atlas-api (a block takes plain
/// data, 5.1), or a colour of its own (5.3 rule 5: colours come from the theme's tokens, which
/// alone write them).
fn forbidden(path: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.contains("atlas_api") {
            found.push(format!("{}:{}: names atlas_api", path.display(), i + 1));
        }
        let colour = [
            "Color32::from_rgb",
            "Color32::from_hex",
            "from_rgba_unmultiplied",
            "hex(0x",
        ]
        .iter()
        .any(|c| line.contains(c));
        if colour && !path.ends_with("theme/tokens.rs") {
            found.push(format!("{}:{}: a colour of its own", path.display(), i + 1));
        }
    }
    found
}

/// The atoms, the gallery and the tokens name no atlas-api type, and only the tokens write a
/// colour. The controls: a line naming atlas_api, and a colour written in an atom, are found.
#[test]
fn the_redesign_s_modules_name_no_api_type_and_no_colour_of_their_own() {
    let sources = redesign_sources();
    assert!(sources.len() >= 8, "{} files", sources.len());
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(p, text)| forbidden(p, text))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));

    let atom = Path::new("src/atoms/tag.rs");
    assert_eq!(forbidden(atom, "use atlas_api::Source;").len(), 1);
    assert_eq!(
        forbidden(atom, "let c = egui::Color32::from_rgb(1, 2, 3);").len(),
        1
    );
    assert!(forbidden(Path::new("src/theme/tokens.rs"), "bg: hex(0x10161d),").is_empty());
}
