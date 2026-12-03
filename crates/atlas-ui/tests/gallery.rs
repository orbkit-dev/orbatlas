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
        ("tag", &["measured", "FreeBSD", "you", "model", "amber"][..]),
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
        // ATL-55.4: each state of the step card, the list and the result, by their words.
        (
            "step-card",
            &[
                "next step: What is argument 1?",
                "proposed: const char *path",
                "FreeBSD",
                "- int32_t sceTinyTakesPath();",
                "+ int32_t sceTinyTakesPath(const char *path);",
                "Accept const char *path",
                "Skip for now",
            ][..],
        ),
        (
            "step-card-no-proposal",
            &[
                "required here",
                "needs a name and a source",
                "Set argument 2",
            ][..],
        ),
        (
            "step-card-disagree",
            &["pick const char *path", "pick char *path", "recommended"][..],
        ),
        (
            "step-card-skipped",
            &[
                "next step: Not ready yet",
                "Go to argument 2",
                "Leave it for later",
            ][..],
        ),
        (
            "step-card-no-measurement",
            &[
                "Measure it on the console",
                "Park and open the next function",
                "Settle as 1 argument",
            ][..],
        ),
        (
            "step-card-refused",
            &[
                "What you typed stays in the field.",
                "The result is unchanged.",
                "Nothing was saved.",
                "Use 2",
            ][..],
        ),
        (
            "step-card-unnamed",
            &[
                "Accept sceTinyTakesMode",
                "Not this one: it hashes to a different code.",
            ][..],
        ),
        (
            "step-list",
            &["All steps", "step argument 2", "step ready"][..],
        ),
        (
            "result-panel",
            &[
                "result: libSceTiny.h, exactly what orbsdk gets",
                "✓ Matches everything you entered",
            ][..],
        ),
        (
            "shell",
            &[
                "Functions",
                "Module state",
                "libSceTiny · PS4 11.00",
                "all saved",
                "1 unsaved edit",
                "Save",
                "Ctrl+K: anything else",
                "Show the function list",
                "Hide the function list",
                "libSceTiny · 3 your move",
                "evidence for this step",
                "evidence for this step, a panel that edits floating over it",
            ][..],
        ),
        (
            "queue",
            &[
                "Show the functions of",
                "set: tiny",
                "library: libSceTiny",
                "Find a function or NID",
                "Conflicts",
                "Your move",
                "Later",
                "Ready",
                "Not yours",
                "sceTinyTakesPath",
                "left: a name, then everything",
                "needs a console run",
                "1 argument entered, the code reads 2",
                "No function in libSceTiny matches \"mmpa\".",
            ][..],
        ),
        // ATL-55.9: the blocks of Structures, Constants and Module state.
        ("byte-map", &["byte +0", "byte +17"][..]),
        ("field-table", &["field +0x00", "field +0x10"][..]),
        (
            "evidence-column",
            &[
                "sceTinyTakesPath reads 4 bytes at +0x00",
                "No code reads or writes these bytes yet.",
            ][..],
        ),
        (
            "choice-cards",
            &[
                "answer: Opaque",
                "typedef struct TinyObject TinyObject;",
                "two of its fields would overlap nothing",
                "answer: One structure",
            ][..],
        ),
        (
            "edit-panel-family",
            &[
                "A family from FreeBSD",
                "CLOCK_MONOTONIC_FAST",
                "no name in this header",
                "Use this family",
                "libSceTiny.h gets",
            ][..],
        ),
        // ATL-55.10: the blocks of Project, Header and Review.
        (
            "job-row",
            &[
                "In the store, not measured yet. Nothing can be named until it is.",
                "Measuring… its functions appear here when it finishes.",
                "2 of 3 files made",
                "Adding PS4 9.00",
                "Regenerate measurements",
                "Measurements are current. Nothing you entered was changed.",
            ][..],
        ),
        (
            "tally-table",
            &[
                "Work on tiny",
                "Open libSceTiny",
                "your move",
                "not yours",
                "61",
            ][..],
        ),
        (
            "info-card",
            &[
                "Pick up where you left off",
                "int32_t sceTinyTakesMode(int32_t mode);",
                "Go to its next step: argument count",
                "Copy the summary",
                "show the checker's own message",
            ][..],
        ),
        (
            "item-list",
            &[
                "declaration sceTinyTakesMode",
                "and 2 more declarations",
                "function sceTinyNoSuchFunction (added) in names/libSceTiny.yaml",
                "base f18f779fbe90 → head 97a36feaf341",
            ][..],
        ),
        (
            "file-view",
            &[
                "file: libSceTiny.h",
                "int32_t sceTinyTakesMode();",
                "its C++ spelling folded, 4 lines, all of them in the file",
            ][..],
        ),
        (
            "check-list",
            &[
                "✗ Conflicts: 1 new: a function the measurements do not have",
                "✓ Files: 1 file changed, a plain data file",
                "3 of 5 pass",
            ][..],
        ),
        (
            "dialog-card",
            &[
                "Start a new one",
                "PS4 11.00",
                "✗ PS4 firmware 11.00, the one this project is for",
            ][..],
        ),
        // ATL-55.11: the palette, the sheet, saving, the states, another firmware.
        (
            "palette",
            &[
                "Accept const char *path Enter",
                "Structures",
                "none match \"Takes\"",
                "sceTinyTakesPath",
            ][..],
        ),
        (
            "shortcut-sheet",
            &[
                "F2: name the thing under the cursor",
                "Token: Right click it in the code, or F2.",
            ][..],
        ),
        (
            "saving",
            &[
                "Not saved yet",
                "Undo Named sceTinyTakesPath",
                "Discard 2 edits",
                "3 edits are not saved",
                "2 of 3 edits saved",
                "Undo that edit",
            ][..],
        ),
        (
            "states",
            &[
                "No project is open",
                "This function cannot be shown",
                "show the tool's own message",
            ][..],
        ),
        (
            "firmware",
            &[
                "11.00 the one your names are for",
                "Functions in 9.00",
                "sceTinyTakesMode: not in 9.00",
                "11.00 only:   iVar1 = sceTinyTakesPath(param_2);",
            ][..],
        ),
        // ATL-55.14: the source panel.
        (
            "source-panel",
            &[
                "source: A page already on this function",
                "FreeBSD 11 open(2) backs argument 1's type",
                "Will be recorded as",
                "show the names/ line",
                "× \"zz\" is not an address: 0x followed by hex digits",
                "fix what is refused first",
                "Use this source",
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

// ---- ATL-55.4: the step card's behaviour, from hand-written view models.

use atlas_ui::atoms::Mark;
use atlas_ui::blocks::step_card::{
    Choice, Input, Preview, Primary, Proposal, Refusal as CardRefusal, Way,
};
use atlas_ui::blocks::{StepCard, StepCardAction};
use atlas_ui::theme::SourceKind;

/// Which state of a card is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Card {
    Proposed,
    NoProposal,
    Disagree,
    NoMeasurement,
    Refused,
}

/// A card in `state`, and what it returned, every frame.
fn card(state: Card) -> Harness<'static, (Card, Vec<StepCardAction>)> {
    let mut fresh = true;
    let mut h = Harness::builder().with_size((600.0, 900.0)).build_ui_state(
        move |ui, (state, did): &mut (Card, Vec<StepCardAction>)| {
            if std::mem::take(&mut fresh) {
                prepare(ui.ctx());
                return;
            }
            let lines = [
                (Mark::Removed, "int32_t f();"),
                (Mark::Added, "int32_t f(int a);"),
            ];
            let choices = [
                Choice {
                    value: "const char *path",
                    kind: SourceKind::Freebsd,
                    text: "the manual page",
                    recommended: true,
                },
                Choice {
                    value: "char *path",
                    kind: SourceKind::Freebsd,
                    text: "the kernel's table",
                    recommended: false,
                },
            ];
            let inputs = [Input {
                label: "count",
                value: "1",
                refusal: (*state == Card::Refused).then_some("1 cannot be right"),
            }];
            let ways = [Way {
                title: "Park it",
                kind: None,
                text: "skips it for now",
                button: "Park it",
                enabled: true,
            }];
            let mut c = StepCard::new(
                "Next step 3 of 8",
                "How many arguments does it take?",
                "why",
            )
            .preview(Some(Preview {
                title: "After this step, libSceTiny.h gets",
                lines: &lines,
                page: &[],
                note: None,
            }))
            .inputs("or type your own", &inputs)
            .secondary(Some("Skip for now"));
            c = match *state {
                Card::Proposed => c.proposal(Proposal::One("2")).primary(Primary {
                    label: "Accept 2",
                    why_not: None,
                }),
                Card::NoProposal => {
                    c.proposal(Proposal::None("nothing proposes one"))
                        .primary(Primary {
                            label: "Settle the count",
                            why_not: Some("needs a source"),
                        })
                }
                Card::Disagree => c.proposal(Proposal::Pick(&choices, 0)).primary(Primary {
                    label: "Accept const char *path",
                    why_not: None,
                }),
                Card::NoMeasurement => c.ways(&ways).primary(Primary {
                    label: "Settle as 1 argument",
                    why_not: None,
                }),
                Card::Refused => c.refusal(Some(CardRefusal {
                    title: "Edit not applied",
                    why: "1 cannot be right: the code reads 2",
                    said: &["What you typed stays in the field."],
                    fixes: &["Use 2", "Clear what I typed"],
                })),
            };
            did.extend(c.show(ui, Id::new("test.card")));
        },
        (state, Vec::new()),
    );
    h.run_steps(2);
    h
}

/// The proposal is accepted by the primary button and by Enter where no field has focus; Skip
/// returns the secondary. The control: a frame with nothing pressed returns nothing.
#[test]
fn a_card_s_proposal_is_accepted_by_its_button_and_by_enter() {
    let mut h = card(Card::Proposed);
    h.run_steps(2);
    assert!(h.state().1.is_empty(), "a card did something by itself");
    h.get_by_role_and_label(Role::Button, "Accept 2").click();
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Accept]);
    h.state_mut().1.clear();
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Accept]);
    h.state_mut().1.clear();
    h.get_by_role_and_label(Role::Button, "Skip for now")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Secondary]);
}

/// Nothing proposed (board StepVariants): the box says so, the button cannot be pressed and says
/// why, Enter accepts nothing. The control is the proposed card, whose Enter accepts.
#[test]
fn with_nothing_proposed_the_button_says_why_and_enter_accepts_nothing() {
    let mut h = card(Card::NoProposal);
    assert!(has(&h, "needs a source"));
    assert!(h
        .query_all_by_label_contains("No proposal. nothing proposes one")
        .next()
        .is_some());
    h.get_by_role_and_label(Role::Button, "Settle the count")
        .click();
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert!(h.state().1.is_empty(), "{:?}", h.state().1);
}

/// Two sources disagree: each is a pick, the recommended one first; a pick returns its index.
#[test]
fn two_sources_are_picked_from() {
    let mut h = card(Card::Disagree);
    assert!(has(&h, "recommended"));
    h.get_by_label("pick char *path").click();
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Pick(1)]);
}

/// The tool cannot finish the step (board NoMeasurement): a way on returns its index, and the
/// person's own count is typed and settled. The control: the proposed card offers no way.
#[test]
fn a_step_the_tool_cannot_finish_offers_ways_on() {
    let mut h = card(Card::NoMeasurement);
    h.get_by_role_and_label(Role::Button, "Park it").click();
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Way(0)]);
    h.state_mut().1.clear();
    h.get_by_role_and_label(Role::TextInput, "count").focus();
    h.run_steps(1);
    h.get_by_role_and_label(Role::TextInput, "count")
        .type_text("2");
    h.run_steps(2);
    assert_eq!(
        h.state().1.last(),
        Some(&StepCardAction::Typed(0, "12".into()))
    );
    assert!(!has(&card(Card::Proposed), "Park it"));
}

/// A refused edit (board Refused): the refusal sits in the card under the field, says what holds,
/// and its fixes return their index; the typed value is the field's. The control: the proposed
/// card draws no refusal.
#[test]
fn a_refused_card_says_what_holds_and_offers_its_fixes() {
    let mut h = card(Card::Refused);
    assert!(has(&h, "What you typed stays in the field."));
    let field = h.get_by_role_and_label(Role::TextInput, "count").rect();
    let why = h.get_by_label("1 cannot be right").rect();
    assert!(
        why.top() >= field.bottom(),
        "the refusal is not under its field"
    );
    h.get_by_role_and_label(Role::Button, "Clear what I typed")
        .click();
    h.run_steps(2);
    assert_eq!(h.state().1, vec![StepCardAction::Fix(1)]);
    assert!(!has(
        &card(Card::Proposed),
        "What you typed stays in the field."
    ));
}

// ---- what the redesign's modules may name.

/// The redesign's modules: the atoms, the blocks (ATL-55.3; the Shell, ATL-55.5), the gallery, the
/// theme's tokens and the workspaces the shell lays out (ATL-55.5).
fn redesign_sources() -> Vec<(PathBuf, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = vec![src.join("theme/tokens.rs"), src.join("workspace.rs")];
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
    // ATL-55.5: the shell and its workspaces are held to it; ATL-55.6: the queue; ATL-55.7: the
    // code view, its menus, cards and panels, and their gallery.
    for held in [
        "blocks/shell.rs",
        "blocks/queue.rs",
        "workspace.rs",
        "blocks/code_view.rs",
        "blocks/token_menu.rs",
        "blocks/hover_card.rs",
        "blocks/edit_panel.rs",
        "gallery/code.rs",
        // ATL-55.8: the manual page and FreeBSD's page on demand.
        "blocks/manual_page.rs",
        "blocks/freebsd_page.rs",
        "blocks/prose.rs",
        "gallery/manual.rs",
        // ATL-55.9: the byte map, the field table, the evidence column, the answers as cards.
        "blocks/byte_map.rs",
        "blocks/field_table.rs",
        "blocks/evidence.rs",
        "blocks/choice_cards.rs",
        "gallery/state.rs",
        // ATL-55.10: the blocks of Project, Header and Review.
        "blocks/job_row.rs",
        "blocks/tally_table.rs",
        "blocks/info_card.rs",
        "blocks/item_list.rs",
        "blocks/file_view.rs",
        "blocks/check_list.rs",
        "blocks/dialog_card.rs",
        "gallery/screens.rs",
        // ATL-55.11: the palette, the sheet, saving, another firmware.
        "blocks/palette.rs",
        "blocks/shortcut_sheet.rs",
        "blocks/saving.rs",
        "blocks/code_compare.rs",
        "blocks/compare_list.rs",
        "blocks/firmware_pick.rs",
        "gallery/shell.rs",
        // ATL-55.14: the source panel.
        "blocks/source_panel.rs",
        "gallery/source.rs",
    ] {
        assert!(
            sources.iter().any(|(p, _)| p.ends_with(held)),
            "{held} is not held"
        );
    }
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(p, text)| forbidden(p, text))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
    // ATL-55.6, ATL-55.13: what installs the theme writes no colour; the tokens write them all.
    let theme = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/theme.rs");
    let text = std::fs::read_to_string(&theme).expect("src/theme.rs");
    let own: Vec<String> = forbidden(&theme, &text)
        .into_iter()
        .filter(|f| f.contains("a colour of its own"))
        .collect();
    assert!(own.is_empty(), "{}", own.join("\n"));

    let atom = Path::new("src/atoms/tag.rs");
    assert_eq!(forbidden(atom, "use atlas_api::Source;").len(), 1);
    assert_eq!(
        forbidden(atom, "let c = egui::Color32::from_rgb(1, 2, 3);").len(),
        1
    );
    assert!(forbidden(Path::new("src/theme/tokens.rs"), "bg: hex(0x10161d),").is_empty());
    // The shell is held as the atoms are: a colour of its own, or an atlas-api type, is found.
    let shell = Path::new("src/blocks/shell.rs");
    assert_eq!(
        forbidden(shell, "p.rect_filled(r, 0.0, Color32::from_rgb(9, 9, 9));").len(),
        1
    );
    assert_eq!(
        forbidden(shell, "pub fn show(self, f: &atlas_api::FunctionId)").len(),
        1
    );
}

/// ATL-55.14, board `Source`: the source panel returns what the person did and applies nothing:
/// a source's card chosen, an answer of the chosen one, Use this source. The controls: a card
/// already chosen returns nothing, and Use this source cannot be pressed while it says why not.
#[test]
fn the_source_panel_returns_what_is_picked_and_use_only_when_it_may() {
    use atlas_ui::blocks::source_panel::{
        option_label, SourceAction, SourceLevel, SourceOption, SourcePanel, SourceRowItem, USE,
    };
    let panel = |why_not: Option<&'static str>| {
        let mut fresh = true;
        let mut h = Harness::builder().with_size((560.0, 700.0)).build_ui_state(
            move |ui, did: &mut Vec<SourceAction>| {
                if std::mem::take(&mut fresh) {
                    prepare(ui.ctx());
                    return;
                }
                let rows = vec![
                    SourceRowItem {
                        text: "FreeBSD 11 open(2)",
                        note: Some("backs argument 1"),
                        on: true,
                        hover: None,
                    },
                    SourceRowItem {
                        text: "another page",
                        note: None,
                        on: false,
                        hover: None,
                    },
                ];
                let options = [
                    SourceOption {
                        title: "A page already on this function",
                        kind: Some(SourceKind::Freebsd),
                        says: None,
                        line: None,
                        chosen: true,
                        levels: vec![SourceLevel {
                            rows,
                            ..SourceLevel::default()
                        }],
                    },
                    SourceOption {
                        title: "A console run",
                        kind: Some(SourceKind::Measured),
                        says: None,
                        line: None,
                        chosen: false,
                        levels: Vec::new(),
                    },
                ];
                if let Some(a) = SourcePanel::new(Id::new("t-source"), "How do you know?", &options)
                    .why_not(why_not)
                    .show(ui)
                {
                    did.push(a);
                }
            },
            Vec::new(),
        );
        h.run_steps(2);
        h
    };
    let mut h = panel(None);
    h.get_by_role_and_label(Role::RadioButton, &option_label("A console run"))
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::RadioButton, "another page")
        .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, USE).click();
    h.run_steps(2);
    assert_eq!(
        h.state(),
        &vec![
            SourceAction::Chose(1),
            SourceAction::Row(0, 0, 1),
            SourceAction::Use
        ]
    );
    // The controls: the card chosen already, and Use while it says why not, return nothing.
    let mut h = panel(Some("pick a source first"));
    h.get_by_role_and_label(
        Role::RadioButton,
        &option_label("A page already on this function"),
    )
    .click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, USE).click();
    h.run_steps(2);
    assert!(h.state().is_empty(), "{:?}", h.state());
    assert!(has(&h, "pick a source first"));
}

// ---- ATL-55.13: no default widget and no colour of its own anywhere but the redesign's own.

/// Every source of atlas-ui but the theme, the atoms and the blocks: the views, the components,
/// the shell, the gallery.
fn drawn_from_blocks() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    walk(&src, &mut files);
    files
        .into_iter()
        .filter(|p| {
            let rel = p.strip_prefix(&src).expect("under src");
            !(rel.starts_with("atoms")
                || rel.starts_with("blocks")
                || rel.starts_with("theme")
                || rel == Path::new("theme.rs"))
        })
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?}: {e}"));
            (p, text)
        })
        .collect()
}

/// egui's own widgets, which the atoms and the blocks draw to the boards in their place.
const WIDGETS: &[&str] = &[
    "Button",
    "Checkbox",
    "RadioButton",
    "SelectableLabel",
    "TextEdit",
    "ComboBox",
    "Slider",
    "DragValue",
    "Hyperlink",
    "Link",
    "CollapsingHeader",
    "Window",
    "ImageButton",
    "MenuBar",
];

/// `ui`'s shortcuts to the same widgets.
const SHORTCUTS: &[&str] = &[
    "button",
    "small_button",
    "checkbox",
    "radio",
    "radio_value",
    "selectable_label",
    "selectable_value",
    "toggle_value",
    "text_edit_singleline",
    "text_edit_multiline",
    "link",
    "hyperlink",
    "hyperlink_to",
    "menu_button",
    "collapsing",
    "color_edit_button_srgba",
];

/// What in `text` (outside a comment) is a default egui widget, or a colour written there and
/// not taken from the tokens.
fn default_widgets(path: &Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        let at = |what: &str| format!("{}:{}: {what}", path.display(), i + 1);
        for w in WIDGETS {
            let qualified = format!("egui::{w}");
            let named = code.match_indices(&qualified).any(|(k, _)| {
                !code[k + qualified.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
            });
            let imported = code.trim_start().starts_with("use egui::")
                && code
                    .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                    .any(|word| word == *w);
            if named || imported {
                found.push(at(&format!("egui's {w}")));
            }
        }
        for s in SHORTCUTS {
            if code.contains(&format!("ui.{s}(")) {
                found.push(at(&format!("ui.{s}")));
            }
        }
        let colour = code.contains("Color32::")
            && code.split("Color32::").skip(1).any(|rest| {
                rest.starts_with("from_") || rest.starts_with(|c: char| c.is_ascii_uppercase())
            });
        if colour || code.contains("hex(0x") || code.contains("from_rgba_unmultiplied") {
            found.push(at("a colour of its own"));
        }
    }
    found
}

/// ATL-55.13, docs/ui/redesign.md 8: the whole UI is drawn from the boards' atoms and blocks, so
/// no view, component or shell draws a default egui widget or writes a colour; only the theme,
/// the atoms and the blocks do. The controls: a button, a text field, a combo box imported and a
/// colour planted in a view are each found, and the same line in an atom is not looked at.
#[test]
fn no_view_draws_a_default_widget_or_a_colour_of_its_own() {
    let sources = drawn_from_blocks();
    for held in [
        "lib.rs",
        "views/annotate.rs",
        "views/split.rs",
        "views/manual.rs",
        "views/constants.rs",
        "views/function.rs",
        "views/structures.rs",
        "views/project.rs",
        "components/source.rs",
        "gallery/mod.rs",
    ] {
        assert!(
            sources.iter().any(|(p, _)| p.ends_with(held)),
            "{held} is not held"
        );
    }
    assert!(
        !sources.iter().any(|(p, _)| p.ends_with("atoms/button.rs")),
        "the atoms are the widgets"
    );
    let found: Vec<String> = sources
        .iter()
        .flat_map(|(p, text)| default_widgets(p, text))
        .collect();
    assert!(found.is_empty(), "{}", found.join("\n"));

    let view = Path::new("src/views/split.rs");
    for planted in [
        "if ui.button(\"Close\").clicked() {",
        "ui.add(egui::TextEdit::singleline(&mut text));",
        "use egui::{ComboBox, Ui};",
        "let c = egui::Color32::WHITE;",
        "fill(Color32::from_rgb(1, 2, 3))",
        "ui.add(egui::Button::new(\"Apply\"));",
    ] {
        assert_eq!(default_widgets(view, planted).len(), 1, "{planted}");
    }
    // A comment, an atom's own Button and a block's builder are not egui's widgets.
    for clean in [
        "// ui.button(\"x\") is gone",
        "ui.add(crate::atoms::Button::new(\"Close\", ButtonKind::Secondary));",
        ".button(words::OPEN, ButtonKind::Secondary, None)",
        "egui::ButtonKindOfMine",
    ] {
        assert!(default_widgets(view, clean).is_empty(), "{clean}");
    }
}
