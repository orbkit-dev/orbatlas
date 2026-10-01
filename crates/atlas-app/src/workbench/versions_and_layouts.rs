// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: the version looked at and the layouts (ps4-abi decision-29 §7, doc-5 §7, ABI-68).

use super::*;

impl Workbench {
    /// The bar every view shows, for function `nid` where one is shown.
    pub fn version_bar(&self, nid: Option<&str>) -> String {
        crate::versions::bar(&self.session, nid)
    }

    // --- the layouts (ps4-abi doc-5 §7, ABI-68) ------------------------------------------------------------

    /// The layout list, built again only when the library changed or was edited.
    pub fn layouts(&self) -> Arc<Layouts> {
        if let Some(l) = self.layouts.borrow().as_ref() {
            if l.is_for(&self.session) {
                return Arc::clone(l);
            }
        }
        let built = Arc::new(Layouts::build(&self.session, &self.marks(), None));
        self.layouts_built.set(self.layouts_built.get() + 1);
        *self.layouts.borrow_mut() = Some(Arc::clone(&built));
        built
    }

    /// FreeBSD's layout for `key`, read once per layout: it depends on the measurement and the
    /// pinned trees only, and reading it compiles a header.
    pub fn proposal(&self, key: &str) -> Arc<Proposal> {
        let at = (self.session.library().to_string(), key.to_string());
        if let Some(p) = self.proposals.borrow().get(&at) {
            return Arc::clone(p);
        }
        let p = Arc::new(self.session.freebsd_layout_proposal(key));
        self.proposals.borrow_mut().insert(at, Arc::clone(&p));
        p
    }

    /// The model of layout `key`, or `None` for an opaque structure bound to none.
    pub fn layout_model(&self, key: &str) -> Option<Model> {
        (!key.is_empty()).then(|| layouts::model(&self.session, key))
    }

    /// The findings of layout `key`.
    pub fn layout_findings(&self, key: &str) -> Vec<layouts::Item> {
        let Some(m) = self.layout_model(key) else {
            return Vec::new();
        };
        let proposal = self.proposal(&m.keys[0]);
        layouts::findings(&self.session, &self.marks(), &m, &proposal)
    }

    /// The steps of layout `key` (ps4-abi ABI-136.9): [`crate::steps::of_layout`] over its model, its
    /// findings and its field rows; `None` for an opaque one bound to none.
    pub fn layout_steps(&self, key: &str) -> Option<crate::steps::Steps> {
        let m = self.layout_model(key)?;
        let proposal = self.proposal(&m.keys[0]);
        let items = layouts::findings(&self.session, &self.marks(), &m, &proposal);
        let fields = layouts::field_rows(&self.session, &self.marks().faults, &m);
        Some(crate::steps::of_layout(
            &self.session,
            &self.marks(),
            &m,
            &items,
            &fields,
        ))
    }

    /// The steps of the candidate range `[start, end)` of the image shown's module state
    /// (ps4-abi ABI-136.9): [`crate::steps::of_range`], with whether the range is API.
    pub fn range_steps(&self, start: u64, end: u64) -> Result<crate::steps::Steps, String> {
        let measured = self.session.shown_measured()?;
        let hands_out = self.session.range_hands_out(measured, start, end);
        Ok(crate::steps::of_range(
            &self.session,
            measured,
            start,
            end,
            hands_out,
        ))
    }

    /// Merge the adjacent candidate ranges `[a, b)` and `[b, c)` into one structure over `[a, c)`
    /// named `name`, of the image `shown` is of, with its source (ps4-abi ABI-136.9): refused
    /// where they are not two measured candidate ranges meeting at `b`, else written like any
    /// structure and held to the accesses by `check`.
    pub fn merge_ranges(
        &mut self,
        shown: &Shown,
        (a, b, c): (u64, u64, u64),
        name: &str,
        with: &SourceWith,
    ) -> Result<AnnotationCommitted, crate::source_form::FieldRefusal> {
        let ranges: Vec<(u64, u64)> = self
            .session
            .module_ranges()
            .into_iter()
            .map(|r| (r.start, r.end))
            .collect();
        if !ranges.contains(&(a, b)) || !ranges.contains(&(b, c)) {
            return Err(crate::source_form::FieldRefusal::on(
                "middle",
                format!(
                    "{a:#x}..{b:#x} and {b:#x}..{c:#x} are not two adjacent candidate ranges of \
                     measured/ (ABI-152): only adjacent ranges merge into one structure"
                ),
            ));
        }
        self.commit_annotation(shown, Target::Global { at: a, size: c - a }, name, with)
    }

    /// The byte grid of layout `key`.
    pub fn layout_grid(&self, key: &str) -> Vec<layouts::GridRow> {
        match self.layout_model(key) {
            Some(m) => layouts::grid(&m, &self.proposal(&m.keys[0])),
            None => Vec::new(),
        }
    }

    pub(crate) fn with_model<R>(
        &mut self,
        key: &str,
        f: impl FnOnce(&mut Session, &Model) -> Result<R, String>,
    ) -> Result<R, String> {
        let m = self
            .layout_model(key)
            .ok_or("no measured layout: an opaque structure bound to none")?;
        f(&mut self.session, &m)
    }

    /// The field under byte `at` split there, where `check` would accept what it makes.
    pub fn split(&mut self, key: &str, at: u64) -> Result<String, String> {
        self.with_model(key, |s, m| {
            let fields = layouts::split(m, at)?;
            s.replace_fields(&m.keys[0], fields).map_err(|r| r.0)?;
            Ok(format!("split at +{at:#x}: a field of filler begins here"))
        })
    }

    /// Field `i` merged with the next, into filler.
    pub fn merge(&mut self, key: &str, i: usize) -> Result<String, String> {
        self.with_model(key, |s, m| {
            let fields = layouts::merge(m, i)?;
            s.replace_fields(&m.keys[0], fields).map_err(|r| r.0)?;
            Ok("merged into filler: uint8_t[N] until a person divides it".into())
        })
    }

    /// Type suggestion `rank` of field `i` taken, with the access it rests on as its source.
    pub fn take_type(&mut self, key: &str, i: usize, rank: usize) -> Result<String, String> {
        self.with_model(key, |s, m| {
            if i >= m.fields.len() {
                return Err("a type is for a field: choose one".into());
            }
            let suggestions = layouts::all_type_suggestions(s, m, i);
            let t = suggestions.iter().find(|t| t.rank == rank).ok_or_else(|| {
                format!(
                    "no type suggestion {rank}: an access that begins at this field suggests one"
                )
            })?;
            s.replace_fields(&m.keys[0], layouts::with_type(m, i, t))
                .map_err(|e| e.0)?;
            Ok(format!("{} from {}", t.ty, t.why))
        })
    }

    /// Name proposal `rank` for the structure or a field taken, with its source (ps4-abi ABI-77).
    pub fn take_name(&mut self, key: &str, what: Named, rank: usize) -> Result<String, String> {
        self.with_model(key, |s, m| {
            let p = layouts::name_proposals(s, m, what)
                .into_iter()
                .find(|p| p.rank == rank)
                .ok_or_else(|| format!("no name proposal {rank} here"))?;
            let key = m.keys[0].clone();
            match what {
                Named::Structure => s.take_structure_name(&key, &p.name, p.source.clone()),
                Named::Field(i) => s.take_field_name(&key, i, &p.name, p.source.clone()),
            }
            .map_err(|e| e.0)?;
            Ok(format!("named {} from {}", p.name, p.what))
        })
    }

    /// FreeBSD's layout written over the structure bound to `key`, each field with its `freebsd`
    /// source.
    pub fn take_freebsd(&mut self, key: &str) -> Result<String, String> {
        let what = self.on_key(On::Layout(key), |s, k| s.accept_freebsd_layout(k))?;
        Ok(format!("taken from FreeBSD: {what}"))
    }
}
