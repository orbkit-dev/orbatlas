// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: saving (ps4-abi ABI-98).

use super::*;

impl Workbench {
    /// Every changed library written where check accepts it, each refusal named by its file. ⚠ A
    /// file changed on disk since it was read is overwritten only where `confirmed` names it: the
    /// refusal says so, and [`Saved::changed_on_disk`] lists the files to confirm.
    pub fn save(&mut self, confirmed: &[PathBuf]) -> Saved {
        self.save_with_policy(confirmed, false)
    }

    pub(crate) fn save_with_policy(&mut self, confirmed: &[PathBuf], require_all: bool) -> Saved {
        let attempt = self.session.save_all_with_policy(confirmed, require_all);
        let saved = attempt.results;
        let preflight_refused = attempt.preflight_refused;
        let changed = |r: &Result<(), crate::SaveRefusal>| {
            matches!(r, Err(crate::SaveRefusal::ChangedOnDisk { .. }))
        };
        let own = PathBuf::from(self.session.names_file());
        let refused = saved
            .iter()
            .any(|(p, r)| *p == own && r.is_err() && !changed(r));
        let changed_on_disk: Vec<PathBuf> = saved
            .iter()
            .filter(|(_, r)| changed(r))
            .map(|(p, _)| p.clone())
            .collect();
        let results: Vec<(PathBuf, Result<(), String>)> = saved
            .into_iter()
            .map(|(p, r)| (p, r.map_err(|e| e.to_string())))
            .collect();
        if results.is_empty() {
            return Saved {
                preflight_refused,
                results,
                changed_on_disk: Vec::new(),
                message: "nothing changed: nothing to save".into(),
                faults: Vec::new(),
            };
        }
        let faults = if refused {
            self.save_faults()
        } else {
            Vec::new()
        };
        let message = results
            .iter()
            .map(|(path, r)| match r {
                Ok(()) => {
                    // A person's reading that is not followed is kept, and said.
                    let mut said = vec![format!("saved {}", path.display())];
                    said.extend(self.session.not_verified(path));
                    said.join(" · ")
                }
                Err(e) => e.clone(),
            })
            .collect::<Vec<_>>()
            .join(" · ");
        Saved {
            preflight_refused,
            results,
            changed_on_disk,
            message,
            faults,
        }
    }

    /// The current library's contradictions, each with the step of its function it is fixed in.
    pub(crate) fn save_faults(&self) -> Vec<SaveFault> {
        use crate::steps::Kind;
        let library = self.session.library().to_string();
        let names = self.session.names();
        let sizes = atlas_choices::names::structure_sizes(names, self.session.measured());
        // The faults are the checker's, over the file as written: an entry that does not type is
        // read here as it stands, so its fault still names it (decision-8's lenient model).
        let entry = |n: &str| {
            self.session
                .function_entry(n)
                .map(|e| &names["functions"][e])
        };
        // The check's faults of this revision, read once for it: the marks hold the same, but
        // building them assesses the whole library's progress, which a result asked after an
        // edit must not wait on (ATL-99).
        self.faults()
            .iter()
            .map(|f| {
                let (nid, param) = match crate::marks::place(&self.session, &f.at) {
                    Some(FaultPlace::Function { nid, param }) => (Some(nid), param),
                    _ => (None, None),
                };
                let part = f
                    .message
                    .strip_prefix("no source backs the ")
                    .and_then(|r| r.split(':').next())
                    // ATL-62: else the part the fault is at (`functions.sceFoo.returns`).
                    .or_else(|| f.at.rsplit('.').next())
                    .unwrap_or("");
                let (step, position) = match (nid.as_deref(), param) {
                    (None, _) => (None, None),
                    (Some(n), Some(i)) => {
                        let params = entry(n)
                            .and_then(|e| e["params"].as_array().cloned())
                            .unwrap_or_default();
                        let at = atlas_choices::names::integer_positions(&params, &sizes)
                            .get(i)
                            .copied()
                            .flatten()
                            .map(|p| p as usize);
                        (Some(Kind::Param), at)
                    }
                    (Some(_), None) => (
                        Some(match part {
                            "returns" => Kind::Returns,
                            "doc" | "freebsd_page" => Kind::Doc,
                            "returns_doc" | "errors" => Kind::Errors,
                            "arity" | "variadic" => Kind::Arity,
                            "function" => Kind::Name,
                            _ if f.at.contains(".arity") => Kind::Arity,
                            _ => Kind::Ready,
                        }),
                        None,
                    ),
                };
                let name = nid.as_deref().map(|n| {
                    entry(n)
                        .and_then(|e| e["function"].as_str())
                        .unwrap_or(n)
                        .to_string()
                });
                let function = name.clone().unwrap_or_else(|| f.at.clone());
                let what = match (step, position) {
                    (Some(Kind::Param), Some(p)) => format!("arg {p}"),
                    (Some(k), _) => serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
                        .unwrap_or_default(),
                    (None, _) => f.code.to_string(),
                };
                SaveFault {
                    library: library.clone(),
                    label: format!("{function} · {what}"),
                    nid,
                    name,
                    step,
                    position,
                    code: f.code.to_string(),
                    message: f.message.clone(),
                    unfinished: atlas_choices::names::not_given_yet(f.code),
                }
            })
            .collect()
    }

    /// [`Self::save_faults`] as the API carries them: each with its function, its step's kind,
    /// and whether it says only that a part is not given yet.
    pub(crate) fn api_faults(&self) -> Vec<atlas_api::SaveFault> {
        self.save_faults()
            .into_iter()
            .map(|f| atlas_api::SaveFault {
                function: f.nid.map(|nid| {
                    // A Save refusal belongs to the entry's measured image, not the
                    // library's base merely because names/ stores only its NID.
                    let measured = self.session.measured();
                    let owner = crate::code::measurement_owner(
                        &measured["functions"][&nid],
                        crate::code::measurement_image(measured),
                    );
                    atlas_api::FunctionId {
                        library: f.library.clone(),
                        function: nid,
                        image: (owner != crate::code::record_image(measured, &Value::Null))
                            .then(|| owner.to_string()),
                    }
                }),
                name: f.name,
                step: f.step.and_then(|k| {
                    serde_json::to_value(k)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                }),
                position: f.position,
                code: f.code,
                message: f.message,
                unfinished: f.unfinished,
            })
            .collect()
    }

    /// Every unsaved edit dropped, each names file read again as it is on disk (ps4-abi ABI-136.6): what was
    /// dropped, and a sentence saying so. Nothing is written.
    pub fn discard(&mut self) -> Result<Discarded, String> {
        let files = self.session.discard_all()?;
        let message = if files.is_empty() {
            "nothing changed: nothing to discard".to_string()
        } else {
            files
                .iter()
                .map(|p| format!("discarded the edits of {}", p.display()))
                .collect::<Vec<_>>()
                .join(" · ")
        };
        Ok(Discarded { files, message })
    }
}
