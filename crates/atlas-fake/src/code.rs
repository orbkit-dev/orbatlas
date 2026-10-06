//! ATL-2.4's answers: the code view's queries read from the recording (the listing, its cards
//! and menus, where each call leads, the C after a trial, what a global proposes).

use atlas_api::{
    CallAt, CallCard, CodeLine, Followed, FunctionId, GlobalProposal, Listing, Refusal, Subject,
    TokenAt, TokenMenu, TrialAsk, TypeAt, TypeCard, View,
};
use serde::{Deserialize, Serialize};

use crate::Recording;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CodeViews {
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
}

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
        find(&self.trials, ask, || {
            format!("the C with {} as {:?}", ask.name, ask.ty)
        })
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

    pub fn internal(&self, f: &FunctionId) -> Result<atlas_api::Internal, Refusal> {
        find(&self.internals, f, || {
            format!("the unexported function {}", f.function)
        })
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
        for c in &r.c {
            let f = &c.function;
            // ATL-30: a recording that records summary cards records each function's; one made
            // before them (the spike's) records none.
            if !self.summaries.is_empty() && !self.summaries.iter().any(|(k, _)| k == f) {
                gaps.push(format!("no summary of {}", c.name));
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
    }
}
