//! What the UI tests share: atlas-ui over atlas-fake's recording of tiny.c (synthetic, committed:
//! no code of Sony's, atl-108.8) in a kittest harness, and the pointer and key helpers.
#![allow(dead_code)]

pub mod clash;
pub mod firmware;
pub mod images;
pub mod leftover;
pub mod plain;
pub mod pointer;
pub mod probe;
pub mod time;

use atlas_api::{Atlas, FunctionId};
use atlas_fake::Fake;
use atlas_ui::{AtlasUi, Tab};
use egui::{Event, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;

pub const SIZE: (f32, f32) = (1440.0, 900.0);

/// Somewhere on the page that is neither a popup nor a token: the queue's rail, below its words
/// (ATL-55.5: the queue is folded while a function is worked on).
pub const OUTSIDE: Pos2 = Pos2::new(26.0, 820.0);

pub fn fake() -> Fake {
    Fake::tiny()
}

/// The instruction address a seeded reading cites, from the synthetic recording's image.
pub fn reading_address(function: &str) -> u64 {
    fake()
        .recording()
        .c
        .iter()
        .find(|c| c.name == function)
        .expect("a recorded synthetic function")
        .address
}

pub fn reading_label(function: &str) -> String {
    format!("reading libSceTiny.sprx {:#x}", reading_address(function))
}

/// The exact instruction used by the synthetic model's review batch.
pub fn model_reading_label(function: &str) -> String {
    let fake = fake();
    let c = fake
        .recording()
        .c
        .iter()
        .find(|c| c.name == function)
        .expect("a recorded synthetic function");
    let listing = fake
        .listing(fake.revision(), &c.function)
        .expect("its listing");
    let line = listing
        .lines
        .iter()
        .find(|line| line.address.is_some())
        .expect("an instruction");
    let insn: String = line.line.tokens[1..line.note_at.unwrap_or(line.line.tokens.len())]
        .iter()
        .map(|t| t.text.as_str())
        .collect();
    format!(
        "model-reading example/model {} {:#x} {insn}",
        listing.image.expect("its image"),
        line.address.unwrap()
    )
}

/// The function the views are asked about, the first tiny records whole (sceTinyPassesSecond,
/// `atlas_app::tiny::TINY_FUNCTION`).
pub fn function() -> FunctionId {
    let fake = fake();
    let c = fake.recording().c.first().expect("tiny records a C");
    assert_eq!(c.name, "sceTinyPassesSecond", "tiny's first C");
    c.function.clone()
}

/// The app over tiny's recording on [`function`], the code as its material whatever the step
/// shown first (ATL-55.8: a documentation step would show the manual page): what the code's tests
/// read.
pub fn app() -> AtlasUi {
    let mut app = AtlasUi::new(Box::new(fake()));
    app.show_tab(Tab::Code);
    app.sel.function = Some(function());
    app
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

/// A row of a queue's folded group made drawn (ATL-55.6), as a person opens its group: every
/// open group's rows shown, then the groups folded by default opened, one after another, until
/// `label` is drawn.
pub fn reveal(h: &mut Harness<'_, AtlasUi>, label: &str) {
    open_groups(h, label);
    // Scrolled to, as a person scrolls the queue to the row.
    if let Some(r) = queue_button(h, label) {
        let shown = h
            .query_all_by_role_and_label(egui::accesskit::Role::Button, label)
            .find(|n| n.rect() == r)
            .map(|n| n.scroll_to_me())
            .is_some();
        if shown {
            h.run_steps(3);
        }
    }
}

fn open_groups(h: &mut Harness<'_, AtlasUi>, label: &str) {
    for group in ["", "Later", "Ready", "Not yours"] {
        // Every group open shows all its rows ("and N more").
        loop {
            if in_queue(h, label) {
                return;
            }
            let more = h
                .query_all_by_label_contains(" more")
                .find(|n| {
                    n.accesskit_node()
                        .label()
                        .is_some_and(|l| l.starts_with("and "))
                })
                .map(|n| n.click())
                .is_some();
            if !more {
                break;
            }
            h.run_steps(3);
        }
        if group.is_empty() {
            continue;
        }
        if in_queue(h, label) {
            return;
        }
        // A head folded only: an open one would fold.
        let head = h
            .query_all_by_role_and_label(egui::accesskit::Role::Button, group)
            .find(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::False))
            .map(|head| head.click())
            .is_some();
        if head {
            h.run_steps(3);
        }
    }
}

/// Whether a button labelled `label` is drawn in the function queue, where it is drawn, else
/// anywhere (a workspace whose queue is its view's own list).
pub fn in_queue(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    queue_button(h, label).is_some()
}

/// Where the button labelled `label` is in the function queue's column (scrolled into view or
/// not), where the queue is drawn, else anywhere.
pub fn queue_button(h: &Harness<'_, AtlasUi>, label: &str) -> Option<egui::Rect> {
    let queue = h.state().tab_rect(Tab::Functions);
    h.query_all_by_role_and_label(egui::accesskit::Role::Button, label)
        .map(|n| n.rect())
        .find(|r| queue.is_none_or(|q| q.x_range().contains(r.center().x)))
}

pub fn has(h: &Harness<'_, AtlasUi>, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// The value of the text box labelled `label`, where one is drawn.
pub fn value_of(h: &Harness<'_, AtlasUi>, label: &str) -> Option<String> {
    use egui_kittest::kittest::Queryable;
    h.query_all_by_role_and_label(egui::accesskit::Role::TextInput, label)
        .next()
        .and_then(|n| n.value())
}

/// A right click on the first node labelled `label`, and the frames its menu takes to settle:
/// a menu's first frame sizes it, unseen, and the next places it where it fits (ATL-55.7).
pub fn right_click(h: &mut Harness<'_, AtlasUi>, label: &str) {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label:?} drawn"))
        .click_secondary();
    h.run_steps(5);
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

/// The page drawn, written under the target's temporary directory (`target/tmp/shots`) for a
/// person to look at; nothing reads it back.
pub fn shot(h: &mut Harness<'_, AtlasUi>, name: &str) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("shots");
    std::fs::create_dir_all(&dir).expect("the shots directory");
    let image = h.render().expect("wgpu renders the page");
    let path = dir.join(format!("{name}.png"));
    image.save(&path).expect("the shot is written");
    println!("shot: {}", path.display());
}

/// The C scrolled by the wheel, as a person scrolls it, until the first token labelled `label`
/// is drawn whole in the view; whether it is.
pub fn into_view(h: &mut Harness<'_, AtlasUi>, label: &str) -> bool {
    into_view_of(h, Tab::Code, label)
}

/// `tab`'s view scrolled by the wheel, as a person scrolls it, until the first node labelled
/// `label` is drawn whole in it; whether it is. It comes in from below, so where a part of the
/// tab does not scroll (a head, a card above the C) the node is past it when it counts as drawn.
pub fn into_view_of(h: &mut Harness<'_, AtlasUi>, tab: Tab, label: &str) -> bool {
    for _ in 0..80 {
        let shown = visible_of(h, tab);
        let whole = h
            .query_all_by_label(label)
            .next()
            .is_some_and(|n| shown.contains_rect(n.rect()));
        if whole {
            return true;
        }
        // Low in the view, where what scrolls is (a card above the C does not).
        h.hover_at(egui::pos2(shown.center().x, shown.bottom() - 30.0));
        h.event(Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -40.0),
            phase: egui::TouchPhase::Move,
            modifiers: Modifiers::default(),
        });
        h.run_steps(2);
    }
    false
}

/// The part of the code view a token is drawn whole and under the pointer in: the C's column,
/// inside its padding and clear of the scroll bar's band along its bottom edge, which takes the
/// pointer there. Asked of the columns drawn, so a bar over them (the opening notes) moves it.
pub fn visible(h: &Harness<'_, AtlasUi>) -> egui::Rect {
    visible_of(h, Tab::Code)
}

/// [`visible`] of any tab.
pub fn visible_of(h: &Harness<'_, AtlasUi>, tab: Tab) -> egui::Rect {
    let rect = h
        .state()
        .tab_rect(tab)
        .unwrap_or_else(|| panic!("{tab:?} is not drawn"));
    let s = h.ctx.global_style().spacing.scroll;
    let band = s.bar_width + s.bar_inner_margin + s.bar_outer_margin;
    // 8 points in above and below, clear of a focus ring at the column's edge.
    egui::Rect::from_min_max(
        rect.min + egui::vec2(0.0, 8.0),
        rect.max - egui::vec2(0.0, 8.0 + band),
    )
}

/// What the confirmation strip says now (ATL-55.3): the last edit's words, where one was made.
pub fn confirmed(h: &Harness<'_, AtlasUi>) -> Option<String> {
    h.state().confirmation.as_ref().map(|c| c.text.clone())
}

/// Whether a node labelled `label` is drawn in the column `rect` is the top of: between its left
/// and right edges, scrolled into view or not.
pub fn has_in(h: &Harness<'_, AtlasUi>, rect: egui::Rect, label: &str) -> bool {
    h.query_all_by_label(label)
        .any(|n| rect.x_range().contains(n.rect().center().x))
}

/// Where the panel that edits is drawn (owner, 2026-10-15: in the floating window's body).
pub fn panel(h: &Harness<'_, AtlasUi>) -> egui::Rect {
    h.state().panel_rect().expect("no panel drawn")
}

/// The floating window a panel that edits is drawn in, where one is open: its accessibility node
/// (a window named by its title), whose descendants are what the panel draws.
pub fn floating<'h>(h: &'h Harness<'_, AtlasUi>) -> Option<egui_kittest::Node<'h>> {
    h.query_all(
        egui_kittest::kittest::by()
            .predicate(|n| n.author_id() == Some(atlas_ui::blocks::floating::AUTHOR)),
    )
    .next()
}

/// Whether a node labelled `label` is drawn in the floating window.
pub fn in_panel<'h>(h: &'h Harness<'_, AtlasUi>, label: &'h str) -> bool {
    floating(h).is_some_and(|w| w.query_all_by_label(label).next().is_some())
}

/// The button labelled `label` the floating window draws.
pub fn panel_button<'h>(h: &'h Harness<'_, AtlasUi>, label: &'h str) -> egui_kittest::Node<'h> {
    floating(h)
        .expect("no floating panel")
        .query_all_by_role_and_label(egui::accesskit::Role::Button, label)
        .next()
        .unwrap_or_else(|| panic!("no button {label:?} in the panel"))
}

/// The text box labelled `label` a person types into: the panel's where a panel edits (the step
/// card beside it may have a box of the same name), else the one drawn.
pub fn input<'h>(h: &'h Harness<'_, AtlasUi>, label: &'h str) -> egui_kittest::Node<'h> {
    match floating(h) {
        Some(w) => w
            .query_all_by_role_and_label(egui::accesskit::Role::TextInput, label)
            .next()
            .unwrap_or_else(|| panic!("no box {label:?} in the panel")),
        None => h.get_by_role_and_label(egui::accesskit::Role::TextInput, label),
    }
}

/// Whether a row is drawn whose description (a menu item's detail, ATL-55.7) holds `text`.
pub fn described(h: &Harness<'_, AtlasUi>, text: &str) -> bool {
    h.query_all(
        egui_kittest::kittest::by().predicate(move |n| n.value().is_some_and(|p| p.contains(text))),
    )
    .next()
    .is_some()
}

/// ATL-55.11: a command run as a person finds it with no menu bar: ⌘K, its title typed, its row
/// clicked (the row is labelled with its title, and its key where it has one).
pub fn command(h: &mut Harness<'_, AtlasUi>, title: &str) {
    assert!(
        command_row(h, title).is_some_and(|on| on),
        "the palette offers no {title:?} that runs now"
    );
    h.query_all_by_role(egui::accesskit::Role::Button)
        .find(|n| row_of(n, title))
        .map(|n| n.click())
        .unwrap_or_else(|| panic!("no row {title:?}"));
    h.run_steps(4);
}

/// The palette opened, `title` typed: whether its row is there and can run (`None`: no row).
/// The palette is left open.
pub fn command_row(h: &mut Harness<'_, AtlasUi>, title: &str) -> Option<bool> {
    if !h.state().palette.open {
        h.state_mut().palette.show();
        h.run_steps(2);
    }
    h.state_mut().palette.query = title.to_string();
    h.state_mut().palette.row = 0;
    h.run_steps(3);
    let found = h
        .query_all_by_role(egui::accesskit::Role::Button)
        .find(|n| row_of(n, title))
        .map(|n| !n.accesskit_node().is_disabled());
    found
}

fn row_of(n: &egui_kittest::Node<'_>, title: &str) -> bool {
    n.accesskit_node()
        .label()
        .is_some_and(|l| l == title || l.starts_with(&format!("{title} ")))
}

/// ATL-55.14: "change" beside a source opens the source panel (board `Source`) in the evidence
/// column's place, the panel it was opened from out of view; Cancel closes it, and what it was
/// opened from is back. `change` is the link's or the button's name; `shot` names the image.
pub fn source_panel_round_trip(h: &mut Harness<'_, AtlasUi>, changes: &[&str], shot_name: &str) {
    let kickers = [
        atlas_ui::words::opened_with(atlas_ui::words::Opened::Change),
        atlas_ui::words::opened_with(atlas_ui::words::Opened::Required),
    ];
    let drawn = |h: &Harness<'_, AtlasUi>| kickers.iter().any(|k| has(h, k));
    assert!(!drawn(h), "a source panel is open before {changes:?}");
    let change = changes
        .iter()
        .find(|c| {
            h.query_all_by_role_and_label(egui::accesskit::Role::Button, c)
                .next()
                .is_some()
        })
        .unwrap_or_else(|| panic!("none of {changes:?} drawn"));
    let target = h
        .query_all_by_role_and_label(egui::accesskit::Role::Button, change)
        .map(|n| n.rect())
        // The rightmost: a panel's, in the evidence column, over a card's beside it.
        .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
        .unwrap_or_else(|| panic!("no {change:?}"));
    press_at(h, target.center());
    h.run_steps(3);
    assert!(drawn(h), "{change:?} opens no source panel");
    assert!(
        kickers.iter().any(|k| in_panel(h, k)),
        "the source panel is not in the floating window"
    );
    shot(h, shot_name);
    h.query_all_by_role_and_label(
        egui::accesskit::Role::Button,
        atlas_ui::blocks::source_panel::CANCEL,
    )
    .next()
    .expect("Cancel")
    .click();
    h.run_steps(3);
    assert!(!drawn(h), "Cancel leaves the source panel open");
}

/// What the floating window `w` draws that does not lie inside its `body` across (owner,
/// 2026-10-16: "ucina formularz"): every node of the window but its head and its resize grips,
/// by its label, with its rect. The text a box holds scrolls inside the box, which is what is
/// checked; a node with no place of its own (a run of a label's text) is its parent's.
pub fn outside_of(w: egui_kittest::Node<'_>, body: egui::Rect) -> Vec<(String, egui::Rect)> {
    use atlas_ui::blocks::floating::RESIZE;
    w.query_all(egui_kittest::kittest::by().predicate(|_| true))
        .filter_map(|n| {
            n.accesskit_node().bounding_box()?;
            let in_box = n
                .accesskit_node()
                .parent()
                .is_some_and(|p| p.role() == egui::accesskit::Role::TextInput);
            if in_box {
                return None;
            }
            let r = n.rect();
            let label = n.accesskit_node().label().unwrap_or_default();
            let head = r.bottom() <= body.top() + 0.5 || label.starts_with(RESIZE);
            let out = r.left() < body.left() - 0.5 || r.right() > body.right() + 0.5;
            (r.area() > 0.0 && !head && out).then_some((label, r))
        })
        .collect()
}

/// What the open floating window draws outside its body across.
pub fn outside(h: &Harness<'_, AtlasUi>) -> Vec<(String, egui::Rect)> {
    outside_of(floating(h).expect("no floating panel"), panel(h))
}

/// The floating window's resize grip (its corner) dragged by `by`, as a person drags it.
pub fn resize(h: &mut Harness<'_, AtlasUi>, by: egui::Vec2) {
    let at = floating(h)
        .expect("no floating panel")
        .query_all_by_label(atlas_ui::blocks::floating::RESIZE)
        .next()
        .expect("the resize grip")
        .rect()
        .center();
    h.hover_at(at);
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(at + by * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.event(Event::PointerButton {
        pos: at + by,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    h.run_steps(4);
}

/// The open floating panel lies inside its window's body across as it is, and resized to the
/// window's least width; then the window is given its width back. `what` names the panel.
pub fn fits(h: &mut Harness<'_, AtlasUi>, what: &str) {
    assert_eq!(
        outside(h),
        vec![],
        "{what}: drawn outside the window's body"
    );
    let width = panel(h).width();
    resize(
        h,
        egui::vec2(atlas_ui::blocks::floating::LEAST - width, 0.0),
    );
    assert!(
        (panel(h).width() - atlas_ui::blocks::floating::LEAST).abs() < 0.5,
        "{what}: not resized to its least width"
    );
    assert_eq!(
        outside(h),
        vec![],
        "{what}, narrow: drawn outside the window's body"
    );
    resize(
        h,
        egui::vec2(width - atlas_ui::blocks::floating::LEAST, 0.0),
    );
}
