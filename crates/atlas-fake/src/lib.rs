//! The Atlas trait implemented from recorded answers: the front end runs and is tested without the application behind it.
//!
//! ATL-1: the recording is made by `cargo xtask record-spike` from ps4-abi's serve and kept under
//! `~/.cache/orbatlas-spike/`, never in this repository (it holds Sony's code as decompiled C).
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use atlas_api::{
    Applied, Atlas, CallAt, CallCard, CustomizeForm, CustomizeLocal, FunctionC, FunctionId,
    LocalId, ManualPage, PageId, Refusal, Revision, Steps, Subject, TokenAt, TokenMenu,
};
use serde::{Deserialize, Serialize};

/// Every answer the fake gives, as recorded.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Recording {
    /// What it was recorded from: the tool, its commit, the image.
    pub recorded_from: String,
    pub revision: Option<Revision>,
    pub functions: Vec<(FunctionId, String)>,
    pub c: Vec<FunctionC>,
    /// A refusal is an answer too, and is recorded as one.
    pub cards: Vec<(CallAt, Result<CallCard, Refusal>)>,
    pub menus: Vec<(TokenAt, Result<TokenMenu, Refusal>)>,
    pub forms: Vec<CustomizeForm>,
    pub steps: Vec<Steps>,
    pub pages: Vec<ManualPage>,
}

/// The directory the spike's recordings live in: `$ORBATLAS_SPIKE_DIR`, else
/// `~/.cache/orbatlas-spike`.
pub fn spike_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("ORBATLAS_SPIKE_DIR") {
        return PathBuf::from(dir);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    Path::new(&home).join(".cache/orbatlas-spike")
}

/// The recording's file.
pub fn recording_path() -> PathBuf {
    spike_dir().join("recording.json")
}

/// How to make the recording, for every message that finds it missing.
pub const HOW_TO_RECORD: &str =
    "record it with `cargo xtask record-spike --ps4-abi <ps4-abi checkout>` \
     (runs that checkout's built `ps4-abi serve` on port 7391 and its pinned mandoc)";

pub struct Fake {
    recording: Recording,
    revision: Revision,
}

impl Fake {
    pub fn new(recording: Recording) -> Fake {
        let revision = recording.revision.unwrap_or(Revision(1));
        Fake {
            recording,
            revision,
        }
    }

    /// The recording at `path`, or why it cannot be read, with how to make it.
    pub fn load(path: &Path) -> Result<Fake, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("no recording at {}: {e}; {HOW_TO_RECORD}", path.display()))?;
        let recording: Recording = serde_json::from_str(&text).map_err(|e| {
            format!(
                "the recording at {} does not read as atlas-api's types: {e}; {HOW_TO_RECORD}",
                path.display()
            )
        })?;
        Ok(Fake::new(recording))
    }

    /// The spike's recording, from [`recording_path`].
    pub fn load_spike() -> Result<Fake, String> {
        Fake::load(&recording_path())
    }

    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// Every query the front end can make of the recorded functions that has no recorded answer:
    /// each token without a menu, each call without a card, each local without a form.
    pub fn gaps(&self) -> Vec<String> {
        let r = &self.recording;
        let mut gaps = Vec::new();
        for c in &r.c {
            for (i, line) in c.lines.iter().enumerate() {
                for (k, _) in line.calls.iter().enumerate() {
                    let at = CallAt {
                        function: c.function.clone(),
                        line: i,
                        call: k,
                    };
                    if !r.cards.iter().any(|(a, _)| *a == at) {
                        gaps.push(format!("no card for call {k} of line {i}"));
                    }
                }
                for (j, t) in line.tokens.iter().enumerate() {
                    if t.text.trim().is_empty() {
                        continue;
                    }
                    let at = TokenAt {
                        function: c.function.clone(),
                        line: i,
                        token: j,
                    };
                    if !r.menus.iter().any(|(a, _)| *a == at) {
                        gaps.push(format!("no menu for token {j} of line {i} ({:?})", t.text));
                    }
                    if let Some(Subject::Local { storage }) = &t.subject {
                        let local = LocalId {
                            function: c.function.clone(),
                            storage: storage.clone(),
                        };
                        if !r.forms.iter().any(|f| f.local == local) {
                            gaps.push(format!("no form for the local {}", storage.words()));
                        }
                    }
                }
            }
            if !r.steps.iter().any(|s| s.function == c.function) {
                gaps.push(format!("no steps for {}", c.name));
            }
        }
        gaps.sort();
        gaps.dedup();
        gaps
    }

    fn at(&self, at: Revision) -> Result<(), Refusal> {
        if at == self.revision {
            Ok(())
        } else {
            Err(Refusal::Stale { now: self.revision })
        }
    }
}

fn not_recorded(what: String) -> Refusal {
    Refusal::NotFound {
        why: format!("{what} was not recorded"),
    }
}

impl Atlas for Fake {
    fn revision(&self) -> Revision {
        self.revision
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        self.recording.functions.clone()
    }

    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        self.recording
            .c
            .iter()
            .find(|c| c.function == *function)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the C of {}", function.function)))
    }

    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        self.recording
            .cards
            .iter()
            .find(|(a, _)| a == call)
            .map(|(_, c)| c.clone())
            .unwrap_or_else(|| {
                Err(not_recorded(format!(
                    "the card of line {} call {}",
                    call.line, call.call
                )))
            })
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        self.recording
            .menus
            .iter()
            .find(|(a, _)| a == token)
            .map(|(_, m)| m.clone())
            .unwrap_or_else(|| {
                Err(not_recorded(format!(
                    "the menu of line {} token {}",
                    token.line, token.token
                )))
            })
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        self.at(at)?;
        self.recording
            .forms
            .iter()
            .find(|f| f.local == *local)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the form of {}", local.storage.words())))
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        self.at(at)?;
        self.recording
            .steps
            .iter()
            .find(|s| s.function == *function)
            .cloned()
            .ok_or_else(|| not_recorded(format!("the steps of {}", function.function)))
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        self.at(at)?;
        self.recording
            .pages
            .iter()
            .find(|p| p.page == *page)
            .cloned()
            .ok_or_else(|| not_recorded(format!("{}({})", page.name, page.section)))
    }

    fn customize_local(&mut self, command: CustomizeLocal) -> Result<Applied, Refusal> {
        self.at(command.against)?;
        // No command's answer is recorded yet: serve's c/local is a mutation, and the spike
        // records only reads.
        Err(Refusal::Refused {
            field: None,
            why: "atlas-fake holds no recorded answer to Customize variable yet".into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{CodeLine, Token, TokenKind};

    fn one_local() -> Recording {
        let function = FunctionId {
            library: "libtiny".into(),
            function: "fn_10".into(),
        };
        let storage = atlas_api::Storage::Stack {
            offset: "-0x10".into(),
        };
        Recording {
            revision: Some(Revision(3)),
            c: vec![FunctionC {
                function: function.clone(),
                name: "tiny".into(),
                address: 0x10,
                said: None,
                lines: vec![CodeLine {
                    tokens: vec![Token {
                        text: "x".into(),
                        kind: TokenKind::Variable,
                        said: None,
                        subject: Some(Subject::Local {
                            storage: storage.clone(),
                        }),
                    }],
                    calls: vec![],
                }],
                warnings: vec![],
            }],
            menus: vec![(
                TokenAt {
                    function: function.clone(),
                    line: 0,
                    token: 0,
                },
                Ok(TokenMenu {
                    kind: atlas_api::MenuKind::Local,
                    head: "x".into(),
                    items: vec![],
                }),
            )],
            forms: vec![CustomizeForm {
                local: LocalId {
                    function: function.clone(),
                    storage,
                },
                name: "x".into(),
                ty: "int".into(),
                array: None,
                types: vec![],
                uses: vec![0],
                source: atlas_api::SourceLine {
                    label: "reading".into(),
                },
            }],
            steps: vec![Steps {
                function,
                steps: vec![],
                done: 0,
                total: 0,
            }],
            ..Recording::default()
        }
    }

    #[test]
    fn a_complete_recording_has_no_gaps_and_one_without_a_form_has_one() {
        assert_eq!(Fake::new(one_local()).gaps(), Vec::<String>::new());
        // Control: the local's form taken away is found.
        let mut r = one_local();
        r.forms.clear();
        assert_eq!(
            Fake::new(r).gaps(),
            vec!["no form for the local stack -0x10".to_string()]
        );
    }

    #[test]
    fn a_query_of_another_revision_is_stale() {
        let fake = Fake::new(one_local());
        let f = fake.recording().c[0].function.clone();
        assert!(fake.function_c(Revision(3), &f).is_ok());
        assert_eq!(
            fake.function_c(Revision(2), &f),
            Err(Refusal::Stale { now: Revision(3) })
        );
    }
}
