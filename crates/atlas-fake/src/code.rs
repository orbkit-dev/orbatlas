//! ATL-2.4's answers: the code view's queries read from the recording (the listing, its cards
//! and menus, where each call leads, the C after a trial, what a global proposes).

use atlas_api::{
    CallAt, CallCard, CodeLine, Edit, Followed, FunctionId, GlobalProposal, Listing, LocalId,
    Refusal, SplitPanel, Subject, TokenAt, TokenMenu, TrialAsk, TypeAt, TypeCard, View,
};
use serde::{Deserialize, Serialize};

use crate::Recording;

pub type PointerOrigins = (
    (View, TokenAt),
    Result<Vec<atlas_api::PointerTarget>, Refusal>,
);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CodeViews {
    /// The description left by each recorded label edit; the fake never invents its sources.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub descriptions: Vec<(Edit, Option<atlas_api::Description>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assembly_ranges: Vec<(
        atlas_api::AssemblyRange,
        Result<atlas_api::AssemblyListing, Refusal>,
    )>,
    pub listings: Vec<(FunctionId, Result<Listing, Refusal>)>,
    pub listing_cards: Vec<(CallAt, Result<CallCard, Refusal>)>,
    pub listing_menus: Vec<(TokenAt, Result<TokenMenu, Refusal>)>,
    pub follows: Vec<((View, CallAt), Result<Followed, Refusal>)>,
    pub trials: Vec<(TrialAsk, Result<Vec<CodeLine>, Refusal>)>,
    pub globals: Vec<(TokenAt, Result<GlobalProposal, Refusal>)>,
    /// ATL-23: each type the C names, and each its cards link to.
    #[serde(default)]
    pub types: Vec<(TypeAt, Result<TypeCard, Refusal>)>,
    /// ATL-30: each recorded function's summary card.
    #[serde(default)]
    pub summaries: Vec<(FunctionId, Result<atlas_api::Summary, Refusal>)>,
    /// ATL-39: each recorded unexported function as its Name dialog shows it.
    #[serde(default)]
    pub internals: Vec<(FunctionId, Result<atlas_api::Internal, Refusal>)>,
    /// ATL-45: each recorded local's split panel.
    #[serde(default)]
    pub split_panels: Vec<(LocalId, Result<SplitPanel, Refusal>)>,
    /// ATL-59.10: each recorded global's functions that touch it, by its library and address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touches: Vec<((String, u64), Result<atlas_api::Touches, Refusal>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointer_targets: Vec<PointerOrigins>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointer_accesses: Vec<(
        atlas_api::PointerTarget,
        Result<Vec<atlas_api::PointerAccess>, Refusal>,
    )>,
    /// ATL-103: the function each recorded address of a library lies in, by library and address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub functions_at: Vec<((String, u64), Result<atlas_api::FunctionAt, Refusal>)>,
    /// ATL-84: each recorded function's call sites.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub call_sites: Vec<(FunctionId, Result<atlas_api::CallSites, Refusal>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data_xrefs: Vec<(
        atlas_api::DataXrefsAsk,
        Result<atlas_api::DataXrefs, Refusal>,
    )>,
    /// ATL-84: a caller's C kept from an earlier run, and whether it is what decomp is told for
    /// now. A recording holds none (it is made fresh); a test plants one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<(FunctionId, (atlas_api::FunctionC, bool))>,
}

/// ATL-45: the tokens of a function's C a split names, and the name.
pub type Named = (FunctionId, Vec<(usize, usize)>, String);

/// The type a token of the C is about, where it is about one: a type by its name, a field by
/// its structure's.
pub fn type_of(function: &FunctionId, subject: &Option<Subject>) -> Option<TypeAt> {
    let name = match subject {
        Some(Subject::Type { name }) => name.clone(),
        Some(Subject::Field { structure, .. }) => structure.clone(),
        _ => return None,
    };
    Some(TypeAt {
        function: function.clone(),
        name,
    })
}

fn find<K: PartialEq, V: Clone>(
    list: &[(K, Result<V, Refusal>)],
    key: &K,
    what: impl FnOnce() -> String,
) -> Result<V, Refusal> {
    list.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| {
            Err(Refusal::NotFound {
                why: format!("{} was not recorded", what()),
            })
        })
}

impl CodeViews {
    pub fn data_xrefs(
        &self,
        ask: &atlas_api::DataXrefsAsk,
    ) -> Result<atlas_api::DataXrefs, Refusal> {
        find(&self.data_xrefs, ask, || "data cross-references".into())
    }

    pub fn assembly_range(
        &self,
        range: &atlas_api::AssemblyRange,
    ) -> Result<atlas_api::AssemblyListing, Refusal> {
        find(&self.assembly_ranges, range, || {
            format!("assembly range at {:#x}", range.address)
        })
    }

    pub fn listing(&self, f: &FunctionId) -> Result<Listing, Refusal> {
        find(&self.listings, f, || {
            format!("the listing of {}", f.function)
        })
    }

    pub fn card(&self, at: &CallAt) -> Result<CallCard, Refusal> {
        find(&self.listing_cards, at, || {
            format!("the card of line {} of the listing", at.line)
        })
    }

    pub fn menu(&self, at: &TokenAt) -> Result<TokenMenu, Refusal> {
        find(&self.listing_menus, at, || {
            format!(
                "the menu of line {} span {} of the listing",
                at.line, at.token
            )
        })
    }

    pub fn follow(&self, view: View, at: &CallAt) -> Result<Followed, Refusal> {
        find(&self.follows, &(view, at.clone()), || {
            format!("where line {} call {} leads", at.line, at.call)
        })
    }

    pub fn trial(&self, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        find(&self.trials, ask, || "the pending C".to_string())
    }

    pub fn type_card(&self, at: &TypeAt) -> Result<TypeCard, Refusal> {
        find(&self.types, at, || {
            format!("the card of the type {}", at.name)
        })
    }

    pub fn summary(&self, f: &FunctionId) -> Result<atlas_api::Summary, Refusal> {
        find(&self.summaries, f, || {
            format!("the summary of {}", f.function)
        })
    }

    pub fn touches(&self, library: &str, address: u64) -> Result<atlas_api::Touches, Refusal> {
        find(&self.touches, &(library.to_string(), address), || {
            format!("the functions that touch {address:#x} of {library}")
        })
    }

    pub fn pointer_targets(
        &self,
        view: View,
        token: &TokenAt,
    ) -> Result<Vec<atlas_api::PointerTarget>, Refusal> {
        find(&self.pointer_targets, &(view, token.clone()), || {
            "pointer origins".into()
        })
    }
    pub fn pointer_accesses(
        &self,
        target: &atlas_api::PointerTarget,
    ) -> Result<Vec<atlas_api::PointerAccess>, Refusal> {
        find(&self.pointer_accesses, target, || "pointer accesses".into())
    }

    pub fn function_at(
        &self,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::FunctionAt, Refusal> {
        find(&self.functions_at, &(library.to_string(), address), || {
            format!("the function at {address:#x} of {library}")
        })
    }

    pub fn call_sites(&self, f: &FunctionId) -> Result<atlas_api::CallSites, Refusal> {
        find(&self.call_sites, f, || {
            format!("the call sites of {}", f.function)
        })
    }

    pub fn internal(&self, f: &FunctionId) -> Result<atlas_api::Internal, Refusal> {
        find(&self.internals, f, || {
            format!("the unexported function {}", f.function)
        })
    }

    pub fn split_panel(&self, local: &LocalId) -> Result<SplitPanel, Refusal> {
        find(&self.split_panels, local, || {
            format!("the split panel of the local {}", local.storage.words())
        })
    }

    /// ATL-45: a split applied to the recorded panels: each part's name and type on the definition
    /// keyed so, or on the range of those bounds (a range of other bounds put in place of those it
    /// overlaps); the tokens it names, for [`crate::Fake`]'s C.
    pub fn split(&mut self, edit: &Edit) -> Vec<Named> {
        let Edit::SplitLocal {
            function, parts, ..
        } = edit
        else {
            return Vec::new();
        };
        let mut named = Vec::new();
        for (l, panel) in &mut self.split_panels {
            let Ok(panel) = panel else { continue };
            if l.function != *function {
                continue;
            }
            for part in parts {
                let name = (!part.name.trim().is_empty()).then(|| part.name.trim().to_string());
                match part.range {
                    None => {
                        for d in &mut panel.definitions {
                            if d.key.as_ref() == Some(&part.storage) {
                                d.name.clone_from(&name);
                                d.ty.clone_from(&part.ty);
                                if let Some(n) = &name {
                                    named.push((function.clone(), d.tokens.clone(), n.clone()));
                                }
                            }
                        }
                    }
                    Some((from, to)) if l.storage == part.storage => {
                        panel
                            .ranges
                            .retain(|r| r.from == from || r.to < from || r.from > to);
                        if let Some(r) = panel.ranges.iter_mut().find(|r| r.from == from) {
                            r.to = to;
                            r.name.clone_from(&name);
                            r.ty.clone_from(&part.ty);
                            r.saved = name.is_some();
                            if let Some(n) = &name {
                                named.push((function.clone(), r.tokens.clone(), n.clone()));
                            }
                        }
                    }
                    Some(_) => {}
                }
            }
        }
        named
    }

    pub fn global(&self, at: &TokenAt) -> Result<GlobalProposal, Refusal> {
        find(&self.globals, at, || {
            format!("the global of line {} token {}", at.line, at.token)
        })
    }

    /// Every type a recorded type card links to that has no card of its own (ATL-23).
    pub fn link_gaps(&self, gaps: &mut Vec<String>) {
        for (at, card) in &self.types {
            let Ok(card) = card else { continue };
            for name in card.links() {
                let to = TypeAt {
                    function: at.function.clone(),
                    name,
                };
                if !self.types.iter().any(|(k, _)| *k == to) {
                    gaps.push(format!(
                        "no card of the type {} {} links to",
                        to.name, at.name
                    ));
                }
            }
        }
    }

    /// Every query of the code view the recorded functions call for that has no answer: each
    /// listing, each of its calls' cards and where it leads, each call of the C's destination,
    /// each global's proposal.
    pub fn gaps(&self, r: &Recording, gaps: &mut Vec<String>) {
        for (library, ranges) in &r.module_state {
            for range in ranges {
                let ask = atlas_api::DataXrefsAsk {
                    library: library.clone(),
                    image: None,
                    address: range.start,
                    size: range.end - range.start,
                    limit: atlas_api::DEFAULT_DATA_XREFS,
                };
                if !self.data_xrefs.iter().any(|(key, _)| key == &ask) {
                    gaps.push(format!(
                        "no data cross-references of {library} at {:#x}",
                        range.start
                    ));
                }
            }
        }
        for c in &r.c {
            let f = &c.function;
            // ATL-30: a recording that records summary cards records each function's; one made
            // before them (the spike's) records none.
            if !self.summaries.is_empty() && !self.summaries.iter().any(|(k, _)| k == f) {
                gaps.push(format!("no summary of {}", c.name));
            }
            // ATL-45: likewise each local's split panel.
            if !self.split_panels.is_empty() {
                for form in r.forms.iter().filter(|x| x.local.function == *f) {
                    if !self.split_panels.iter().any(|(k, _)| *k == form.local) {
                        gaps.push(format!(
                            "no split panel of the local {} of {}",
                            form.local.storage.words(),
                            c.name
                        ));
                    }
                }
            }
            // ATL-39: likewise each unexported function's Name dialog.
            if !self.internals.is_empty()
                && f.function.starts_with("fn_")
                && c.banner.is_none()
                && !self.internals.iter().any(|(k, _)| k == f)
            {
                gaps.push(format!("no Name dialog of {}", c.name));
            }
            match self.listings.iter().find(|(k, _)| k == f) {
                None => gaps.push(format!("no listing of {}", c.name)),
                Some((_, Ok(l))) => {
                    for (i, line) in l.lines.iter().enumerate() {
                        if line.line.calls.is_empty() {
                            continue;
                        }
                        let at = CallAt {
                            function: f.clone(),
                            line: i,
                            call: 0,
                        };
                        if !self.listing_cards.iter().any(|(k, _)| *k == at) {
                            gaps.push(format!("no card of listing line {i} of {}", c.name));
                        }
                        if !self
                            .follows
                            .iter()
                            .any(|(k, _)| *k == (View::Listing, at.clone()))
                        {
                            gaps.push(format!("nowhere listing line {i} of {} leads", c.name));
                        }
                    }
                }
                Some(_) => {}
            }
            for (i, line) in c.lines.iter().enumerate() {
                for k in 0..line.calls.len() {
                    let at = CallAt {
                        function: f.clone(),
                        line: i,
                        call: k,
                    };
                    if !self
                        .follows
                        .iter()
                        .any(|(x, _)| *x == (View::C, at.clone()))
                    {
                        gaps.push(format!("nowhere call {k} of line {i} of {} leads", c.name));
                    }
                }
                for (j, t) in line.tokens.iter().enumerate() {
                    if !self.pointer_targets.is_empty()
                        && matches!(
                            t.subject,
                            Some(Subject::Global { .. } | Subject::Field { .. })
                        )
                    {
                        let token = TokenAt {
                            function: f.clone(),
                            line: i,
                            token: j,
                        };
                        if !self
                            .pointer_targets
                            .iter()
                            .any(|((view, at), _)| *view == View::C && *at == token)
                        {
                            gaps.push(format!(
                                "no pointer origins of token {j} on line {i} of {}",
                                c.name
                            ));
                        }
                    }
                    if let Some(ty) = type_of(f, &t.subject) {
                        if !self.types.iter().any(|(k, _)| *k == ty) {
                            gaps.push(format!("no card of the type {} of {}", ty.name, c.name));
                        }
                    }
                    if !matches!(t.subject, Some(atlas_api::Subject::Global { .. })) {
                        continue;
                    }
                    let at = TokenAt {
                        function: f.clone(),
                        line: i,
                        token: j,
                    };
                    if !self.globals.iter().any(|(k, _)| *k == at) {
                        gaps.push(format!(
                            "no proposal of the global on line {i} of {}",
                            c.name
                        ));
                    }
                }
            }
        }
        for (_, answer) in &self.pointer_targets {
            if let Ok(targets) = answer {
                for target in targets {
                    if !self.pointer_accesses.iter().any(|(t, _)| t == target) {
                        gaps.push(format!(
                            "no pointer accesses through {} {:+#x}",
                            target.name, target.offset
                        ));
                    }
                }
            }
        }
    }
}
