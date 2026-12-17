//! ATL-55.4: a function's result, what the generator writes of it now, and an edit of its entry
//! tried and not applied (the after-preview). Both by one path: the preview's, which generates the
//! function's header block and manual page alone by the generator's own code from the inputs the
//! whole library's are generated from ([`crate::preview::Preview::header_block`],
//! [`crate::preview::Preview::page_alone`], ATL-56.1), and [`crate::Session::carried`]; the trial
//! being the command's own requests run and the session put back as it was, its revision with it.
//! The page is also given as the Manual view shows it, rendered by the pinned mandoc by the Manual
//! view's own path ([`super::project::markdown_of`]), and the after-preview's page is the difference
//! of two such renderings: what the page shows, not the shape of its mdoc.

use atlas_api::{DiffLine, Edit, EditPreview, FunctionId, FunctionResult, Refusal, Written};

use super::{refused, App};

#[cfg(test)]
#[path = "../../tests/pending_trial/rollback.rs"]
mod tests;

/// The lines of a header or a page, as the result holds them.
fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// `f`'s result over `session` as it is now, its header block and manual page as the preview
/// generates them (`block`, `page`), the page rendered by the mandoc at `mandoc`, and whether its
/// library is written (`written`).
pub fn of(
    f: &FunctionId,
    session: &crate::Session,
    block: Result<Vec<String>, String>,
    page: Result<String, String>,
    mandoc: &std::path::Path,
    written: Written,
    open: Vec<atlas_api::Element>,
) -> FunctionResult {
    let nid = f.function.as_str();
    let (header, none) = match block {
        Ok(block) => (block, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let (manual, manual_none, page) = match page {
        Ok(mdoc) => match super::project::markdown_of(mandoc, &mdoc) {
            Ok(shown) => (lines(&mdoc), None, lines(&shown)),
            Err(why) => (
                lines(&mdoc),
                Some(format!("the page is not rendered: {why}")),
                Vec::new(),
            ),
        },
        Err(why) => (Vec::new(), Some(why), Vec::new()),
    };
    // libc declares a function it links (decision-17): never a header here.
    let in_header = session
        .carried(nid)
        .ok()
        .filter(|_| session.libc_declaration(nid).is_none())
        .map(|c| super::function::in_header(&c));
    // ATL-78: the verdict ready's refusal rests on, decided here once, so the status line says it.
    let writes_less = in_header
        .is_some()
        .then(|| writes_less(session, nid, open.clone()))
        .flatten();
    let left_out = left_out(session, nid, open, none.is_some(), in_header.as_ref());
    FunctionResult {
        left_out,
        writes_less,
        function: f.clone(),
        file: atlas_generate::generate::header_file(&f.library),
        header,
        none,
        manual,
        manual_none,
        page,
        in_header,
        written,
    }
}

/// Why the header writes less of `nid` than its entry says (ATL-55.12b), from what progress
/// still counts open of it: libc's; nothing declared, and what it waits on (its name, the count);
/// the argument list left out until the count, then the arguments' types, are settled.
fn left_out(
    session: &crate::Session,
    nid: &str,
    open: Vec<atlas_api::Element>,
    undeclared: bool,
    in_header: Option<&atlas_api::InHeader>,
) -> Option<atlas_api::LeftOut> {
    use atlas_api::{ArgPart, Element, LeftOut};
    if session.libc_declaration(nid).is_some() {
        return Some(LeftOut::Libc);
    }
    let count = |e: &Element| {
        matches!(
            e,
            Element::MostArguments
                | Element::ExactCount
                | Element::MostFloat
                | Element::MostStack
                | Element::Variadic
        )
    };
    let counts: Vec<Element> = open.iter().filter(|e| count(e)).cloned().collect();
    if undeclared {
        let mut needs: Vec<Element> = Vec::new();
        if session.function_entry(nid).is_none() {
            needs.push(Element::Name);
        }
        needs.extend(counts);
        return Some(LeftOut::Undeclared { needs });
    }
    in_header.and_then(|h| h.differs.as_ref())?;
    let until = if counts.is_empty() {
        open.iter()
            .filter(|e| {
                matches!(
                    e,
                    Element::Argument {
                        part: ArgPart::Type,
                        ..
                    }
                )
            })
            .cloned()
            .collect()
    } else {
        counts
    };
    Some(LeftOut::Arguments { until })
}

/// What the header would write less of `nid` than its entry says (ATL-61), by the generator's own
/// verdict ([`atlas_generate::generate::Carried::writes_less`], the one the result's "≠ header"
/// line and check's `ready-but-unspecified` rest on): why ready is refused, each argument it
/// leaves out by its position, and what the list waits on as the status line says it from `open`,
/// what progress counts open of it. `None` where the header writes all the entry says.
pub(crate) fn writes_less(
    session: &crate::Session,
    nid: &str,
    open: Vec<atlas_api::Element>,
) -> Option<atlas_api::WritesLess> {
    let carried = session.carried(nid).ok()?;
    let less = carried.writes_less()?;
    let params: Vec<serde_json::Value> = session
        .function_entry(nid)
        .and_then(|i| {
            session.names()["functions"][i]["params"]
                .as_array()
                .cloned()
        })
        .unwrap_or_default();
    let sizes = atlas_choices::names::structure_sizes(session.names(), session.measured());
    let positions = atlas_choices::names::integer_positions(&params, &sizes);
    let in_header = super::function::in_header(&carried);
    Some(atlas_api::WritesLess {
        header: carried.header.text(),
        arguments: less
            .params
            .into_iter()
            .map(|(i, p)| {
                let at = positions.get(i).copied().flatten();
                (at.map_or(i, |at| at as usize), p)
            })
            .collect(),
        left_out: left_out(session, nid, open, false, Some(&in_header)),
        takes_none: takes_none(session, nid),
    })
}

/// ATL-76: whether declaring `nid` `(void)` ([`atlas_api::Edit::NoArguments`]) is the one thing
/// the header waits on: the count settled at 0, no list written, and with `params: []` the
/// generator's own verdict finds nothing the header would write less of.
fn takes_none(session: &crate::Session, nid: &str) -> bool {
    let Some(entry) = session
        .function_entry(nid)
        .map(|i| &session.names()["functions"][i])
    else {
        return false;
    };
    if entry.get("params").is_some() || !session.settled_at_none(nid) {
        return false;
    }
    let mut tried = entry.clone();
    tried["params"] = serde_json::json!([]);
    let mut doc = serde_json::Map::new();
    doc.insert("functions".into(), serde_json::json!([tried]));
    atlas_generate::generate::carried_declaration(
        session.measured(),
        &doc,
        nid,
        session.known_name(nid).map(|k| k.name.as_str()),
    )
    .is_ok_and(|c| c.writes_less().is_none())
}

/// A refusal of ready in the precise words (ATL-61): the header's declaration, each argument it
/// leaves out, and `why`, the generator's reason.
pub(crate) fn writes_less_words(less: &atlas_api::WritesLess, why: &str) -> String {
    let left: Vec<String> = less
        .arguments
        .iter()
        .map(|(p, a)| format!("argument {} ({a})", p + 1))
        .collect();
    let what = match left.as_slice() {
        [] => "the argument list".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    format!(
        "not marked ready: the header would write `{}`, leaving out {what}: {why}. Ready says the \
         header says all the entry does; {first} (ready-but-unspecified)",
        less.header,
        first = if less.takes_none {
            "it takes no argument: declare it (void) first"
        } else {
            "settle what it waits on first"
        }
    )
}

/// What the library's check at a revision says of what is written ([`crate::preview::Verdict`]).
fn written(v: crate::preview::Verdict) -> Written {
    Written {
        header: v.headers.err(),
        manual: v.pages.err(),
        when_applied: false,
        faults: Vec::new(),
    }
}

/// The function's lines before and after, every one kept: a front end shows what it needs of
/// them and knows where each change is.
pub(crate) fn header_diff(before: &[String], after: &[String]) -> Vec<DiffLine> {
    let whole = before.len().max(after.len()) + 1;
    crate::commands::review::lines::diff(&before.join("\n"), &after.join("\n"), whole)
}

/// The manual page before and after, each as rendered ([`FunctionResult::page`]), every line kept,
/// so a front end knows where each change is in the page it shows. Both sides by one renderer: a
/// difference of the mdoc's own lines (its file-header comment) is not one of the page.
pub fn manual_diff(before: &[String], after: &[String]) -> Vec<DiffLine> {
    header_diff(before, after)
}

impl App {
    /// `f`'s result now, its library checked at this revision (once for it, ATL-56.1).
    pub(crate) fn result_of(&self, f: &FunctionId) -> Result<FunctionResult, Refusal> {
        self.result_with(f, None)
    }

    /// `f`'s result, its library's check at this revision, or `tried`: what the check said
    /// before an edit tried, which is not checked again for it (it is when applied).
    fn result_with(
        &self,
        f: &FunctionId,
        tried: Option<Written>,
    ) -> Result<FunctionResult, Refusal> {
        // The library current first: the preview reads the names of every library open.
        self.on_function(&f.library, &f.function, |_| Ok(()))?;
        let (lib, nid) = (f.library.as_str(), f.function.as_str());
        let mandoc = self.mandoc()?.0;
        let checked = tried.is_none();
        let (block, page, mut now) = self.with_preview(|p, g| {
            let now = match tried {
                Some(t) => t,
                None => written(p.verdict(g, lib)),
            };
            (p.header_block(g, lib, nid), p.page_alone(g, lib, nid), now)
        })?;
        self.on_function(lib, nid, |wb| {
            // Where the header is refused, the check's faults it is refused for, with where each
            // is fixed: a part not given yet is told from a contradiction (the save's own).
            if checked && now.header.is_some() {
                now.faults = wb.api_faults();
            }
            // ATL-55.12b: what progress counts open of it, what the status line says it waits on.
            let open = wb
                .function_progress(nid)
                .map(|e| {
                    e.row
                        .progress
                        .missing()
                        .map(|x| crate::steps::element_of(&x.what))
                        .collect()
                })
                .unwrap_or_default();
            Ok(of(f, &wb.session, block, page, &mandoc, now, open))
        })
    }

    /// `edit` tried: the command's requests run over the session, the result read, and the
    /// session and the workbench's caches put back as they were, whether the edit was refused or
    /// not. Its refusal is the command's.
    pub(crate) fn preview_of(&self, edit: &Edit) -> Result<EditPreview, Refusal> {
        let f = edit.function().cloned().ok_or_else(|| {
            refused(format!(
                "a {} edit changes no function's entry: nothing to preview",
                edit.family()
            ))
        })?;
        let before = self.result_of(&f)?;
        let reqs = self.requests(edit)?;
        if let Some(r) = reqs.iter().find(|r| r.library() != f.library) {
            return Err(refused(format!(
                "the edit reaches {}, not {}'s library: nothing to preview",
                r.library(),
                f.library
            )));
        }
        let (point, kept) = self.on(&f.library, |wb| Ok((wb.session.trial_point(), wb.kept())))?;
        // What the preview generated before the trial, set aside: no names are read for it.
        let set_aside = self.preview.borrow_mut().kept(&f.library);
        let mut tried = Ok(());
        for r in &reqs {
            if let Err(why) = self.run(r) {
                tried = Err(why);
                break;
            }
        }
        // The check is the revision's, made once for it: an edit tried says what it says now, and
        // is checked when applied.
        let now = Written {
            when_applied: true,
            ..before.written.clone()
        };
        let after = tried.and_then(|()| self.result_with(&f, Some(now)));
        self.on(&f.library, |wb| {
            wb.session.back_to(point).map_err(refused)?;
            wb.put_back(kept);
            Ok(())
        })?;
        self.preview.borrow_mut().put_back(set_aside);
        let after = after?;
        Ok(EditPreview {
            edit: edit.clone(),
            header: header_diff(&before.header, &after.header),
            manual: manual_diff(&before.page, &after.page),
            after,
        })
    }
}

impl App {
    /// ATL-55.9: `trial`'s edits run in order over the session, what it is of read before and
    /// after, and the session and the caches put back as they were, whether an edit was refused or
    /// not; its refusal is the command's.
    pub(crate) fn tried(&self, trial: &atlas_api::EditTrial) -> Result<atlas_api::Tried, Refusal> {
        use atlas_api::TrialOf;
        let read = |app: &App| -> Result<Vec<String>, Refusal> {
            match &trial.of {
                TrialOf::Layout { key } => app.layout_findings(key).map(|(l, _)| l.block),
                TrialOf::Code { function } => app.c_of(function).map(|c| {
                    c.lines
                        .iter()
                        .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
                        .collect()
                }),
            }
        };
        let before = read(self)?;
        let mut reqs = Vec::new();
        for e in &trial.edits {
            reqs.extend(self.requests(e)?);
        }
        let Some(library) = reqs.first().map(|r| r.library().to_string()) else {
            return Err(refused("an edit of nothing: nothing to try"));
        };
        if let Some(r) = reqs.iter().find(|r| r.library() != library) {
            return Err(refused(format!(
                "the edits reach {} and {}: one library is tried at a time",
                library,
                r.library()
            )));
        }
        let (point, kept) = self.on(&library, |wb| Ok((wb.session.trial_point(), wb.kept())))?;
        let set_aside = self.preview.borrow_mut().kept(&library);
        let mut done = Ok(());
        for r in &reqs {
            if let Err(why) = self.run(r) {
                done = Err(why);
                break;
            }
        }
        let after = done.and_then(|()| read(self));
        self.on(&library, |wb| {
            wb.session.back_to(point).map_err(refused)?;
            wb.put_back(kept);
            Ok(())
        })?;
        self.preview.borrow_mut().put_back(set_aside);
        Ok(atlas_api::Tried {
            lines: header_diff(&before, &after?),
        })
    }
}

impl App {
    /// The command's own requests, tried without keeping edits, revisions or preview caches.
    pub(crate) fn pending_code(
        &self,
        function: &FunctionId,
        edit: &atlas_api::Edit,
    ) -> Result<Vec<atlas_api::CodeLine>, Refusal> {
        fn pending(edit: &Edit, library: &str) -> bool {
            match edit {
                Edit::Batch { edits } => {
                    !edits.is_empty() && edits.iter().all(|e| pending(e, library))
                }
                Edit::Global { function, .. }
                | Edit::GlobalField { function, .. }
                | Edit::GlobalScalar { function, .. }
                | Edit::GlobalVariable { function, .. }
                | Edit::GlobalInstance { function, .. }
                | Edit::Object { function, .. }
                | Edit::SplitLocal { function, .. }
                | Edit::Value { function, .. } => function.library == library,
                _ => false,
            }
        }
        if !pending(edit, &function.library) {
            return Err(refused(
                "a code trial names a global, split or value in the function's library",
            ));
        }
        let library = &function.library;
        self.with_pending_trial(library, |app| {
            let reqs = app.requests(edit)?;
            if reqs.is_empty() || reqs.iter().any(|r| r.library() != *library) {
                return Err(refused("a code trial changes only the function's library"));
            }
            for r in &reqs {
                app.run(r)?;
            }
            app.c_of(function).map(|c| c.lines)
        })
    }

    /// The GUI's pending-edit transaction, also used by submission previews and the gate.
    /// Restore the reader, choices and view caches even when applying or reading refuses or panics.
    pub(crate) fn with_pending_trial<R>(
        &self,
        library: &str,
        read: impl FnOnce(&Self) -> Result<R, Refusal>,
    ) -> Result<R, Refusal> {
        let mut app = self;
        crate::workbench::Workbench::trial(
            &mut app,
            |app| {
                let kept = app.on(library, |wb| {
                    Ok((
                        wb.session.trial_point(),
                        wb.kept(),
                        wb.code.as_ref().map(|c| c.trial_reader()),
                    ))
                })?;
                Ok((
                    kept,
                    app.preview.borrow_mut().kept(library),
                    app.reads.borrow_mut().take(),
                ))
            },
            |_| Ok(()),
            |app| read(app),
            |app, ((point, kept, reader), preview, reads)| {
                let restored = app.on(library, |wb| {
                    let restored = wb.session.back_to(point).map_err(refused);
                    if let (Some(code), Some(reader)) = (&wb.code, reader) {
                        code.restore_reader(reader);
                    } else {
                        wb.code = None;
                    }
                    wb.put_back(kept);
                    restored
                });
                app.preview.borrow_mut().put_back(preview);
                *app.reads.borrow_mut() = reads;
                restored
            },
        )
    }
}
