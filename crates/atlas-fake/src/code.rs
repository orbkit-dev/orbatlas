//! ATL-2.4's answers: the code view's queries read from the recording (the listing, its cards
//! and menus, where each call leads, the C after a trial, what a global proposes).

use atlas_api::{
    CallAt, CallCard, CodeLine, Followed, FunctionId, GlobalProposal, Listing, Refusal, TokenAt,
    TokenMenu, TrialAsk, View,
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

    pub fn global(&self, at: &TokenAt) -> Result<GlobalProposal, Refusal> {
        find(&self.globals, at, || {
            format!("the global of line {} token {}", at.line, at.token)
        })
    }

    /// Every query of the code view the recorded functions call for that has no answer: each
    /// listing, each of its calls' cards and where it leads, each call of the C's destination,
    /// each global's proposal.
    pub fn gaps(&self, r: &Recording, gaps: &mut Vec<String>) {
        for c in &r.c {
            let f = &c.function;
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
