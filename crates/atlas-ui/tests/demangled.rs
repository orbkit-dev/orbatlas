//! ATL-82: the UI uses answered display text and leaves code symbols intact. CPU harnesses.
mod support;

use atlas_api::{Atlas, FunctionId, ListQuery};
use atlas_fake::{Fake, Recording};
use atlas_ui::{AtlasUi, Tab};
use egui_kittest::{kittest::Queryable, Harness};

const SYMBOL: &str = "_ZN7OrbTest4readEi";
const READABLE: &str = "OrbTest::read(int)";

fn recording(extra: bool) -> (Recording, FunctionId) {
    let mut r = Fake::tiny().recording().clone();
    let f =
        r.c.iter()
            .find(|c| c.name == "sceTinyDeviceSize")
            .expect("caller")
            .function
            .clone();
    let target =
        r.c.iter()
            .find(|c| c.function == f)
            .expect("caller")
            .lines
            .iter()
            .flat_map(|l| &l.calls)
            .find(|c| c.passed)
            .and_then(|c| c.target.clone())
            .expect("callee");
    for c in &mut r.c {
        for l in &mut c.lines {
            for k in &mut l.calls {
                if k.target.as_ref() == Some(&target) {
                    let old = k.name.clone();
                    k.name = SYMBOL.into();
                    for t in &mut l.tokens {
                        if t.text == old {
                            t.text = SYMBOL.into();
                        }
                    }
                }
            }
        }
    }
    for (_, card) in &mut r.cards {
        if let Ok(c) = card {
            if c.callee.as_ref() == Some(&target) {
                c.name = SYMBOL.into();
                c.demangled = extra.then(|| READABLE.into());
            }
        }
    }
    for (id, s) in &mut r.code_views.summaries {
        if *id == f {
            s.as_mut().expect("summary").demangled = extra.then(|| READABLE.into());
        }
    }
    (r, f)
}

fn open(r: Recording, f: FunctionId) -> Harness<'static, AtlasUi> {
    let mut app = AtlasUi::new(Box::new(Fake::new(r)));
    app.show_tab(Tab::Code);
    app.sel.function = Some(f);
    app.code.hover_delay = 0.0;
    let mut h = Harness::builder()
        .with_size((1440.0, 1500.0))
        .build_ui_state(|ui, app: &mut AtlasUi| app.ui(ui), app);
    h.run_steps(5);
    h
}

#[test]
fn summary_and_call_hover_draw_the_answered_spelling_only() {
    for extra in [true, false] {
        let (r, f) = recording(extra);
        let mut h = open(r, f.clone());
        assert_eq!(support::has(&h, READABLE), extra, "summary");
        let at = h.state().atlas.revision();
        let c = h.state().atlas.function_c(at, &f).expect("C");
        let text: String = c
            .lines
            .iter()
            .flat_map(|l| &l.tokens)
            .map(|t| t.text.as_str())
            .collect();
        assert!(text.contains(SYMBOL));
        assert!(!text.contains(READABLE));
        let rect = h
            .query_all_by_label(SYMBOL)
            .last()
            .expect("symbol token")
            .rect();
        h.hover_at(rect.center());
        h.run_steps(5);
        assert!(h.state().code.card_open());
        let drawn = support::plain::drawn(&h).join("\n");
        assert_eq!(
            drawn.contains(&format!(" · {READABLE}")),
            extra,
            "hover card"
        );
        // The same rendering path draws a kept card: choosing its mouse menu item pins it.
        support::right_click(&mut h, SYMBOL);
        let menu = h
            .query_all_by_label("Keep its card open")
            .next()
            .expect("keep card");
        menu.click();
        h.run_steps(5);
        assert!(h.state().code.card_open());
        let drawn = support::plain::drawn(&h).join("\n");
        assert_eq!(
            drawn.contains(&format!(" · {READABLE}")),
            extra,
            "kept card"
        );
    }
}

#[test]
fn the_queue_shows_the_answered_spelling_beside_the_symbol() {
    for extra in [true, false] {
        let (mut r, _) = recording(extra);
        let q = ListQuery::of("libSceTiny");
        let list = r
            .function_views
            .lists
            .iter_mut()
            .find(|(ask, _)| *ask == q)
            .expect("list")
            .1
            .as_mut()
            .expect("answer");
        let row = list
            .groups
            .iter_mut()
            .flat_map(|g| &mut g.rows)
            .next()
            .expect("row");
        row.name = SYMBOL.into();
        row.named = true;
        row.demangled = extra.then(|| READABLE.into());
        let id = row.function.clone();
        let fake = Fake::new(r);
        let list = fake.function_list(fake.revision(), &q).expect("replayed");
        let rows: Vec<_> = atlas_ui::views::functions::groups(&list, None)
            .into_iter()
            .flat_map(|g| g.rows)
            .collect();
        let row = rows
            .iter()
            .find(|r| r.key == format!("{}/{}", id.library, id.function))
            .expect("queue row");
        assert!(row.title.contains(SYMBOL));
        assert_eq!(row.note.contains(READABLE), extra);
    }
}
