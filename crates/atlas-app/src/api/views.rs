// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What each view of the session answers, serialised as ps4-abi's serve answered its routes
//! (docs/serve-api.md there, carried from abi-serve's views.rs at ps4-abi f6c51e4): one call of the
//! session, serialised as it is. [`crate::api`] translates them into atlas-api's types. ⚠ Nothing is
//! computed here.

use std::path::Path;

use crate::launch::under;
use crate::layouts::{self, LayoutView, Named};
use crate::marks::View;
use crate::workbench::{CardFrom, CodeView, SourceWith, Target, Workbench};
use crate::Part;
use serde::Serialize;
use serde_json::{json, Value};

/// A route's refusal: the status, why, and what else its body carries beside `refused` (a save's
/// conflict names the files it refused, ABI-136.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: u16,
    pub why: String,
    /// An object whose keys the body carries beside `refused`; `None` for most refusals.
    pub also: Option<Value>,
}

impl Refused {
    /// The body answered: `{"refused": why}`, and the keys of `also`.
    pub fn body(&self) -> Value {
        let mut body = json!({ "refused": self.why });
        if let (Some(Value::Object(also)), Some(out)) = (&self.also, body.as_object_mut()) {
            for (k, v) in also {
                if k != "refused" {
                    out.insert(k.clone(), v.clone());
                }
            }
        }
        body
    }

    /// A refusal read back from its body, as a front end reads it.
    pub fn from_body(status: u16, body: &Value) -> Refused {
        let mut also = body.clone();
        if let Some(o) = also.as_object_mut() {
            o.remove("refused");
        }
        let empty = also.as_object().is_none_or(|o| o.is_empty());
        Refused {
            status,
            why: body["refused"].as_str().unwrap_or("").to_string(),
            also: (!empty).then_some(also),
        }
    }
}

/// What a route answers: its body, or a refusal.
pub type Answer = Result<Value, Refused>;

/// 404: what the route names does not exist.
pub fn missing(why: impl Into<String>) -> Refused {
    Refused {
        status: 404,
        why: why.into(),
        also: None,
    }
}

/// 422: abi-session refused the request, with its reason.
pub fn refused(why: impl Into<String>) -> Refused {
    Refused {
        status: 422,
        why: why.into(),
        also: None,
    }
}

// --- the code's types as serve serialised them (ps4-abi's derives, which atlas-decomp's types no
// longer carry: atlas-api's types are the boundary) ---------------------------------------------

/// What a line of the C rests on: its kind, its mark and its words.
pub fn said_json(s: &crate::code::Said) -> Value {
    json!({"kind": s.kind(), "mark": s.mark().to_string(), "words": s.words()})
}

/// Where following a line leads, tagged by `kind`, a bare target carrying its `address`.
pub fn jump_json(j: &atlas_decomp::listing::Jump) -> Value {
    use atlas_decomp::listing::Jump;
    match j {
        Jump::Local(address) => json!({"kind": "local", "address": address}),
        Jump::Export { address, nids } => {
            json!({"kind": "export", "address": address, "nids": nids})
        }
        Jump::Import { nid, library } => {
            json!({"kind": "import", "nid": nid, "library": library})
        }
        Jump::Function {
            address,
            end,
            callers,
        } => json!({"kind": "function", "address": address, "end": end, "callers": callers}),
        Jump::Address(address) => json!({"kind": "address", "address": address}),
    }
}

/// One function's C as decomp read it.
pub fn pseudo_json(p: &atlas_decomp::c::Pseudo) -> Value {
    let lines: Vec<Value> = p
        .lines
        .iter()
        .map(|l| {
            let tokens: Vec<Value> = l
                .tokens
                .iter()
                .map(|t| {
                    let mut o = json!({
                        "kind": t.kind,
                        "text": t.text,
                        "said": t.said.as_ref().map(said_json),
                    });
                    if let Some(local) = &t.local {
                        o["local"] = json!(local);
                    }
                    if let Some(g) = t.global {
                        o["global"] = json!(g);
                    }
                    if t.person {
                        o["person"] = json!(true);
                    }
                    if let Some(v) = t.value {
                        o["value"] = json!(v);
                    }
                    o
                })
                .collect();
            let calls: Vec<Value> = l
                .calls
                .iter()
                .map(|c| {
                    json!({"name": c.name, "said": said_json(&c.said),
                           "jump": c.jump.as_ref().map(jump_json)})
                })
                .collect();
            json!({"tokens": tokens, "calls": calls})
        })
        .collect();
    let values: Vec<Value> = p
        .values
        .iter()
        .map(|v| {
            let mut o = json!({"variable": v.variable, "writes": v.writes, "line": v.line});
            if let Some(s) = &v.storage {
                o["storage"] = json!(s);
            }
            o
        })
        .collect();
    json!({
        "name": p.name,
        "address": p.address,
        "said": said_json(&p.said),
        "lines": lines,
        "warnings": p.warnings,
        "annotations": p.annotations,
        "values": values,
    })
}

/// The listing's lines.
pub fn lines_json(lines: &[atlas_decomp::listing::Line]) -> Value {
    Value::Array(
        lines
            .iter()
            .map(|l| {
                json!({"address": l.address, "spans": l.spans,
                       "jump": l.jump.as_ref().map(jump_json), "marks": l.marks})
            })
            .collect(),
    )
}

/// A call's card.
pub fn card_json(c: &crate::workbench::Card) -> Value {
    json!({
        "library": c.library,
        "function": c.function,
        "name": c.name,
        "state": c.state,
        "said": said_json(&c.said),
        "signature": c.signature,
        "doc": c.doc,
        "from": c.from,
        "follow": c.follow,
        "followable": c.followable,
    })
}

/// `v` as JSON.
fn to<T: Serialize>(v: &T) -> Answer {
    serde_json::to_value(v).map_err(|e| Refused {
        status: 500,
        why: e.to_string(),
        also: None,
    })
}

// --- the Launcher ---------------------------------------------------------------------------------

/// `GET /api/choices`: [`crate::launch::choices`].
pub fn choices(root: &Path) -> Answer {
    to(&crate::launch::choices(root, &under(root, "sets")))
}

/// `GET /api/sets/{set}`: [`crate::launch::set`].
pub fn set(root: &Path, name: &str) -> Answer {
    crate::launch::set(root, &under(root, "sets"), name)
        .map_err(missing)
        .and_then(|s| to(&s))
}

/// `GET /api/store`: the store's groups ([`atlas_project::store::Store::groups`]) and its root as
/// it was given.
pub fn store(store: Option<&Path>) -> Answer {
    let store = store.ok_or_else(|| {
        missing("no store is configured: `store init <dir>` makes one (decision-32)")
    })?;
    let groups = atlas_project::store::Store::open(store)
        .and_then(|s| s.groups())
        .map_err(|e| missing(e.to_string()))?;
    Ok(json!({
        "root": store.display().to_string(),
        "groups": groups
            .iter()
            .map(|g| json!({"group": g.group, "files": g.files, "bytes": g.bytes}))
            .collect::<Vec<_>>(),
    }))
}

/// `GET /api/index`: [`atlas_generate::reader::Site::index`].
pub fn index(site: &atlas_generate::reader::Site) -> Answer {
    to(&site.index)
}

/// `GET /api/libraries/{library}/progress`: the library's [`atlas_generate::reader::LibraryPage`].
pub fn library_progress(site: &atlas_generate::reader::Site, library: &str) -> Answer {
    let page = site
        .libraries
        .iter()
        .find(|l| l.summary.library == library)
        .ok_or_else(|| missing(format!("no library {library} is measured")))?;
    to(page)
}

/// `GET /api/runs`: [`atlas_shared::runs::run_ids`] of the repository's hardware/, which
/// [`crate::Session::console_runs`] reads beside names/.
pub fn runs(root: &Path) -> Answer {
    to(&atlas_shared::runs::run_ids(&under(root, "hardware")))
}

// --- the Workbench: where a request is -------------------------------------------------------------

/// Make `library` current: a route names what it reads, and the way back is the browser's
/// (ABI-136.15).
pub fn library(wb: &mut Workbench, library: &str) -> Result<(), Refused> {
    wb.unmeasured = None;
    if wb.session.library() != library {
        wb.open_library(library).map_err(missing)?;
    }
    Ok(())
}

/// Show `function` of `library` in the code views, as a place's URL names it: an export by its NID,
/// or `fn_<address>`, a function start the image does not export ([`Workbench::show`]); in a
/// library nothing measures, read-only (ABI-136.22).
/// The function shown, and token `at` of its C checked to read `expect` where the page sent one
/// ([`Workbench::expect_token`]).
pub fn fresh(
    wb: &mut Workbench,
    lib: &str,
    function: &str,
    (line, token): (usize, usize),
    expect: Option<&str>,
) -> Result<(), Refused> {
    shown(wb, lib, function)?;
    match expect {
        Some(text) => wb.expect_token(line, token, text).map_err(refused),
        None => Ok(()),
    }
}

pub fn shown(wb: &mut Workbench, lib: &str, function: &str) -> Result<(), Refused> {
    if !wb.is_measured(lib) {
        return wb.show(lib, function).map_err(missing);
    }
    library(wb, lib)?;
    if !function.starts_with("fn_") {
        return self::function(wb, lib, function);
    }
    wb.show(lib, function).map_err(missing)
}

/// Make function `nid` of `library` the selected one.
pub fn function(wb: &mut Workbench, lib: &str, nid: &str) -> Result<(), Refused> {
    library(wb, lib)?;
    let i = wb
        .marks()
        .rows
        .iter()
        .position(|r| r.nid == nid)
        .ok_or_else(|| missing(format!("{lib} measures no function {nid}")))?;
    wb.select(i);
    // The export is what the code shows, whatever a place's URL showed before.
    wb.unexported = None;
    Ok(())
}

/// Make layout `key` of `library` the selected one.
pub fn layout(wb: &mut Workbench, lib: &str, key: &str) -> Result<(), Refused> {
    library(wb, lib)?;
    let i = wb
        .layouts()
        .rows
        .iter()
        .position(|r| r.key == key)
        .ok_or_else(|| missing(format!("{lib} has no layout {key}")))?;
    wb.select_layout(i);
    Ok(())
}

/// A [`View`] by its word.
pub fn view(word: &str) -> Result<View, Refused> {
    View::ALL
        .into_iter()
        .find(|v| v.word() == word || serde_json::to_value(v).ok() == Some(json!(word)))
        .ok_or_else(|| refused(format!("no view {word}")))
}

/// A [`LayoutView`] by its word.
pub fn layout_view(word: &str) -> Result<LayoutView, Refused> {
    LayoutView::ALL
        .into_iter()
        .find(|v| v.word() == word || serde_json::to_value(v).ok() == Some(json!(word)))
        .ok_or_else(|| refused(format!("no layout view {word}")))
}

// --- the Workbench's function view ----------------------------------------------------------------

/// `GET /api/libraries/{library}/functions`: the list, [`Workbench::entries`], each row it points
/// at, [`crate::marks::Marks::rows`], and [`Workbench::progress_line`].
pub fn functions(wb: &mut Workbench, lib: &str, view: View, search: &str) -> Answer {
    library(wb, lib)?;
    wb.set_view(view);
    wb.set_search(search);
    Ok(json!({
        "entries": entries_of(to(&wb.entries())?, lib),
        "rows": to(&wb.marks().rows)?,
        "progress": wb.progress_line(),
    }))
}

/// The entries of `library` alone. The workbench lists every library the session has opened, and
/// it opens others on its own (a flow proposal reaches an import's library, ABI-143), while `rows`
/// are the named library's: an entry of another library indexes rows this answer does not hold.
pub fn entries_of(entries: Value, library: &str) -> Value {
    match entries {
        Value::Array(all) => Value::Array(
            all.into_iter()
                .filter(|e| e["library"] == library)
                .collect(),
        ),
        other => other,
    }
}

/// `GET .../functions/{nid}/declaration`: [`Workbench::header_block`], [`Workbench::status`],
/// [`Workbench::version_bar`], and [`crate::Session::declaration`], the declaration part by
/// part, each with what it rests on (its status's word and mark).
pub fn declaration(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    Ok(json!({
        "header": wb.header_block(nid),
        "status": wb.status(),
        "versions": wb.version_bar(),
        "declaration": to(&wb.session.declaration(nid))?,
        // ABI-159: libc's declaration of a function linked by libc, with its page; `null` for one
        // in the naming queue.
        "libc": to(&wb.session.libc_declaration(nid))?,
    }))
}

/// `GET .../functions/{nid}/findings`: [`Workbench::findings`].
pub fn findings(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.findings())
}

/// `GET .../functions/{nid}/progress`: the function's progress entry as
/// [`atlas_generate::reader::entry_view`] shows it; `null` where progress has no row for it.
pub fn progress(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    let marks = wb.marks();
    to(&marks
        .function_progress(nid)
        .map(atlas_generate::reader::entry_view))
}

/// `GET .../functions/{nid}/parameters`: [`Workbench::parameters`].
pub fn parameters(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    let (head, params) = wb.parameters(nid);
    Ok(json!({
        "head": to(&head)?,
        "params": to(&params)?,
        "forms": {
            "source": crate::workbench::SOURCE_FORMS,
            "doc": crate::workbench::DOC_SOURCE_FORMS,
        },
    }))
}

/// `GET .../functions/{nid}/name-check?name=`: [`crate::Session::name_check`], the check
/// naming the function makes, asked as the name is typed.
pub fn name_check(wb: &mut Workbench, lib: &str, nid: &str, name: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.session.name_check(nid, name).map_err(|r| refused(r.0))?)
}

/// `GET /api/unsaved`: [`crate::Session::unsaved`], every unsaved edit of every library open.
pub fn unsaved(wb: Option<&mut Workbench>) -> Answer {
    match wb {
        Some(wb) => to(&wb.session.unsaved()),
        None => to(&crate::unsaved::Unsaved::of(Vec::new())),
    }
}

/// `POST .../params/{position}/unsure`: [`crate::Session::toggle_param_unsure`].
pub fn param_unsure(wb: &mut Workbench, lib: &str, nid: &str, i: usize) -> Answer {
    function(wb, lib, nid)?;
    wb.session
        .toggle_param_unsure(nid, i)
        .map_err(|r| refused(r.0))?;
    Ok(json!(null))
}

/// `GET .../functions/{nid}/see-also`: [`crate::Session::see_also_proposals`].
pub fn see_also(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.session.see_also_proposals(nid))
}

/// `GET .../functions/{nid}/arity`: [`crate::Session::arity_choice`], what the arity step
/// offers (decision-39), and the forms its source is typed in.
pub fn arity(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    let choice = wb
        .session
        .arity_choice(nid)
        .ok_or_else(|| refused("nothing measured this function: no arity to choose"))?;
    let mut out = to(&choice)?;
    out["forms"] = serde_json::json!(crate::workbench::ARITY_SOURCE_FORMS);
    Ok(out)
}

/// `GET .../functions/{nid}/steps`: [`crate::steps::of`], every step that settles the
/// function, from its progress entry and its findings as `.../findings` serves them.
pub fn steps(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    let marks = wb.marks();
    let findings = wb.findings();
    to(&crate::steps::of(
        &wb.session,
        nid,
        marks.function_progress(nid),
        &findings,
    ))
}

/// `GET .../functions/{nid}/manual`: [`Workbench::manual_page`], `width` columns wide.
pub fn manual(wb: &mut Workbench, lib: &str, nid: &str, width: usize) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.manual_page(nid, width))
}

/// `GET /api/libraries/{library}/versions`: [`Workbench::version_bar`],
/// [`crate::Session::platforms`], [`crate::versions::firmwares`] and, for `nid`,
/// [`crate::versions::arms`].
pub fn versions(wb: &mut Workbench, lib: &str, nid: Option<&str>) -> Answer {
    match nid {
        Some(n) => function(wb, lib, n)?,
        None => library(wb, lib)?,
    }
    let arms = nid.map(|n| crate::versions::arms(&wb.session, n));
    Ok(json!({
        "bar": wb.version_bar(),
        "platforms": wb.session.platforms(),
        "firmwares": to(&crate::versions::firmwares(&wb.session))?,
        "arms": to(&arms.unwrap_or_default())?,
    }))
}

// --- the code (local only, decision-34) ------------------------------------------------------------

/// `GET .../functions/{nid}/code`: [`Workbench::code_lines`] of an export or an unexported start.
pub fn code(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    shown(wb, lib, nid)?;
    Ok(lines_json(&wb.code_lines().map_err(refused)?))
}

/// `GET .../functions/{nid}/c`: [`Workbench::decompile_shown`] of an export or an unexported start.
pub fn c(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    shown(wb, lib, nid)?;
    Ok(pseudo_json(&wb.decompile_shown().map_err(refused)?.clone()))
}

/// `GET .../functions/{nid}/card?view=&line=&call=`: [`Workbench::card`], the card of the call line
/// `line` of the listing makes, or with `view=c` call `call` of line `line` of the C (ABI-136.23).
pub fn card(wb: &mut Workbench, lib: &str, nid: &str, from: CardFrom) -> Answer {
    shown(wb, lib, nid)?;
    Ok(card_json(&wb.card(from).map_err(refused)?))
}

/// `GET .../functions/{nid}/token?view=&line=&token=`: [`Workbench::token_menu`], what token
/// `token` of line `line` of the listing, or with `view=c` of the C, offers (ABI-136.24).
pub fn token_menu(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    view: CodeView,
    (line, token): (usize, usize),
) -> Answer {
    shown(wb, lib, nid)?;
    to(&wb.token_menu(view, line, token).map_err(refused)?)
}

/// `GET .../functions/{nid}/unmeasured`: [`Workbench::unmeasured_place`], a function of a library
/// nothing measures, whose code is shown read-only, and the banner above it (ABI-136.22).
pub fn unmeasured(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    if wb.is_measured(lib) {
        return Err(missing(format!(
            "{lib} is measured: its functions are read from measured/"
        )));
    }
    shown(wb, lib, nid)?;
    to(&wb.unmeasured)
}

/// `GET .../functions/{nid}/freebsd`: [`crate::Session::freebsd_manuals`].
pub fn freebsd(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.freebsd_pages(nid, MAN_WIDTH))
}

/// The width a manual page is rendered at for the browser: the preview's and FreeBSD's alike.
pub const MAN_WIDTH: usize = 78;

/// `GET .../functions/{nid}/callers`: [`Workbench::sites`].
pub fn callers(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.sites().map_err(refused)?)
}

/// What a follow names: a line of the listing, or call `call` of line `line` of the C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowFrom {
    Listing(usize),
    C { line: usize, call: usize },
}

/// `POST .../functions/{nid}/follow`: [`Workbench::follow`] from a line of the code, or
/// [`Workbench::follow_c`] from a call of the C: the place it leads to, nothing changed.
pub fn follow(wb: &mut Workbench, lib: &str, nid: &str, from: FollowFrom) -> Answer {
    shown(wb, lib, nid)?;
    let place = match from {
        FollowFrom::Listing(line) => wb.follow(line),
        FollowFrom::C { line, call } => wb.follow_c(line, call),
    };
    to(&place.map_err(refused)?)
}

/// `POST .../functions/{nid}/findings/{index}/point`: [`Workbench::point`].
pub fn point(wb: &mut Workbench, lib: &str, nid: &str, i: usize) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.point(i).map_err(refused)?)
}

// --- the layouts ----------------------------------------------------------------------------------

/// `GET /api/libraries/{library}/layouts`: [`Workbench::layouts`], and the rows the filters admit in
/// list order, [`Workbench::layout_rows`], with [`Workbench::layout_progress_line`].
pub fn layouts(wb: &mut Workbench, lib: &str, view: LayoutView, search: &str) -> Answer {
    library(wb, lib)?;
    wb.set_layout_view(view);
    wb.set_layout_search(search);
    Ok(json!({
        "layouts": to(&*wb.layouts())?,
        "shown": wb.layout_rows(),
        "progress": wb.layout_progress_line(),
    }))
}

/// `GET /api/libraries/{library}/layouts/{key}`: [`layouts::model`], [`Workbench::layout_grid`],
/// [`layouts::field_rows`], [`Workbench::layout_findings`] and [`Workbench::structure_block`].
pub fn layout_view_of(wb: &mut Workbench, lib: &str, key: &str) -> Answer {
    layout(wb, lib, key)?;
    let m = wb
        .layout_model()
        .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
    let fields = layouts::field_rows(&wb.session, &wb.marks().faults, &m);
    Ok(json!({
        "model": to(&m)?,
        "grid": to(&wb.layout_grid())?,
        "fields": to(&fields)?,
        "findings": to(&wb.layout_findings())?,
        "block": wb.structure_block(key),
    }))
}

/// `GET .../layouts/{key}/fields/{index}/types`: [`layouts::all_type_suggestions`].
pub fn types(wb: &mut Workbench, lib: &str, key: &str, i: usize) -> Answer {
    layout(wb, lib, key)?;
    let m = wb
        .layout_model()
        .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
    to(&layouts::all_type_suggestions(&wb.session, &m, i))
}

/// `GET .../layouts/{key}/steps`: [`Workbench::layout_steps`], the API structure's steps
/// (ABI-136.9).
pub fn layout_steps(wb: &mut Workbench, lib: &str, key: &str) -> Answer {
    layout(wb, lib, key)?;
    let steps = wb
        .layout_steps()
        .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
    to(&steps)
}

/// `GET /api/libraries/{library}/module-state`: [`crate::Session::module_ranges`], the
/// image's measured candidate ranges (ABI-152), each badged whether it is API (ABI-136.9).
pub fn module_state(wb: &mut Workbench, lib: &str) -> Answer {
    library(wb, lib)?;
    to(&wb.session.module_ranges())
}

/// `GET /api/libraries/{library}/module-state/{start}/{end}/steps`: [`Workbench::range_steps`], a
/// range of module state's steps; it names Sony's functions, so this route is code (decision-34).
pub fn range_steps(wb: &mut Workbench, lib: &str, start: u64, end: u64) -> Answer {
    library(wb, lib)?;
    to(&wb.range_steps(start, end).map_err(refused)?)
}

/// `GET .../layouts/{key}/names`: [`layouts::name_proposals`] for the structure, or for field
/// `field`.
pub fn names(wb: &mut Workbench, lib: &str, key: &str, field: Option<usize>) -> Answer {
    layout(wb, lib, key)?;
    let m = wb
        .layout_model()
        .ok_or_else(|| missing(format!("{key}: no measured layout")))?;
    let what = field.map_or(Named::Structure, Named::Field);
    to(&layouts::name_proposals(&wb.session, &m, what))
}

// --- edits (they change the session; only a save writes, and only names/) ------------------------

/// `POST .../functions/{nid}/commit`: [`Workbench::commit`].
pub fn commit(wb: &mut Workbench, lib: &str, nid: &str, target: Target, text: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.commit(target, text).map_err(refused)?)
}

// --- annotations (decision-38, ABI-153) ---------------------------------------------------------

/// Whether `target` edits annotations/: a name of an unexported function, a local, a global
/// structure or a field of it, or their source.
fn annotates(target: &Target) -> bool {
    matches!(
        target,
        Target::Label { .. }
            | Target::LabelSource { .. }
            | Target::Local { .. }
            | Target::LocalSource { .. }
            | Target::Global { .. }
            | Target::GlobalScalar { .. }
            | Target::GlobalScalarSource { .. }
            | Target::GlobalSource { .. }
            | Target::Structure { .. }
            | Target::StructureSource
            | Target::GlobalField { .. }
            | Target::GlobalFieldSource { .. }
    )
}

/// `POST .../functions/{nid}/annotate`: [`Workbench::commit`] of a line of annotations/ — a
/// global structure or its field over a proposal of `.../c/global`, or the source a name asked
/// for — on the place shown, an export or `fn_<address>`. Any other target is refused: names/ is
/// edited by `.../commit`.
pub fn annotate(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    target: Target,
    text: &str,
    with: &SourceWith,
) -> Answer {
    if !annotates(&target) {
        return Err(refused(
            "annotate edits annotations/ only: a name of an unexported function, a local, a \
             global structure or its field, or its source; names/ is edited by .../commit",
        ));
    }
    shown(wb, lib, nid)?;
    to(&wb
        .commit_annotation(target, text, with)
        .map_err(edit_refused)?)
}

/// `POST .../functions/{nid}/c/local`: the name or the type of the local token `token` of line
/// `line` of the C shown names ([`Workbench::local_target`]), or with `value` of the one value of
/// a merged variable it prints ([`Workbench::value_target`], ABI-156), set to `text`, sourced as
/// `with` says ([`Workbench::commit_annotation`]).
pub fn local(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    (line, token): (usize, usize),
    (part, text, value, with): (Part, String, bool, SourceWith),
) -> Answer {
    shown(wb, lib, nid)?;
    let (function, storage) = if value {
        wb.value_target(line, token)
    } else {
        wb.local_target(line, token)
    }
    .map_err(refused)?;
    let target = Target::Local {
        function,
        storage,
        part,
    };
    to(&wb
        .commit_annotation(target, &text, &with)
        .map_err(edit_refused)?)
}

/// `GET .../functions/{nid}/c/global?line=&token=`: [`Workbench::global_target`], what selecting
/// the global token `token` of line `line` of the C shown proposes; nothing changes.
pub fn global(wb: &mut Workbench, lib: &str, nid: &str, (line, token): (usize, usize)) -> Answer {
    shown(wb, lib, nid)?;
    to(&wb.global_target(line, token).map_err(refused)?)
}

/// Where a name for an unexported function is typed from: a line of the C or of the listing, or
/// none, the function shown.
pub enum LabelFrom {
    C(usize),
    Listing(usize),
    Shown,
}

/// `POST .../functions/{nid}/label`: a name for the unexported function line `line` calls, or the
/// one shown ([`Workbench::label_target`]), set to `text`; an empty text removes it.
pub fn label(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    from: LabelFrom,
    text: &str,
    with: &SourceWith,
) -> Answer {
    shown(wb, lib, nid)?;
    let address = match from {
        LabelFrom::C(line) => wb.label_target_c(line),
        LabelFrom::Listing(line) => wb.label_target(line),
        LabelFrom::Shown => wb.label_target(usize::MAX),
    }
    .map_err(refused)?;
    to(&wb
        .commit_annotation(Target::Label { address }, text, with)
        .map_err(edit_refused)?)
}

/// `POST .../layouts/{key}/commit`: [`Workbench::commit`] of a structure's or a field's line.
pub fn layout_commit(
    wb: &mut Workbench,
    lib: &str,
    key: &str,
    target: Target,
    text: &str,
) -> Answer {
    layout(wb, lib, key)?;
    to(&wb.commit(target, text).map_err(refused)?)
}

/// `POST .../functions/{nid}/ready`: [`Workbench::toggle_ready`].
pub fn ready(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.toggle_ready().map_err(refused)?)
}

/// `POST .../functions/{nid}/flags/{flag}`: [`crate::Session::toggle_function_flag`].
pub fn flag(wb: &mut Workbench, lib: &str, nid: &str, flag: &str) -> Answer {
    function(wb, lib, nid)?;
    wb.session
        .toggle_function_flag(nid, flag)
        .map_err(|r| refused(r.0))?;
    Ok(json!(null))
}

/// `POST .../functions/{nid}/params`: [`crate::Session::add_param`].
pub fn add_param(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    wb.session.add_param(nid).map_err(|r| refused(r.0))?;
    Ok(json!(null))
}

/// `POST .../functions/{nid}/params/{position}/remove`: [`crate::Session::remove_param`].
pub fn remove_param(wb: &mut Workbench, lib: &str, nid: &str, i: usize) -> Answer {
    function(wb, lib, nid)?;
    wb.session.remove_param(nid, i).map_err(|r| refused(r.0))?;
    Ok(json!(null))
}

/// `POST .../functions/{nid}/params/{position}/suggestions/{rank}`:
/// [`crate::Session::take_suggestion`].
pub fn take_suggestion(wb: &mut Workbench, lib: &str, nid: &str, i: usize, rank: usize) -> Answer {
    function(wb, lib, nid)?;
    to(&wb
        .session
        .take_suggestion(nid, i, rank)
        .map_err(|r| refused(r.0))?)
}

/// `POST .../functions/{nid}/freebsd`: [`crate::Session::accept_freebsd_whole`].
pub fn accept_freebsd(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb
        .session
        .accept_freebsd_whole(nid)
        .map_err(|r| refused(r.0))?)
}

/// `GET .../functions/{nid}/freebsd-page`: [`Workbench::carry`], the FreeBSD page matched to the
/// function and how, and each section as the Sony page would carry it, with check's refusals
/// (decision-40).
pub fn freebsd_page(wb: &mut Workbench, lib: &str, nid: &str) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.carry(nid, MAN_WIDTH))
}

/// `GET /api/libraries/{library}/freebsd-pages?search=`: [`crate::Session::freebsd_page_search`].
pub fn freebsd_pages(wb: &mut Workbench, lib: &str, search: &str) -> Answer {
    library(wb, lib)?;
    to(&wb.session.freebsd_page_search(search))
}

/// `POST .../functions/{nid}/carry/{section}`: [`crate::Session::toggle_carry`]; `section` a
/// slug, `description`, `return-values` or `errors`.
pub fn carry(wb: &mut Workbench, lib: &str, nid: &str, section: &str) -> Answer {
    function(wb, lib, nid)?;
    let s = crate::carry::section_of(section).ok_or_else(|| {
        missing(format!(
            "no section {section:?}: description, return-values, errors"
        ))
    })?;
    let carried = wb.session.toggle_carry(nid, s).map_err(|r| refused(r.0))?;
    Ok(json!({
        "section": s,
        "carried": carried,
        "message": if carried { format!("{s} carried from FreeBSD's page") } else { format!("{s} no longer carried") },
    }))
}

/// `POST .../functions/{nid}/carry/{section}/paragraphs/{id}`:
/// [`crate::Session::toggle_paragraph`], paragraph `id` of the section ticked or no longer.
pub fn carry_paragraph(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    section: &str,
    id: &str,
) -> Answer {
    function(wb, lib, nid)?;
    let s = crate::carry::section_of(section).ok_or_else(|| {
        missing(format!(
            "no section {section:?}: description, return-values, errors"
        ))
    })?;
    let ticked = wb
        .session
        .toggle_paragraph(nid, s, id)
        .map_err(|r| refused(r.0))?;
    Ok(json!({
        "section": s,
        "paragraph": id,
        "ticked": ticked,
        "message": if ticked { format!("{s}: paragraph {id} carried") } else { format!("{s}: paragraph {id} no longer carried") },
    }))
}

// --- a source asked as a form (ABI-136.19) ---------------------------------------------------------

/// `GET .../functions/{nid}/source-form?part=&page=`: [`Workbench::source_form`].
pub fn source_form(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    part: &str,
    page: Option<&str>,
) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.source_form(part, page).map_err(refused)?)
}

/// `GET .../functions/{nid}/source-form/check?part=&also=&kind=…`: [`Workbench::check_source`].
pub fn source_check(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    part: &str,
    also: &[String],
    pick: &serde_json::Map<String, Value>,
) -> Answer {
    function(wb, lib, nid)?;
    to(&wb.check_source(part, also, pick).map_err(refused)?)
}

/// A field refused, as a 422 whose body names the `field`.
fn field_refused(r: crate::source_form::FieldRefusal) -> Refused {
    Refused {
        status: 422,
        why: r.message,
        also: Some(json!({ "field": r.field })),
    }
}

/// A code-view edit's refusal: the edit's own as it always was, a source's on its field.
fn edit_refused(r: crate::source_form::FieldRefusal) -> Refused {
    if r.field.is_some() {
        field_refused(r)
    } else {
        refused(r.message)
    }
}

/// `POST .../functions/{nid}/sourced`: [`Workbench::sourced`], a text and its source in one edit.
pub fn sourced(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    target: Target,
    text: &str,
    pick: &serde_json::Map<String, Value>,
    also: &[String],
) -> Answer {
    function(wb, lib, nid)?;
    to(&wb
        .sourced(target, text, pick, also)
        .map_err(field_refused)?)
}

// --- the source of a line of annotations/ (ABI-136.24) ------------------------------------------

/// `GET .../annotation-source-form?target=`: [`Workbench::annotation_source_form`], the one source
/// form for the line of annotations/ a name asked for next, on the place shown.
pub fn annotation_source_form(wb: &mut Workbench, lib: &str, nid: &str, target: Target) -> Answer {
    shown(wb, lib, nid)?;
    to(&wb.annotation_source_form(target).map_err(refused)?)
}

/// `GET .../annotation-source-form/check?target=&kind=…`: [`Workbench::check_annotation_source`].
pub fn annotation_source_check(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    target: Target,
    pick: &serde_json::Map<String, Value>,
) -> Answer {
    shown(wb, lib, nid)?;
    to(&wb.check_annotation_source(&target, pick))
}

/// `POST .../annotation-sourced`: [`Workbench::annotation_sourced`], the line sourced by a pick.
pub fn annotation_sourced(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    target: Target,
    pick: &serde_json::Map<String, Value>,
) -> Answer {
    shown(wb, lib, nid)?;
    to(&wb.annotation_sourced(target, pick).map_err(field_refused)?)
}

/// `GET .../c/trial?line=&token=&name=&type=`: [`Workbench::trial_local`], decomp's C with the
/// local's pending name and type tried and put back.
pub fn c_trial(
    wb: &mut Workbench,
    lib: &str,
    nid: &str,
    at: (usize, usize),
    parts: &[(Part, String)],
) -> Answer {
    shown(wb, lib, nid)?;
    Ok(pseudo_json(
        &wb.trial_local(at, parts).map_err(refused)?.clone(),
    ))
}

// --- the Constants screen (ABI-136.21, decision-41) ---------------------------------------------

/// `GET /api/libraries/{library}/constants`: [`crate::constants::list`].
pub fn constants(wb: &mut Workbench, lib: &str) -> Answer {
    library(wb, lib)?;
    to(&crate::constants::list(&wb.session))
}

/// `GET .../constants/{set}`: [`crate::constants::set_view`].
pub fn constant_set(wb: &mut Workbench, lib: &str, set: &str) -> Answer {
    library(wb, lib)?;
    to(&crate::constants::set_view(&wb.session, set).map_err(|r| missing(r.0))?)
}

/// `GET .../constants/{set}/source-form?part=`: [`crate::Session::constant_source_form`], the
/// one source form (ABI-136.19) for a set's value or binding.
pub fn constant_source_form(wb: &mut Workbench, lib: &str, set: &str, part: &str) -> Answer {
    library(wb, lib)?;
    to(&wb
        .session
        .constant_source_form(set, part)
        .map_err(refused)?)
}

/// `GET .../constants/{set}/source-form/check?part=&kind=…`: [`crate::Session::check_pick`]
/// as a function's part is checked, nothing of the code to quote.
pub fn constant_source_check(
    wb: &mut Workbench,
    lib: &str,
    part: &str,
    pick: &serde_json::Map<String, Value>,
) -> Answer {
    library(wb, lib)?;
    if !crate::source_form::CONSTANT_PARTS.contains(&part) {
        return Err(refused(format!(
            "{part:?} is no part of a set: value or binding"
        )));
    }
    to(&wb.session.check_pick(part, &[], pick, &|_| None))
}

/// `GET .../constant-family?tree=&header=&prefix=&nid=&position=`:
/// [`crate::constants::family`].
pub fn constant_family(
    wb: &mut Workbench,
    lib: &str,
    tree: &str,
    header: &str,
    prefix: &str,
    at: Option<(String, usize)>,
) -> Answer {
    library(wb, lib)?;
    to(&crate::constants::family(
        &wb.session,
        tree,
        header,
        prefix,
        at.as_ref().map(|(n, p)| (n.as_str(), *p)),
    ))
}

/// `GET .../constant-headers?tree=&nid=&position=`: [`crate::constants::headers`].
pub fn constant_headers(
    wb: &mut Workbench,
    lib: &str,
    tree: &str,
    nid: &str,
    position: usize,
    name: Option<&str>,
) -> Answer {
    library(wb, lib)?;
    to(&crate::constants::headers(
        &wb.session,
        tree,
        nid,
        position,
        name,
    ))
}

/// `POST .../constants/{set}`: [`crate::constants::edit_of`], held to check by
/// [`crate::Session::edit_constants`]; what it did, in words.
pub fn constant_edit(wb: &mut Workbench, lib: &str, set: &str, body: &Value) -> Answer {
    library(wb, lib)?;
    let edit = crate::constants::edit_of(&wb.session, set, body).map_err(|r| refused(r.0))?;
    wb.session.edit_constants(&edit).map_err(|r| refused(r.0))?;
    Ok(json!({ "message": crate::constants::said(&edit) }))
}

/// `POST .../layouts/{key}/split`: [`Workbench::split`].
pub fn split(wb: &mut Workbench, lib: &str, key: &str, at: u64) -> Answer {
    layout(wb, lib, key)?;
    to(&wb.split(at).map_err(refused)?)
}

/// `POST .../layouts/{key}/merge`: [`Workbench::merge`].
pub fn merge(wb: &mut Workbench, lib: &str, key: &str, i: usize) -> Answer {
    layout(wb, lib, key)?;
    to(&wb.merge(i).map_err(refused)?)
}

/// `POST .../layouts/{key}/fields/{index}/types/{rank}`: [`Workbench::take_type`].
pub fn take_type(wb: &mut Workbench, lib: &str, key: &str, i: usize, rank: usize) -> Answer {
    layout(wb, lib, key)?;
    to(&wb.take_type(i, rank).map_err(refused)?)
}

/// `POST .../layouts/{key}/names/{rank}`: [`Workbench::take_name`].
pub fn take_name(
    wb: &mut Workbench,
    lib: &str,
    key: &str,
    field: Option<usize>,
    rank: usize,
) -> Answer {
    layout(wb, lib, key)?;
    let what = field.map_or(Named::Structure, Named::Field);
    to(&wb.take_name(what, rank).map_err(refused)?)
}

/// `POST .../layouts/{key}/freebsd`: [`Workbench::take_freebsd`].
pub fn take_freebsd(wb: &mut Workbench, lib: &str, key: &str) -> Answer {
    layout(wb, lib, key)?;
    to(&wb.take_freebsd().map_err(refused)?)
}

/// `POST /api/save`: [`Workbench::save`], overwriting the files `confirmed` names.
pub fn save_edits(wb: &mut Workbench, confirmed: &[std::path::PathBuf]) -> Answer {
    let saved = wb.save(confirmed);
    if !saved.changed_on_disk.is_empty() {
        // The files refused ride with the refusal: what a front end offers to overwrite.
        return Err(Refused {
            status: 409,
            why: saved.message.clone(),
            also: Some(to(&saved)?),
        });
    }
    to(&saved)
}

/// `POST /api/discard`: [`Workbench::discard`].
pub fn discard(wb: &mut Workbench) -> Answer {
    to(&wb.discard().map_err(refused)?)
}
