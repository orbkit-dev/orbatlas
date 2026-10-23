//! ATL-55.8, stage 6 (docs/ui/redesign.md 4 and 7, boards `Main` and `Errors`): the function's
//! manual page as the material of a documentation step, section by section, the sections the step
//! fills filled in place, and FreeBSD's page on demand in the evidence column's place. What is
//! ticked on the page before the step is accepted is the viewer's own until the step card's button
//! takes it, one edit; once a section is carried, a tick is an edit of its own. The page's text is
//! the result's (the generator's own page, rendered by the pinned mandoc); what may be pulled is
//! the carry's; nothing is made up here.

use atlas_api::{
    Atlas, CarrySection, CarryView, Command, Edit, FieldOf, FunctionId, FunctionResult, PageId,
    Step, StepAt, StepState, Steps,
};
use egui::Ui;

use super::function::{CardRefused, FunctionView};
use super::step_model::{self as model, StepKey};
use crate::blocks::freebsd_page::{FreebsdAction, FreebsdPage, FreebsdState, PageRow};
use crate::blocks::manual_page::{
    self as mp, ManualAction, ManualPage, Own, Proposed, Pull, PullItem, Stands,
};
use crate::blocks::Prose;
use crate::theme::{SourceKind, Tokens};
use crate::workspace::Aside;
use crate::Selection;

/// What is ticked on the page of a section not carried yet: the viewer's own, until the card
/// accepts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticks {
    pub function: FunctionId,
    pub section: CarrySection,
    pub chosen: Vec<String>,
}

/// What the step shown may pull from FreeBSD's page, and what is ticked of it.
#[derive(Clone, Debug)]
pub struct Pulling {
    pub section: CarrySection,
    /// FreeBSD's page, `rename(2)`.
    pub page: String,
    pub carried: bool,
    pub by_entry: bool,
    /// Every paragraph or entry, in the page's order: its id, its words (`1.`, `EINVAL`).
    pub items: Vec<(String, String)>,
    pub ticked: Vec<String>,
    pub defaults: Vec<String>,
}

impl Pulling {
    /// What the card proposes of it, in the board's words: `Paragraphs 1 to 4 of FreeBSD's
    /// DESCRIPTION`, `3 errors of FreeBSD's ERRORS, as the values it returns`.
    pub fn words(&self) -> String {
        let n = self.ticked.len();
        if self.by_entry {
            let errors = if n == 1 { "error" } else { "errors" };
            return format!(
                "{n} {errors} of FreeBSD's {}, as the values it returns",
                self.section.title()
            );
        }
        let at: Vec<usize> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| self.ticked.contains(id))
            .map(|(k, _)| k + 1)
            .collect();
        let which = match at.as_slice() {
            [] => "No paragraph".to_string(),
            [one] => format!("Paragraph {one}"),
            all if all.windows(2).all(|w| w[1] == w[0] + 1) => {
                format!("Paragraphs {} to {}", all[0], all[all.len() - 1])
            }
            all => format!(
                "Paragraphs {}",
                all.iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        format!("{which} of FreeBSD's {}", self.section.title())
    }

    /// Why the card proposes what it does: what to tick, and what the proposal leaves out.
    pub fn reason(&self) -> String {
        let what = if self.by_entry {
            "errors"
        } else {
            "paragraphs"
        };
        let own = if self.by_entry {
            "or add one of your own there"
        } else {
            "or write your own there"
        };
        let left: Vec<String> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| !self.ticked.contains(id))
            .map(|(k, (_, w))| {
                if self.by_entry {
                    w.clone()
                } else {
                    (k + 1).to_string()
                }
            })
            .collect();
        let out = match left.as_slice() {
            [] => String::new(),
            [one] if self.by_entry => format!(" The proposal leaves out {one}."),
            [one] => format!(" The proposal leaves out paragraph {one}."),
            many if self.by_entry => format!(" The proposal leaves out {}.", many.join(", ")),
            many => format!(" The proposal leaves out paragraphs {}.", many.join(", ")),
        };
        format!("Tick or untick {what} on the manual page to the left, {own}.{out}")
    }

    /// The edit that takes what is ticked: the proposal's own where it is the default.
    pub fn edit(&self, function: &FunctionId, take: Option<&Edit>) -> Option<Edit> {
        if self.ticked.is_empty() {
            return None;
        }
        if self.ticked == self.defaults {
            if let Some(e) = take {
                return Some(e.clone());
            }
        }
        Some(Edit::Carry {
            function: function.clone(),
            section: self.section,
            carried: true,
            chosen: Some(self.ticked.clone()),
        })
    }
}

/// The page FreeBSD's carry is matched to, from its words: `rename(2)` of `rename(2), matched by
/// …`.
fn page_of(c: &CarryView) -> Option<String> {
    let m = c.matched.as_deref()?;
    Some(m.split(',').next().unwrap_or(m).trim().to_string())
}

/// What `kind`'s step may pull of `c`, its ticks the viewer's own where nothing is carried yet: an
/// errno-wrapper's ERRORS entry by entry, as the values it returns (decision-17), another
/// function's paragraph by paragraph, as FreeBSD's page writes them.
pub fn pulling(c: &CarryView, kind: &str, ticks: Option<&Ticks>) -> Option<Pulling> {
    let section = match kind {
        "doc" => CarrySection::Description,
        "errors" => CarrySection::Errors,
        _ => return None,
    };
    let s = c.sections.iter().find(|s| s.section == section)?;
    if s.paragraphs.is_empty() {
        return None;
    }
    let page = page_of(c)?;
    let items: Vec<(String, String)> = s
        .paragraphs
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let words = p
                .error
                .as_ref()
                .map_or_else(|| format!("{}.", k + 1), |e| e.code.clone());
            (p.id.clone(), words)
        })
        .collect();
    let defaults: Vec<String> = s
        .paragraphs
        .iter()
        .filter(|p| p.default)
        .map(|p| p.id.clone())
        .collect();
    let ticked = match ticks.filter(|t| t.function == c.function && t.section == section) {
        Some(t) if !s.carried => t.chosen.clone(),
        _ => s
            .paragraphs
            .iter()
            .filter(|p| p.ticked)
            .map(|p| p.id.clone())
            .collect(),
    };
    Some(Pulling {
        section,
        page,
        carried: s.carried,
        by_entry: s.by_entry,
        items,
        ticked,
        defaults,
    })
}

/// A rendered page's sections, by heading, each its text with the structure mandoc gives it
/// ([`Prose`]: paragraphs, tagged entries, items, displays). The page is mandoc's Markdown, given
/// line by line (the result's) or whole (a FreeBSD page's): an empty line is a line, so a
/// paragraph ends where mandoc ends it.
pub fn page_sections(page: &[String]) -> Vec<(String, Vec<Prose>)> {
    crate::blocks::prose::cut(page)
        .into_iter()
        .filter_map(|(h, lines)| Some((h?, crate::blocks::prose::of_markdown(&lines))))
        .collect()
}

/// Words said as one paragraph of a page's text: an item's note (`listed`), nothing for none.
fn words_of(words: &str) -> Vec<Prose> {
    if words.is_empty() {
        Vec::new()
    } else {
        vec![Prose::Para(vec![words.into()])]
    }
}

/// The sections the page shows, in its order, and the step that fills each.
const SHOWN: &[(&str, Option<&str>)] = &[
    ("NAME", None),
    ("SYNOPSIS", None),
    ("DESCRIPTION", Some("doc")),
    ("RETURN VALUES", Some("errors")),
    ("ERRORS", Some("errors")),
    ("SEE ALSO", Some("see_also")),
];

/// A section of FreeBSD's page, owned: its title, aside, status, pulled, the step's, its
/// button, its text.
type OwnedRow = (
    String,
    Option<String>,
    String,
    bool,
    bool,
    Option<String>,
    Vec<Prose>,
);

/// The owned words of one section, borrowed into the block's view model.
#[derive(Default)]
struct Owned {
    title: String,
    status: String,
    stands: Option<Stands>,
    body: Vec<Prose>,
    lead: bool,
    folded: Option<String>,
    proposed: Option<(String, SourceKind, String, Option<String>)>,
    pull: Option<OwnedPull>,
    own: Option<OwnedOwn>,
    refusal: Option<String>,
}

/// An item to pull, owned: ticked, its words, its value, its text, its note, its refusal.
type OwnedItem = (
    bool,
    String,
    Option<String>,
    Vec<Prose>,
    Option<String>,
    Option<String>,
);

#[derive(Default)]
struct OwnedPull {
    title: Option<String>,
    aside: Option<String>,
    note: Option<String>,
    columns: bool,
    items: Vec<OwnedItem>,
    more: Option<String>,
    warning: Option<(String, String)>,
    refused: Vec<String>,
    /// What each item is, to act on it: an id of a carry, or a page under SEE ALSO.
    ids: Vec<String>,
}

enum OwnedOwn {
    Text(String, String),
    Add(String, Vec<(String, String)>, String, Option<String>),
}

/// The words of a step's state, as a section's corner says them.
fn stands_of(
    steps: &Steps,
    kind: &str,
    shown: Option<usize>,
    skipped: &model::Skipped,
) -> (String, Stands) {
    let Some(i) = steps.steps.iter().position(|s| s.kind == kind) else {
        return ("not a step of this function".into(), Stands::Later);
    };
    let s = &steps.steps[i];
    if shown == Some(i) {
        return ("fill this now".into(), Stands::Now);
    }
    match s.state {
        StepState::Done => ("✓ filled".into(), Stands::Done),
        _ if skipped.contains(&StepKey::of(&steps.function, s)) => {
            ("skipped".into(), Stands::Later)
        }
        _ => ("not yet".into(), Stands::Later),
    }
}

impl FunctionView {
    /// The manual page as the material (board `Main`'s description step, board `Errors`): the
    /// sections the generator writes, each with where it stands, the step's filled in place.
    pub fn manual_material(
        &mut self,
        ui: &mut Ui,
        _t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
    ) {
        let Some(f) = sel.function.clone() else {
            crate::views::quiet(ui, "choose a function");
            return;
        };
        let rev = atlas.revision();
        let steps = match crate::cache::answered(rev, || atlas.steps(rev, &f)).0 {
            Ok(s) => s,
            Err(atlas_api::Refusal::Loading) => {
                crate::views::quiet(ui, "Loading…");
                return;
            }
            Err(r) => {
                crate::blocks::Refused::new(&crate::words::refusal(&r)).show(ui);
                return;
            }
        };
        let shown = self.step_shown(&steps, sel);
        let step: Option<Step> = shown.map(|i| steps.steps[i].clone());
        let kind = step.as_ref().map_or("", |s| s.kind.as_str()).to_string();
        let at = shown.map(|i| StepAt {
            function: f.clone(),
            step: i,
        });
        let fill = at.as_ref().and_then(|a| atlas.fill_in(rev, a).ok());
        let result: Option<FunctionResult> = atlas.result(rev, &f).ok();
        let carry = (kind == "doc" || kind == "errors")
            .then(|| atlas.carry(rev, &f).ok())
            .flatten();
        let pull = carry
            .as_ref()
            .and_then(|c| pulling(c, &kind, self.ticks.as_ref()));
        self.pulled = pull.clone().map(|p| (f.clone(), kind.clone(), p));
        let page = result
            .as_ref()
            .map(|r| page_sections(&r.page))
            .unwrap_or_default();
        let text = |name: &str| -> Vec<Prose> {
            page.iter()
                .find(|(h, _)| h == name)
                .map(|(_, l)| l.clone())
                .unwrap_or_default()
        };
        let name = result
            .as_ref()
            .and_then(|r| {
                r.manual
                    .iter()
                    .find_map(|l| l.strip_prefix(".Nm "))
                    .map(str::to_string)
            })
            .unwrap_or_else(|| steps.name.clone());
        let mut owned: Vec<Owned> = Vec::new();
        for (title, by) in SHOWN {
            let mut o = Owned {
                title: title.to_string(),
                ..Owned::default()
            };
            let lines = text(title);
            match (*title, by) {
                ("NAME", _) => {
                    let done = steps
                        .steps
                        .iter()
                        .any(|s| s.kind == "doc" && s.state == StepState::Done);
                    (o.status, o.stands) = if done {
                        ("✓ filled".into(), Some(Stands::Done))
                    } else {
                        ("comes with the description".into(), Some(Stands::Later))
                    };
                    o.body = lines;
                }
                ("SYNOPSIS", _) => {
                    let open = steps
                        .steps
                        .iter()
                        .find(|s| model::prototype(&s.kind) && model::open(s));
                    (o.status, o.stands) = match open {
                        None => ("✓ from the prototype".into(), Some(Stands::Done)),
                        Some(s) => (
                            format!("waits for {}", crate::words::step(s)),
                            Some(Stands::Waits),
                        ),
                    };
                    // The includes together, then the declaration on one line, as the header
                    // writes it (mandoc puts the return type on a line of its own).
                    o.body = lines
                        .into_iter()
                        .map(|b| match b {
                            Prose::Para(l) if !l.iter().all(|l| l.starts_with("#include")) => {
                                Prose::Para(vec![crate::blocks::prose::Line::joined(l, " ")])
                            }
                            b => b,
                        })
                        .collect();
                    o.lead = true;
                }
                (_, Some(k)) => {
                    let (status, stands) = stands_of(&steps, k, shown, &self.skipped);
                    o.status = status;
                    o.stands = Some(stands);
                    let paras = lines;
                    if *title == "DESCRIPTION" && paras.len() > 1 && stands != Stands::Now {
                        let n = paras.len() - 1;
                        o.folded = Some(if n == 1 {
                            "1 more paragraph folded on screen, it is on the page".into()
                        } else {
                            format!("{n} more paragraphs folded on screen, all of them on the page")
                        });
                        o.body = paras.into_iter().take(1).collect();
                    } else {
                        o.body = paras;
                    }
                }
                _ => {}
            }
            owned.push(o);
        }
        // The sections the step fills: what may be pulled, proposed, typed.
        let typed = |view: &Self, of: &FieldOf| -> Vec<String> {
            let (Some(e), Some(fill)) = (view.editing.as_ref(), fill.as_ref()) else {
                return Vec::new();
            };
            if e.at != fill.at {
                return Vec::new();
            }
            super::function::slots_of(step.as_ref().unwrap_or(&steps.steps[0]), fill)
                .into_iter()
                .find(|(o, _, _)| o == of)
                .map(|(_, at, n)| {
                    (0..n)
                        .map(|k| e.text.get(at + k).cloned().unwrap_or_default())
                        .collect()
                })
                .unwrap_or_default()
        };
        let value_of = |of: &FieldOf| -> Vec<String> {
            fill.as_ref()
                .and_then(|fl| fl.fields.iter().find(|x| x.of == *of))
                .map(|x| x.value.clone())
                .unwrap_or_default()
        };
        if kind == "doc" {
            let o = &mut owned[2];
            if let (Some(p), Some(c)) = (&pull, &carry) {
                o.pull = Some(self.owned_pull(p, c, false));
            }
            let mine = typed(self, &FieldOf::Doc { param: None });
            let shown_text = mine.first().cloned().unwrap_or_else(|| {
                value_of(&FieldOf::Doc { param: None })
                    .first()
                    .cloned()
                    .unwrap_or_default()
            });
            o.own = Some(OwnedOwn::Text("or write your own".into(), shown_text));
            if pull.is_none() {
                o.body.clear();
            }
        }
        if kind == "errors" {
            // RETURN VALUES: what the code says, written by the tool; the person's own beside it.
            let carry_rv = carry.as_ref().and_then(|c| {
                c.sections
                    .iter()
                    .find(|s| s.section == CarrySection::ReturnValues)
            });
            let not_offered =
                carry_rv.is_some_and(|s| !s.refused.is_empty() && !s.paragraphs.is_empty());
            let rv = &mut owned[3];
            if !rv.body.is_empty() {
                rv.proposed = Some((
                    "Written from the code".into(),
                    SourceKind::Measured,
                    crate::blocks::prose::words(&rv.body),
                    not_offered.then(|| {
                        "FreeBSD's RETURN VALUES is not offered here: Sony's function changes the value."
                            .to_string()
                    }),
                ));
            }
            let mine = typed(self, &FieldOf::ReturnsDoc);
            let shown_text = mine.first().cloned().unwrap_or_else(|| {
                value_of(&FieldOf::ReturnsDoc)
                    .first()
                    .cloned()
                    .unwrap_or_default()
            });
            rv.own = Some(OwnedOwn::Text("or write your own".into(), shown_text));
            let er = &mut owned[4];
            if let (Some(p), Some(c)) = (&pull, &carry) {
                er.pull = Some(self.owned_pull(p, c, true));
            }
            let mine = typed(self, &FieldOf::Error);
            let code = mine.first().cloned().unwrap_or_default();
            let when = mine.get(1).cloned().unwrap_or_default();
            er.own = Some(OwnedOwn::Add(
                "add one of your own".into(),
                vec![("error".into(), code), ("when".into(), when)],
                "Add, with a source".into(),
                None,
            ));
        }
        if kind == "see_also" {
            let see = fill
                .as_ref()
                .and_then(|fl| fl.see_also.clone())
                .unwrap_or_default();
            let o = &mut owned[5];
            let mut p = OwnedPull::default();
            for page in see.listed.iter() {
                p.items
                    .push((true, page.clone(), None, words_of("listed"), None, None));
                p.ids.push(page.clone());
            }
            for page in see.proposed.iter().filter(|x| !see.listed.contains(x)) {
                // ATL-59.17: what it shares with the function, by name.
                let why = see
                    .why
                    .iter()
                    .find(|w| w.page == *page)
                    .map_or_else(|| "proposed".into(), |w| crate::words::see_also_why(&w.why));
                p.items
                    .push((false, page.clone(), None, words_of(&why), None, None));
                p.ids.push(page.clone());
            }
            if let Some(r) = self.carry_refused.get("see_also") {
                p.refused.push(r.clone());
            }
            if !p.items.is_empty() {
                o.pull = Some(p);
            }
            o.own = Some(OwnedOwn::Add(
                "add a page".into(),
                vec![("page".into(), self.see_also.clone())],
                "Add the page".into(),
                None,
            ));
        }
        if let Some(r) = self
            .refused
            .as_ref()
            .filter(|r| r.at.function == f && r.manual)
        {
            if let Some(i) = SHOWN
                .iter()
                .position(|(_, by)| *by == Some(r.at.kind.as_str()))
            {
                let i = if r.at.kind == "errors" { 4 } else { i };
                owned[i].refusal = Some(r.why.clone());
            }
        }
        // Borrowed into the block.
        let items: Vec<Vec<PullItem>> = owned
            .iter()
            .map(|o| {
                o.pull
                    .as_ref()
                    .map(|p| {
                        p.items
                            .iter()
                            .map(|(ticked, label, value, text, note, refused)| PullItem {
                                ticked: *ticked,
                                label,
                                value: value.as_deref(),
                                text,
                                note: note.as_deref(),
                                refused: refused.as_deref(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let refused: Vec<Vec<&str>> = owned
            .iter()
            .map(|o| {
                o.pull
                    .as_ref()
                    .map(|p| p.refused.iter().map(String::as_str).collect())
                    .unwrap_or_default()
            })
            .collect();
        let fields: Vec<Vec<(&str, &str)>> = owned
            .iter()
            .map(|o| match &o.own {
                Some(OwnedOwn::Add(_, f, _, _)) => {
                    f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
                }
                _ => Vec::new(),
            })
            .collect();
        let sections: Vec<mp::Section> = owned
            .iter()
            .enumerate()
            .map(|(k, o)| mp::Section {
                title: &o.title,
                status: &o.status,
                stands: o.stands.unwrap_or(Stands::Later),
                body: &o.body,
                lead: o.lead,
                folded: o.folded.as_deref(),
                proposed: o
                    .proposed
                    .as_ref()
                    .map(|(title, kind, text, note)| Proposed {
                        title,
                        kind: *kind,
                        text,
                        note: note.as_deref(),
                    }),
                pull: o.pull.as_ref().map(|p| Pull {
                    title: p.title.as_deref(),
                    aside: p.aside.as_deref(),
                    note: p.note.as_deref(),
                    columns: p.columns,
                    items: &items[k],
                    more: p.more.as_deref(),
                    warning: p.warning.as_ref().map(|(a, b)| (a.as_str(), b.as_str())),
                    refused: &refused[k],
                }),
                own: o.own.as_ref().map(|own| match own {
                    OwnedOwn::Text(label, value) => Own::Text { label, value },
                    OwnedOwn::Add(label, _, button, why) => Own::Add {
                        label,
                        fields: &fields[k],
                        button,
                        why_not: why.as_deref(),
                    },
                }),
                refusal: o.refusal.as_deref(),
            })
            .collect();
        let _ = name;
        // A step newly shown brings the section it fills into view.
        let here = shown.map(|i| format!("{}:{}:{i}", f.library, f.function));
        let scroll_now = here.is_some() && self.manual_scrolled != here;
        self.manual_scrolled = here;
        let action = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ManualPage::new(egui::Id::new(("manual-material", &f)), &sections)
                    .scroll_now(scroll_now)
                    .show(ui)
            })
            .inner;
        let Some(action) = action else { return };
        let (Some(s), Some(fill)) = (step.as_ref(), fill.as_ref()) else {
            return;
        };
        let key = StepKey::of(&f, s);
        match action {
            ManualAction::Tick {
                section,
                item,
                ticked,
            } => {
                let id = owned[section]
                    .pull
                    .as_ref()
                    .and_then(|p| p.ids.get(item))
                    .cloned();
                let Some(id) = id else { return };
                if section == 5 {
                    self.see_also_edit(atlas, &f, id, ticked);
                    return;
                }
                let Some(p) = &pull else { return };
                if p.carried {
                    let edit = Edit::Paragraph {
                        function: f.clone(),
                        section: p.section,
                        paragraph: id,
                        ticked,
                    };
                    self.send_from_page(atlas, edit, &key);
                } else {
                    let mut chosen = p.ticked.clone();
                    if ticked {
                        chosen.push(id);
                    } else {
                        chosen.retain(|x| *x != id);
                    }
                    let order: Vec<&String> = p.items.iter().map(|(i, _)| i).collect();
                    chosen
                        .sort_by_key(|x| order.iter().position(|o| *o == x).unwrap_or(usize::MAX));
                    chosen.dedup();
                    self.ticks = Some(Ticks {
                        function: f.clone(),
                        section: p.section,
                        chosen,
                    });
                }
            }
            ManualAction::Typed {
                section,
                field,
                text,
            } => {
                if section == 5 {
                    self.see_also = text;
                    return;
                }
                let of = match section {
                    2 => FieldOf::Doc { param: None },
                    3 => FieldOf::ReturnsDoc,
                    _ => FieldOf::Error,
                };
                let Some(at) = &at else { return };
                let slot = super::function::slots_of(s, fill)
                    .into_iter()
                    .find(|(o, _, _)| *o == of)
                    .map(|(_, at, _)| at);
                let e = self.edit_of(at, s, fill);
                if let Some(slot) = slot {
                    if let Some(t) = e.text.get_mut(slot + field) {
                        *t = text;
                    }
                }
                if let Some(form) = &mut e.form {
                    form.read(atlas);
                }
            }
            ManualAction::Add { section } => {
                if section == 5 {
                    let page = self.see_also.trim().to_string();
                    if !page.is_empty() {
                        self.see_also_edit(atlas, &f, page, true);
                        self.see_also.clear();
                    }
                    return;
                }
                // An error of one's own: set with the card's source, as the card would set it.
                let Some(at) = &at else { return };
                let e = self.edit_of(at, s, fill);
                let source = e.form.as_ref().map(|f| f.source());
                match source {
                    Some(Ok((src, also))) => {
                        let slot = super::function::slots_of(s, fill)
                            .into_iter()
                            .find(|(o, _, _)| *o == FieldOf::Error);
                        if let Some((_, k, _)) = slot {
                            let text: Vec<String> = (0..2)
                                .map(|j| e.text.get(k + j).cloned().unwrap_or_default())
                                .collect();
                            match FieldOf::Error.edit(&f, &text, Some(src), also) {
                                Ok(edit) => self.send_from_page(atlas, edit, &key),
                                Err(why) => {
                                    self.refused = Some(CardRefused {
                                        at: key,
                                        why: crate::words::plain(&why),
                                        manual: true,
                                    })
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(c) = e.form.as_mut().filter(|c| !c.is_open()) {
                            c.open(crate::words::Opened::Required);
                        }
                        self.refused = Some(CardRefused {
                            at: key,
                            why: "Say how you know it first: pick its source in the panel on the right."
                                .into(),
                            manual: true,
                        });
                    }
                }
            }
        }
    }

    /// What a section offers to pull, as the page draws it.
    fn owned_pull(&self, p: &Pulling, c: &CarryView, errors: bool) -> OwnedPull {
        let s = c.sections.iter().find(|s| s.section == p.section);
        let mut out = OwnedPull {
            title: Some(format!("Pull from FreeBSD's {}", p.page)),
            columns: errors,
            ..OwnedPull::default()
        };
        if errors {
            out.note = Some(
                "The function returns 0x80020000 | errno, so each error is shown with the value \
                 a caller gets back."
                    .into(),
            );
            out.warning = Some((
                "not measured".into(),
                "Which of these the console returns is unknown: the page says \"as FreeBSD lists \
                 them\"."
                    .into(),
            ));
        }
        let Some(s) = s else { return out };
        for (k, para) in s.paragraphs.iter().enumerate() {
            let ticked = p.ticked.contains(&para.id);
            // Its Markdown read back into the structure mandoc gives it (a list in the paragraph
            // set in); its lines as rendered where mandoc wrote no Markdown.
            let text = if para.markdown.is_empty() {
                let lines: Vec<&str> = para
                    .rendered
                    .iter()
                    .map(|l| l.trim())
                    .filter(|l| !l.is_empty())
                    .collect();
                words_of(&lines.join(" "))
            } else {
                let lines: Vec<&str> = para.markdown.iter().map(String::as_str).collect();
                crate::blocks::prose::of_markdown(&lines)
            };
            let note = (!para.default).then(|| {
                if para.lacking.is_empty() {
                    "Left out by default.".to_string()
                } else {
                    format!(
                        "Left out: it names {}, which this function lacks.",
                        para.lacking.join(", ")
                    )
                }
            });
            let (label, value) = match &para.error {
                Some(e) => (e.code.clone(), e.value.map(|v| format!("0x{v:08x}"))),
                None => (format!("{}.", k + 1), None),
            };
            out.items.push((
                ticked,
                label,
                value,
                text,
                note,
                para.refused.as_deref().map(crate::words::plain),
            ));
            out.ids.push(para.id.clone());
        }
        for r in &s.refused {
            out.refused.push(crate::words::plain(r));
        }
        if errors && out.items.len() > 6 {
            let n = out.items.len() - 4;
            let all = out.items.iter().skip(4).all(|i| i.0);
            out.more = Some(if all {
                format!("and {n} more from the page, all ticked")
            } else {
                format!("and {n} more from the page")
            });
        }
        out
    }

    /// A page under SEE ALSO listed, or no longer: a reference between pages, it takes no source.
    fn see_also_edit(&mut self, atlas: &mut dyn Atlas, f: &FunctionId, page: String, listed: bool) {
        let edit = Edit::SeeAlso {
            function: f.clone(),
            page,
            listed,
        };
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => {
                self.carry_refused.remove("see_also");
            }
            Err(r) => {
                self.carry_refused
                    .insert("see_also".into(), crate::words::refusal(&r));
            }
        }
    }

    /// An edit made on the page; its refusal shown on the page, beside the section.
    fn send_from_page(&mut self, atlas: &mut dyn Atlas, edit: Edit, key: &StepKey) {
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => {
                self.refused = None;
                self.ticks = None;
            }
            Err(r) => {
                self.refused = Some(CardRefused {
                    at: key.clone(),
                    why: crate::words::refusal(&r),
                    manual: true,
                })
            }
        }
    }

    /// FreeBSD's page on demand, in the evidence column's place (board `Errors`): the page matched
    /// and what the function's page takes of each section, the current step's pulled from here;
    /// where none matches, the two ways on. `aside` is set back to the evidence by its button;
    /// `material` asked to be the manual page by the first way on.
    #[allow(clippy::too_many_arguments)]
    pub fn freebsd_panel(
        &mut self,
        ui: &mut Ui,
        _t: &Tokens,
        atlas: &mut dyn Atlas,
        sel: &mut Selection,
        aside: &mut Aside,
        manual: &mut bool,
    ) {
        let Some(f) = sel.function.clone() else {
            crate::views::quiet(ui, "choose a function");
            return;
        };
        let rev = atlas.revision();
        let carry = atlas.carry(rev, &f);
        let pages = atlas.pages_of(rev, &f);
        let steps = atlas.steps(rev, &f).ok();
        let kind = steps
            .as_ref()
            .and_then(|s| self.step_shown(s, sel).map(|i| s.steps[i].kind.clone()))
            .unwrap_or_default();
        let id = egui::Id::new(("freebsd-panel", &f));
        if crate::cache::loading(&carry) || crate::cache::loading(&pages) {
            FreebsdPage::new(id, FreebsdState::Loading).show(ui);
            return;
        }
        let page = pages.ok().and_then(|p| p.freebsd);
        let carry = carry.ok();
        let matched = carry.as_ref().and_then(|c| c.matched.clone());
        let action = match (&page, &matched) {
            (Some(pg), Some(m)) => {
                let read = atlas.manual(rev, pg).ok();
                let label = m.rsplit(" · ").next().unwrap_or("").to_string();
                let tree = label.split(" @ ").next().unwrap_or(&label).to_string();
                // ATL-59.14: a tab for each tree that has the page, the one read the matched
                // tree's until another is chosen; what the function's page takes comes from the
                // matched tree alone.
                let trees: Vec<String> = match read.as_ref().map(|p| &p.trees) {
                    Some(t) if !t.is_empty() => t.iter().map(|t| t.tree.clone()).collect(),
                    _ => vec![tree.clone()],
                };
                let shown_tree = self
                    .freebsd_tree
                    .as_ref()
                    .filter(|(g, t)| *g == f && trees.contains(t))
                    .map_or_else(|| tree.clone(), |(_, t)| t.clone());
                let elsewhere = shown_tree != tree;
                let markdown = read.as_ref().map(|p| {
                    p.trees
                        .iter()
                        .find(|t| t.tree == shown_tree)
                        .map_or_else(|| p.markdown.clone(), |t| t.markdown.clone())
                });
                let sections = markdown
                    .as_ref()
                    .map(|md| page_sections(std::slice::from_ref(md)))
                    .unwrap_or_default();
                let how = m
                    .split_once(", ")
                    .map(|(_, h)| h.rsplit_once(" · ").map_or(h, |(h, _)| h))
                    .unwrap_or("");
                let how = how.strip_prefix("matched by measurement: ").unwrap_or(how);
                let matches = Some(if how.starts_with("matched by a person") {
                    "chosen by you, not matched".to_string()
                } else {
                    format!("matches this function: {}", crate::words::plain(how))
                });
                let c = carry.as_ref();
                let section_of =
                    |title: &str| c.and_then(|c| c.sections.iter().find(|s| s.title == title));
                let owned: Vec<OwnedRow> = sections
                    .iter()
                    .map(|(h, lines)| {
                        let text = lines.clone();
                        let s = section_of(h);
                        let step = !elsewhere
                            && matches!(
                                (kind.as_str(), h.as_str()),
                                ("doc", "DESCRIPTION") | ("errors", "ERRORS")
                            );
                        let (aside, status, pulled, button) = match (h.as_str(), s) {
                            ("NAME", _) => (
                                None,
                                "yours comes from the description".to_string(),
                                false,
                                None,
                            ),
                            ("SYNOPSIS", _) => (
                                None,
                                "yours comes from the prototype".to_string(),
                                false,
                                None,
                            ),
                            ("SEE ALSO", _) => (None, "named under yours".to_string(), false, None),
                            _ if elsewhere => (None, crate::words::pulls_from(&tree), false, None),
                            (_, Some(s))
                                if !s.refused.is_empty()
                                    && !s.carried
                                    && s.section == CarrySection::ReturnValues =>
                            {
                                (None, "not offered: Sony's differ".to_string(), false, None)
                            }
                            (_, Some(s)) => {
                                let n = s.paragraphs.len();
                                let what = if s.by_entry { "entries" } else { "paragraphs" };
                                let one = if s.by_entry { "entry" } else { "paragraph" };
                                let count = if n == 1 {
                                    format!("1 {one}")
                                } else {
                                    format!("{n} {what}")
                                };
                                let ticked = s.paragraphs.iter().filter(|p| p.ticked).count();
                                let aside = if step {
                                    Some(if h == "ERRORS" {
                                        "the list for this step".to_string()
                                    } else {
                                        "the text for this step".to_string()
                                    })
                                } else {
                                    Some(count)
                                };
                                let button = (step && !s.carried && s.refused.is_empty())
                                    .then(|| format!("Pull into {h}"));
                                if s.carried {
                                    (aside, format!("{ticked} pulled"), true, None)
                                } else {
                                    (aside, "not pulled".to_string(), false, button)
                                }
                            }
                            _ => (None, "never pulled".to_string(), false, None),
                        };
                        (h.clone(), aside, status, pulled, step, button, text)
                    })
                    .collect();
                // The sections nothing of the function's page takes, one row (board `Errors`).
                let mut owned = owned;
                let never: Vec<usize> = owned
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| o.2 == "never pulled")
                    .map(|(k, _)| k)
                    .collect();
                if never.len() > 1 {
                    let titles: Vec<String> = never.iter().map(|k| owned[*k].0.clone()).collect();
                    let text: Vec<Prose> = never
                        .iter()
                        .flat_map(|k| {
                            let o = &owned[*k];
                            std::iter::once(Prose::Heading(o.0.clone())).chain(o.6.iter().cloned())
                        })
                        .collect();
                    let first = never[0];
                    owned[first].0 = titles.join(", ");
                    owned[first].6 = text;
                    for k in never.iter().skip(1).rev() {
                        owned.remove(*k);
                    }
                }
                let rows: Vec<PageRow> = owned
                    .iter()
                    .map(|o| PageRow {
                        title: &o.0,
                        aside: o.1.as_deref(),
                        status: &o.2,
                        pulled: o.3,
                        step: o.4,
                        button: o.5.as_deref(),
                        text: &o.6,
                    })
                    .collect();
                let name = format!("{}({})", pg.name, pg.section);
                let tabs: Vec<(&str, bool)> = trees
                    .iter()
                    .map(|t| (t.as_str(), *t == shown_tree))
                    .collect();
                let action = FreebsdPage::new(
                    id,
                    FreebsdState::Page {
                        name: &name,
                        trees: &tabs,
                        matches: matches.as_deref(),
                        rows: &rows,
                    },
                )
                .show(ui);
                if let Some(FreebsdAction::Pull(k)) = &action {
                    let section = match owned.get(*k).map(|o| o.0.as_str()) {
                        Some("DESCRIPTION") => Some(CarrySection::Description),
                        Some("ERRORS") => Some(CarrySection::Errors),
                        Some("RETURN VALUES") => Some(CarrySection::ReturnValues),
                        _ => None,
                    };
                    if let Some(section) = section {
                        // What the manual page ticks, where it is this section's; else what is
                        // chosen by default.
                        let plain = Edit::Carry {
                            function: f.clone(),
                            section,
                            carried: true,
                            chosen: None,
                        };
                        let edit = c
                            .and_then(|c| pulling(c, &kind, self.ticks.as_ref()))
                            .filter(|p| p.section == section)
                            .and_then(|p| p.edit(&f, Some(&plain)))
                            .unwrap_or(plain);
                        let key = steps.as_ref().and_then(|s| {
                            s.steps
                                .iter()
                                .find(|x| x.kind == kind)
                                .map(|x| StepKey::of(&f, x))
                        });
                        if let Some(key) = key {
                            self.send_from_page(atlas, edit, &key);
                        }
                    }
                }
                if let Some(FreebsdAction::Copy) = &action {
                    if let Some(md) = &markdown {
                        ui.ctx().copy_text(crate::views::manual::plain_text(md));
                    }
                }
                if let Some(FreebsdAction::Tree(k)) = &action {
                    if let Some(t) = trees.get(*k) {
                        self.freebsd_tree = Some((f.clone(), t.clone()));
                    }
                }
                action
            }
            _ => {
                let typed = self.point_at.clone();
                let source = self.point_source(atlas, &f);
                let refusal = self.point_refused.clone();
                let action = FreebsdPage::new(
                    id,
                    FreebsdState::None {
                        why: "No page describes a function that takes these arguments and is reached this way.",
                        how: Some("The tool matches by what the code does and by the name, and no page of the pinned FreeBSD trees fits either."),
                        page: &typed,
                        source: source.as_ref().map(|(kind, text, open)| crate::blocks::SourceRow {
                            kind: *kind,
                            text,
                            required: true,
                            open: *open,
                        }),
                        refusal: refusal.as_deref(),
                    },
                )
                .show(ui);
                match &action {
                    Some(FreebsdAction::Typed(text)) => {
                        self.point_at = text.clone();
                        self.point_refused = None;
                    }
                    Some(FreebsdAction::UseIt) => self.use_page(atlas, &f),
                    Some(FreebsdAction::ChangeSource) => {
                        if let Some(c) = &mut self.point_form {
                            c.toggle();
                        }
                    }
                    _ => {}
                }
                action
            }
        };
        match action {
            Some(FreebsdAction::Back) => *aside = Aside::Evidence,
            Some(FreebsdAction::Write) => *manual = true,
            _ => {}
        }
    }

    /// Who says the page pointed at fits: the source form of the function's `freebsd_page`, drawn
    /// under the panel, with the shared guidance where nothing matches.
    fn point_source(
        &mut self,
        atlas: &mut dyn Atlas,
        f: &FunctionId,
    ) -> Option<(Option<crate::theme::SourceKind>, String, bool)> {
        let of = atlas_api::FormFor::Part {
            function: f.clone(),
            part: FieldOf::FreebsdPage.part(),
        };
        let choice = self
            .point_form
            .get_or_insert_with(|| crate::components::SourceChoice::new(of.clone(), None));
        choice.about(of, None);
        choice.read(&*atlas);
        Some(crate::components::source_words(choice))
    }

    /// The page typed used as the function's FreeBSD page, with its source: one edit.
    fn use_page(&mut self, atlas: &mut dyn Atlas, f: &FunctionId) {
        let text = self.point_at.trim().to_string();
        let source = self.point_form.as_ref().map(|c| c.source());
        let edit = match source {
            Some(Ok((src, also))) => FieldOf::FreebsdPage.edit(f, &[text], Some(src), also),
            Some(Err(_)) | None => {
                if let Some(c) = self.point_form.as_mut().filter(|c| !c.is_open()) {
                    c.open(crate::words::Opened::Required);
                }
                Err(
                    "Say how you know the page fits first: pick its source in the panel that opened."
                        .into(),
                )
            }
        };
        let edit = match edit {
            Ok(e) => e,
            Err(why) => {
                self.point_refused = Some(crate::words::plain(&why));
                return;
            }
        };
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => {
                self.point_refused = None;
                self.point_at.clear();
            }
            Err(r) => self.point_refused = Some(crate::words::refusal(&r)),
        }
    }
}

/// The page a step's card asks to read in the evidence's place: its FreeBSD page, where matched.
pub fn freebsd_page_of(atlas: &dyn Atlas, f: &FunctionId) -> Option<PageId> {
    atlas.pages_of(atlas.revision(), f).ok()?.freebsd
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rendered_page_is_cut_into_its_sections_and_paragraphs() {
        let page = vec![
            "TITLE(3) - Library Functions Manual\n\n# NAME\n\n**f** - does\n\n# DESCRIPTION\n\n\
             one\nline\n\ntwo\n\n# ERRORS\n\n`ORBIS_KERNEL_ERROR_EINVAL` (0x80020016)\n\n> bad.\n"
                .to_string(),
        ];
        let para = |l: &str| Prose::Para(vec![l.into()]);
        let expected = vec![
            ("NAME".to_string(), vec![para("f - does")]),
            (
                "DESCRIPTION".to_string(),
                vec![para("one line"), para("two")],
            ),
            (
                "ERRORS".to_string(),
                vec![Prose::Tag {
                    tag: "ORBIS_KERNEL_ERROR_EINVAL (0x80020016)".into(),
                    body: vec![para("bad.")],
                }],
            ),
        ];
        assert_eq!(expected, page_sections(&page));
        // The result gives the page line by line (`FunctionResult::page`), its empty lines empty
        // strings: read alike. The control: those empty lines dropped (as `str::lines` of an
        // empty string drops them, the cause of the page read as one paragraph a section) is
        // not the page.
        let by_line: Vec<String> = page[0].lines().map(str::to_string).collect();
        assert_eq!(expected, page_sections(&by_line));
        let dropped: Vec<String> = by_line.iter().filter(|l| !l.is_empty()).cloned().collect();
        assert_ne!(expected, page_sections(&dropped));
        // Control: a page with no heading has no section.
        assert!(page_sections(&["no heading here".to_string()]).is_empty());
    }

    fn pulling_of(ticked: &[&str], defaults: &[&str], by_entry: bool) -> Pulling {
        Pulling {
            section: if by_entry {
                CarrySection::Errors
            } else {
                CarrySection::Description
            },
            page: "rename(2)".into(),
            carried: false,
            by_entry,
            items: if by_entry {
                ["EINVAL", "EAGAIN", "EFAULT"]
                    .iter()
                    .map(|c| (c.to_string(), c.to_string()))
                    .collect()
            } else {
                (1..=5)
                    .map(|k| (format!("p{k}"), format!("{k}.")))
                    .collect()
            },
            ticked: ticked.iter().map(|s| s.to_string()).collect(),
            defaults: defaults.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn what_is_ticked_is_proposed_in_the_board_s_words() {
        let p = pulling_of(&["p1", "p2", "p3", "p4"], &["p1", "p2", "p3", "p4"], false);
        assert_eq!("Paragraphs 1 to 4 of FreeBSD's DESCRIPTION", p.words());
        assert!(p.reason().ends_with("The proposal leaves out paragraph 5."));
        let f = FunctionId {
            library: "l".into(),
            function: "n".into(),
        };
        let take = Edit::Carry {
            function: f.clone(),
            section: CarrySection::Description,
            carried: true,
            chosen: None,
        };
        // The default ticked is the proposal's own edit.
        assert_eq!(Some(take.clone()), p.edit(&f, Some(&take)));
        // Control: another tick is carried as ticked.
        let q = pulling_of(&["p1", "p3"], &["p1", "p2", "p3", "p4"], false);
        assert_eq!("Paragraphs 1, 3 of FreeBSD's DESCRIPTION", q.words());
        assert_eq!(
            Some(Edit::Carry {
                function: f.clone(),
                section: CarrySection::Description,
                carried: true,
                chosen: Some(vec!["p1".into(), "p3".into()]),
            }),
            q.edit(&f, Some(&take))
        );
        let e = pulling_of(&["EINVAL", "EAGAIN"], &["EINVAL", "EAGAIN"], true);
        assert_eq!(
            "2 errors of FreeBSD's ERRORS, as the values it returns",
            e.words()
        );
        assert!(
            e.reason().ends_with("The proposal leaves out EFAULT."),
            "{}",
            e.reason()
        );
        // Control: nothing ticked takes nothing.
        assert_eq!(None, pulling_of(&[], &["p1"], false).edit(&f, Some(&take)));
    }

    /// ATL-57's correction (owner, 2026-10-10): an ERRORS that is no errno-wrapper's is pulled
    /// paragraph by paragraph, as FreeBSD's page writes it, as before ATL-57; a wrapper's entry by
    /// entry. The control: a section with no paragraph pulls nothing.
    #[test]
    fn an_errors_section_that_is_no_wrapper_s_is_pulled_by_paragraph() {
        let f = FunctionId {
            library: "l".into(),
            function: "n".into(),
        };
        let paragraph = |id: &str| atlas_api::Paragraph {
            id: id.into(),
            rendered: vec![format!("{id} text")],
            markdown: vec![],
            ticked: true,
            default: true,
            lacking: vec![],
            refused: None,
            error: None,
        };
        let view = |paragraphs: Vec<atlas_api::Paragraph>, by_entry: bool| CarryView {
            function: f.clone(),
            matched: Some("rename(2), matched by its name".into()),
            missing: None,
            sections: vec![atlas_api::CarriedSection {
                section: CarrySection::Errors,
                title: "ERRORS".into(),
                carried: false,
                paragraphs,
                preview: vec![],
                refused: vec![],
                by_entry,
            }],
        };
        let c = view(vec![paragraph("p1"), paragraph("p2")], false);
        let p = pulling(&c, "errors", None).expect("pulled by paragraph");
        assert!(!p.by_entry);
        assert_eq!(vec!["p1".to_string(), "p2".into()], p.defaults);
        assert_eq!("Paragraphs 1 to 2 of FreeBSD's ERRORS", p.words());
        assert!(
            pulling(&view(vec![], false), "errors", None).is_none(),
            "control"
        );
    }
}
