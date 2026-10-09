//! ATL-55.4: a function's result, what the generator writes of it now, and an edit of its entry
//! tried and not applied (the after-preview). Both by one path: the generator's own code over the
//! session's names ([`crate::Session::header_block`], [`crate::Session::manual_page`],
//! [`crate::Session::carried`]), the trial being the command's own requests run and the session
//! put back as it was, its revision with it.

use atlas_api::{DiffLine, Edit, EditPreview, FunctionId, FunctionResult, Refusal};

use super::{refused, App};

/// The lines of a header or a page, as the result holds them.
fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// `f`'s result over `session` as it is now, FreeBSD's pages read from `docs` as the preview
/// generates the headers and the manual pages with them.
pub fn of(
    f: &FunctionId,
    session: &crate::Session,
    docs: Option<&atlas_external::freebsd_doc::Docs>,
) -> FunctionResult {
    let nid = f.function.as_str();
    let (header, none) = match session.header_block_by(nid, docs) {
        Ok(block) => (block, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    let (manual, manual_none) = match session.manual_page_by(session.names(), nid, docs) {
        Ok(page) => (lines(&page), None),
        Err(why) => (Vec::new(), Some(why)),
    };
    // libc declares a function it links (decision-17): never a header here.
    let in_header = session
        .carried(nid)
        .ok()
        .filter(|_| session.libc_declaration(nid).is_none())
        .map(|c| super::function::in_header(&c));
    FunctionResult {
        function: f.clone(),
        file: atlas_generate::generate::header_file(&f.library),
        header,
        none,
        manual,
        manual_none,
        in_header,
    }
}

/// The function's lines before and after, every one kept: a front end shows what it needs of
/// them and knows where each change is.
fn header_diff(before: &[String], after: &[String]) -> Vec<DiffLine> {
    let whole = before.len().max(after.len()) + 1;
    crate::commands::review::lines::diff(&before.join("\n"), &after.join("\n"), whole)
}

/// The manual page before and after, every line kept, so a front end knows where each change is
/// in the page it shows.
fn manual_diff(before: &[String], after: &[String]) -> Vec<DiffLine> {
    header_diff(before, after)
}

impl App {
    /// `f`'s result now.
    pub(crate) fn result_of(&self, f: &FunctionId) -> Result<FunctionResult, Refusal> {
        // The library current first: the preview reads the names of every library open.
        self.on_function(&f.library, &f.function, |_| Ok(()))?;
        let docs = self.with_preview(|p, g| p.docs(g))?;
        self.on_function(&f.library, &f.function, |wb| {
            Ok(of(f, &wb.session, docs.as_deref().ok()))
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
        let docs = self.with_preview(|p, _| p.kept())?;
        let mut tried = Ok(());
        for r in &reqs {
            if let Err(why) = self.run(r) {
                tried = Err(why);
                break;
            }
        }
        let after = tried.and_then(|()| self.result_of(&f));
        self.on(&f.library, |wb| {
            wb.session.back_to(point).map_err(refused)?;
            wb.put_back(kept);
            Ok(())
        })?;
        self.with_preview(|p, _| p.put_back(docs))?;
        let after = after?;
        Ok(EditPreview {
            edit: edit.clone(),
            header: header_diff(&before.header, &after.header),
            manual: manual_diff(&before.manual, &after.manual),
            after,
        })
    }
}
