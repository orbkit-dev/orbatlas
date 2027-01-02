// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! atlas-api's `Atlas` over the application: every query and command.

use super::requests::Req;
use super::*;
use atlas_api::Subject;

impl Atlas for App {
    fn revision(&self) -> Revision {
        self.history.revision()
    }

    fn functions(&self) -> Vec<(FunctionId, String)> {
        self.library
            .as_deref()
            .map(|l| self.rows(l))
            .unwrap_or_default()
    }

    fn function_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        self.c_of(function)
    }

    fn call_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let mut card = self.on_shown_function(f, |wb, shown| {
            wb.card(
                shown,
                CardFrom::C {
                    line: call.line,
                    call: call.call,
                },
            )
            .map(|card| code::card(&card))
            .map_err(refused)
        })?;
        if let Some(callee) = card.callee.as_ref().filter(|id| id.image.is_none()) {
            card.same = self
                .held
                .borrow_mut()
                .same_code(&callee.library, &callee.function);
        }
        Ok(card)
    }

    fn token_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let m = self.menu_value(CodeView::C, token)?;
        let f = &token.function;
        code::menu(f, &m, |t| self.reading_pick(f, t))
            .map(|(m, _)| m)
            .map_err(unread)
    }

    fn customize_form(&self, at: Revision, local: &LocalId) -> Result<CustomizeForm, Refusal> {
        self.at(at)?;
        let (_, _, m) = self.local_menu(local)?;
        let f = &local.function;
        let (_, form) = code::menu(f, &m, |t| self.reading_pick(f, t)).map_err(unread)?;
        let mut form = form
            .ok_or_else(|| missing(format!("the local {} has no form", local.storage.words())))?;
        // ATL-24: the frame's slot the compiler made a canary is labelled so.
        form.role = self.c_of(f).ok().and_then(|c| {
            c.folds
                .into_iter()
                .find(|x| x.slot.as_ref() == Some(&local.storage))
                .map(|x| x.role)
        });
        Ok(form)
    }

    fn next_function(
        &self,
        at: Revision,
        libraries: &[String],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        self.next_function_of(libraries)
    }

    fn next_function_after(
        &self,
        at: Revision,
        libraries: &[String],
        attempted: &[atlas_api::ReviewFunctionId],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        self.next_function_after_of(libraries, attempted)
    }

    fn next_function_selected(
        &self,
        at: Revision,
        selection: &atlas_api::NextFunctionSelection,
        attempted: &[atlas_api::ReviewFunctionId],
    ) -> Result<atlas_api::NextFunction, Refusal> {
        self.at(at)?;
        self.next_function_selection(selection, attempted)
    }

    fn reading(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Reading, Refusal> {
        self.at(at)?;
        self.reading_of(function)
    }

    fn steps(&self, at: Revision, function: &FunctionId) -> Result<Steps, Refusal> {
        self.at(at)?;
        let reads = self.reads(function);
        let steps = reads.steps.as_ref().map_err(Clone::clone)?;
        let mut steps = function::steps(function, steps, &reads);
        let reasons = self.step_open_reasons(function)?;
        for step in &mut steps.steps {
            if step.state != atlas_api::StepState::Done {
                if let Some(reason) = reasons.get(&atlas_api::words::step_key(step)) {
                    step.notes.push(atlas_api::words::left_open(reason));
                }
            }
        }
        Ok(steps)
    }

    fn manual(&self, at: Revision, page: &PageId) -> Result<ManualPage, Refusal> {
        self.at(at)?;
        let (mandoc, version) = self.mandoc()?;
        // ATL-17: a page of section 3 a header declares, as `atlas-cli manuals` would write it
        // from the names as they are now; ATL-56.1: that page alone.
        if page.section == "3" {
            let generated = self.with_preview(|p, g| -> Result<Option<String>, String> {
                let declared = p.declared(g)?;
                let Some(d) = declared.get(&page.name) else {
                    return Ok(None);
                };
                Ok(Some(p.manual(g, &d.library, &page.name, &d.nid)?.text))
            })?;
            match generated {
                Ok(Some(mdoc)) => {
                    return Ok(ManualPage {
                        page: page.clone(),
                        from: format!(
                        "atlas-cli manuals from names/ as it is now, mandoc {version} -T markdown"
                    ),
                        markdown: project::markdown_of(&mandoc, &mdoc).map_err(unread)?,
                        trees: Vec::new(),
                    })
                }
                Ok(None) => {}
                Err(why) => return Err(refused(format!("atlas-cli manuals refuses: {why}"))),
            }
        }
        // ATL-59.14: as every tree that has it reads it; the first is the page.
        let trees = self
            .freebsd_trees(page)
            .into_iter()
            .map(|(label, path, mdoc)| {
                let (tree, commit) = label.split_once(" @ ").unwrap_or((&label, ""));
                Ok(atlas_api::TreePage {
                    tree: tree.to_string(),
                    commit: commit.to_string(),
                    from: format!("{label} {path}, mandoc {version} -T markdown"),
                    markdown: project::markdown_of(&mandoc, &mdoc).map_err(unread)?,
                })
            })
            .collect::<Result<Vec<_>, Refusal>>()?;
        let first = trees
            .first()
            .ok_or_else(|| missing(format!("no page {}({})", page.name, page.section)))?;
        Ok(ManualPage {
            page: page.clone(),
            from: first.from.clone(),
            markdown: first.markdown.clone(),
            trees,
        })
    }

    fn versions(&self, at: Revision, library: &str) -> Result<Versions, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            let choice = |id: String, text: String| atlas_api::Choice { id, text };
            Ok(Versions {
                library: library.into(),
                bar: crate::versions::bar(&wb.session, None),
                platforms: wb
                    .session
                    .platforms()
                    .into_iter()
                    .map(|p| choice(p.clone(), p.to_uppercase()))
                    .collect(),
                firmwares: crate::versions::firmwares(&wb.session)
                    .into_iter()
                    .filter_map(|c| Some(choice(c.firmware?, c.text)))
                    .collect(),
                arms: Vec::new(),
            })
        })
    }

    fn layouts(&self, at: Revision, library: &str) -> Result<Layouts, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            let l = wb.layouts();
            let order = crate::workbench::grouped(0..l.rows.len(), |i| {
                (l.rows[i].group, l.rows[i].permille)
            });
            let marks = wb.marks();
            let mut out = layouts::layouts(&l, &order, marks.progress_line());
            // ATL-55.9: what is left of each, from the progress read once per revision.
            for row in &mut out.rows {
                let entry = marks.layout_progress(&row.key, row.name.as_deref());
                row.left = layouts::left(entry, row.name.is_some());
            }
            Ok(out)
        })
    }

    fn layout(&self, at: Revision, key: &str) -> Result<Layout, Refusal> {
        self.at(at)?;
        Ok(self.layout_findings(key)?.0)
    }

    fn layout_steps(&self, at: Revision, key: &str) -> Result<StepList, Refusal> {
        self.at(at)?;
        let (_, findings) = self.layout_findings(key)?;
        let lib = layout_subject(key)?.0;
        let steps = self.on_layout(lib, key, |wb| {
            wb.layout_steps(key)
                .ok_or_else(|| missing(format!("{key}: no measured layout")))
        })?;
        let sources = self.offered_for(FormFor::Structure { layout: key.into() });
        let mut list = layouts::step_list(&steps, &findings, sources).map_err(unread)?;
        // ATL-55.9: what each step proposes, taken from the step card in one click.
        self.on_layout(lib, key, |wb| {
            if let Some(m) = wb.layout_model(key) {
                layouts::propose(&wb.session, &m, key, &mut list);
            }
            Ok(())
        })?;
        Ok(list)
    }

    fn layout_proposals(
        &self,
        at: Revision,
        key: &str,
        field: Option<usize>,
    ) -> Result<Proposals, Refusal> {
        self.at(at)?;
        let owner = self.layout_identity(key)?;
        self.layout_proposals_image(key, field, owner.image.as_deref())
    }

    fn try_edits(
        &self,
        at: Revision,
        trial: &atlas_api::EditTrial,
    ) -> Result<atlas_api::Tried, Refusal> {
        self.at(at)?;
        trial.require_base_image()?;
        self.tried(trial)
    }

    fn module_state(&self, at: Revision, library: &str) -> Result<Vec<Range>, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(layouts::ranges(&wb.session.module_ranges()))
        })
    }

    fn range_steps(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<StepList, Refusal> {
        self.at(at)?;
        let steps = self.on(library, |wb| wb.range_steps(start, end).map_err(refused))?;
        let sources = match self.rows(library).into_iter().next() {
            Some((f, _)) => self
                .reading_pick(&f, &Target::GlobalSource { at: start })
                .map(|pick| SourceLine {
                    label: pick.words(),
                    pick,
                })
                .into_iter()
                .collect(),
            None => Vec::new(),
        };
        layouts::step_list(&steps, &[], sources).map_err(unread)
    }

    fn range_detail(
        &self,
        at: Revision,
        library: &str,
        start: u64,
        end: u64,
    ) -> Result<atlas_api::RangeDetail, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            let s = &wb.session;
            let measured = s.shown_measured().map_err(refused)?;
            let found = s.accesses_in(measured, start, end);
            let mut by_at: Vec<&crate::globals::Access> = found.iter().collect();
            by_at.sort_by_key(|a| a.at);
            let mut users: Vec<FunctionId> = Vec::new();
            for a in by_at {
                let id = s.function_start_identity(measured, library, a.function, false);
                if !users.contains(&id) {
                    users.push(id);
                }
            }
            Ok(atlas_api::RangeDetail {
                start,
                end,
                accesses: found.iter().map(code::access).collect(),
                users,
                hands_out: s.range_hands_out(measured, start, end),
                structure: s
                    .module_ranges()
                    .into_iter()
                    .find(|r| r.start == start && r.end == end)
                    .and_then(|r| r.structure),
                image: measured["image"]["name"].as_str().unwrap_or("").to_string(),
                returned: s.returned_of(start, end),
            })
        })
    }

    fn function_list(&self, at: Revision, q: &ListQuery) -> Result<FunctionList, Refusal> {
        self.at(at)?;
        let root = self.root_path();
        let sets_dir = crate::launch::under(&root, "sets");
        let sets = crate::launch::choices(&root, &sets_dir).sets;
        match &q.set {
            None => self.library_list(q, None, sets),
            Some(set) => self.set_list(q, set, sets),
        }
    }

    fn declaration(&self, at: Revision, function: &FunctionId) -> Result<Declaration, Refusal> {
        self.at(at)?;
        function::declaration(function, &self.reads(function))
    }

    fn step_evidence(&self, at: Revision, step: &StepAt) -> Result<Vec<EvidenceEntry>, Refusal> {
        self.at(at)?;
        let reads = self.reads(&step.function);
        let steps = reads.steps.as_ref().map_err(Clone::clone)?;
        let s = steps.steps.get(step.step).ok_or_else(|| {
            missing(format!(
                "no step {} of {}",
                step.step, step.function.function
            ))
        })?;
        Ok(function::evidence(s, &reads))
    }

    fn fill_in(&self, at: Revision, step: &StepAt) -> Result<FillIn, Refusal> {
        self.at(at)?;
        let reads = self.reads(&step.function);
        let steps = reads.steps.as_ref().map_err(Clone::clone)?;
        let s = steps.steps.get(step.step).ok_or_else(|| {
            missing(format!(
                "no step {} of {}",
                step.step, step.function.function
            ))
        })?;
        let carry = reads
            .carry
            .as_ref()
            .ok()
            .map(|c| function::carry_view(&step.function, c));
        function::fill_in(step, s, steps, &reads, carry.as_ref())
    }

    fn carry(&self, at: Revision, function: &FunctionId) -> Result<CarryView, Refusal> {
        self.at(at)?;
        let c =
            self.on_edit_function(function, |wb| Ok(wb.carry(&function.function, MAN_WIDTH)))?;
        Ok(function::carry_view(function, &c))
    }

    fn source_form(&self, at: Revision, of: &FormFor) -> Result<SourceForm, Refusal> {
        self.at(at)?;
        let f = self.form(of)?;
        Ok(function::form_of(of, &f))
    }

    fn check_source(&self, at: Revision, ask: &CheckAsk) -> Result<Checked, Refusal> {
        self.at(at)?;
        let pick: Map<String, Value> = ask
            .pick
            .iter()
            .map(|(k, v)| (k.clone(), Value::String(v.clone())))
            .collect();
        let of = &ask.of;
        let c = if let Some((f, t)) = self.annotation_of(of)? {
            self.on_edit_shown(&f, |wb, shown| {
                Ok(wb.check_annotation_source(shown, &t, &pick))
            })?
        } else if matches!(of, FormFor::Structure { .. } | FormFor::Field { .. }) {
            self.on_form_part(of, |wb, nid, part| {
                let shown = Shown::Export(nid.into());
                Ok(wb.check_pick(part, &ask.also, &pick, &wb.quote_address(&shown)))
            })?
        } else if let Some((library, _, part)) = Self::constant_part(of) {
            self.on(library, |wb| {
                if !crate::source_form::CONSTANT_PARTS.contains(&part) {
                    return Err(refused(format!(
                        "{part:?} is no part of a set: value or binding"
                    )));
                }
                Ok(wb.check_pick(part, &[], &pick, &|_| None))
            })?
        } else {
            self.on_form_part(of, |wb, nid, part| {
                wb.check_source(nid, part, &ask.also, &pick)
                    .map_err(refused)
            })?
        };
        Ok(function::checked(&c))
    }

    fn constants(&self, at: Revision, library: &str) -> Result<ConstantList, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            Ok(constants::list(&crate::constants::list(&wb.session)))
        })
    }

    fn value_rows(
        &self,
        at: Revision,
        ask: &atlas_api::RowsAsk,
    ) -> Result<atlas_api::RowsChecked, Refusal> {
        self.at(at)?;
        let rows: Vec<atlas_choices::family_rows::Row> = ask
            .rows
            .iter()
            .map(|r| atlas_choices::family_rows::Row {
                value: r.value.clone(),
                name: r.name.clone(),
                sourced: r.source.is_some(),
            })
            .collect();
        // A set that exists: its rows held to its other values too (a value edited in place).
        let found = self.on(&ask.library, |wb| {
            Ok(match &ask.set {
                Some(set) => wb.session.set_row_refusals(set, ask.was, &rows),
                None => wb.session.row_refusals(&ask.base, &rows),
            })
        })?;
        Ok(atlas_api::RowsChecked {
            refusals: found
                .into_iter()
                .map(|r| atlas_api::RowRefusal {
                    row: r.row,
                    field: r.field.key().into(),
                    why: r.why,
                })
                .collect(),
            values: rows
                .iter()
                .map(|r| atlas_choices::family_rows::parse_value(&r.value))
                .collect(),
        })
    }

    fn constant_set(&self, at: Revision, library: &str, set: &str) -> Result<ConstantSet, Refusal> {
        self.at(at)?;
        let v = self.on(library, |wb| {
            crate::constants::set_view(&wb.session, library, set).map_err(|r| missing(r.0))
        })?;
        let mut sources = self.offered_for(FormFor::ConstantValue {
            library: library.into(),
            set: set.into(),
        });
        sources.extend(self.offered_for(FormFor::Binding {
            library: library.into(),
            set: set.into(),
        }));
        let nid_of = |name: &str| self.nid_of(library, name);
        constants::set(library, &v, &nid_of, sources).map_err(unread)
    }

    fn constant_family(
        &self,
        at: Revision,
        library: &str,
        family: &Family,
        argument: Option<&(FunctionId, usize)>,
    ) -> Result<FamilyYield, Refusal> {
        self.at(at)?;
        if let Some((function, _)) = argument {
            function.require_base_image()?;
        }
        self.on(library, |wb| {
            Ok(constants::yields(&crate::constants::family(
                &wb.session,
                &family.tree,
                &family.header,
                &family.prefix,
                argument.map(|(f, p)| (f.function.as_str(), *p)),
            )))
        })
    }

    fn constant_argument(
        &self,
        at: Revision,
        argument: &(FunctionId, usize),
    ) -> Result<ArgumentDetails, Refusal> {
        self.at(at)?;
        argument.0.require_base_image()?;
        let (function, position) = argument;
        let library = function.library.as_str();
        let a = self.on(library, |wb| {
            crate::constants::argument(&wb.session, &function.function, *position)
                .map_err(|r| missing(r.0))
        })?;
        let source_of = |set: &str| {
            self.offered_for(FormFor::Binding {
                library: library.into(),
                set: set.into(),
            })
            .into_iter()
            .next()
            .map(|l| l.pick)
        };
        Ok(constants::details(library, &a, &source_of))
    }

    fn constant_headers(
        &self,
        at: Revision,
        library: &str,
        tree: &str,
        argument: &(FunctionId, usize),
    ) -> Result<Vec<HeaderProposal>, Refusal> {
        self.at(at)?;
        argument.0.require_base_image()?;
        self.on(library, |wb| {
            Ok(constants::headers(&crate::constants::headers(
                &wb.session,
                tree,
                &argument.0.function,
                argument.1,
                None,
            )))
        })
    }

    fn arg_values(&self, at: Revision, function: &FunctionId) -> Result<Vec<ArgValues>, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        constants::arg_values(function, &self.reads_steps(function)?).map_err(unread)
    }

    fn project(&self, at: Revision) -> Result<Project, Refusal> {
        self.at(at)?;
        let root = self.root_path();
        let notes = self.notes.clone();
        // ATL-31: cheap; the progress is a query of its own. A project that measures no library
        // yet (ATL-64) is on the platform it was opened on, its firmware the one it was made for.
        let (platform, declared) = {
            let mut held = self.held.borrow_mut();
            match self.library.as_deref() {
                Some(library) => {
                    let wb = held.workbench(library)?;
                    (
                        wb.session.selection().platform.clone(),
                        Some(wb.session.declared()),
                    )
                }
                None => (held.inputs.platform().to_string(), None),
            }
        };
        let sets = crate::launch::under(&root, "sets");
        let choices = crate::launch::choices_on(&root, &sets, &platform);
        let store = project::store(self.held.borrow().store.as_deref()).ok();
        let mut p = project::project(&self.root, &choices, &platform, declared, store);
        if let Some(fw) = &self.firmware {
            p.firmware = Some(fw.clone());
        }
        p.notes = notes;
        if let Ok(project) = atlas_project::Project::open(&root) {
            for (group, notes) in &project.file.store.notes {
                if p.store
                    .as_ref()
                    .is_some_and(|s| s.groups.iter().any(|g| &g.group == group))
                {
                    p.notes
                        .extend(notes.iter().map(|note| format!("{group}: {note}")));
                }
            }
        }
        // ATL-84: a file of the callers' C kept that did not read, said once, after the others.
        p.notes.extend(self.kept_said());
        // ATL-12: the digest note sets itself right with Regenerate.
        p.actions = self
            .digest_note
            .filter(|i| *i < p.notes.len())
            .map(|note| NoteAction {
                note,
                title: "Regenerate".into(),
                job: Job::Regenerate,
            })
            .into_iter()
            .collect();
        let firmware = p
            .firmware
            .clone()
            .unwrap_or_else(|| atlas_format::conventions::REFERENCE.to_string());
        p.unmeasured = self.held.borrow_mut().unmeasured(&p.platform, &firmware);
        // ATL-66.5: every platform it holds, the one the session is on with its firmware.
        p.platforms = crate::commands::project::held_platforms(&root)
            .into_iter()
            .map(|(platform, firmware)| atlas_api::HeldPlatform {
                firmware: if platform == p.platform {
                    p.firmware.clone().or(firmware)
                } else {
                    firmware
                },
                platform,
            })
            .collect();
        if !p.platforms.iter().any(|h| h.platform == p.platform) {
            p.platforms.insert(
                0,
                atlas_api::HeldPlatform {
                    platform: p.platform.clone(),
                    firmware: p.firmware.clone(),
                },
            );
        }
        Ok(p)
    }

    fn notes(
        &self,
        at: Revision,
        library: Option<&str>,
    ) -> Result<Vec<atlas_api::FunctionNote>, Refusal> {
        self.at(at)?;
        // ATL-64: a project that measures nothing yet has no names entry to read.
        if self.library.is_none() {
            return Ok(Vec::new());
        }
        let libraries = match library {
            Some(l) => vec![l.to_string()],
            None => self.with_preview(|p, g| p.libraries(g))?.map_err(refused)?,
        };
        let held = self.held.borrow();
        let platform = held.inputs.platform().to_string();
        let wb = held
            .workbench
            .as_ref()
            .ok_or_else(|| missing("no library is open"))?;
        // Each library's names as the session holds them, its unsaved edits included, read
        // without making it the current one.
        Ok(libraries
            .iter()
            .flat_map(|lib| {
                wb.session
                    .with_library(lib, |l| crate::notes::in_names(&platform, lib, &l.names))
                    .unwrap_or_default()
            })
            .collect())
    }

    fn progress(&self, at: Revision) -> Result<ProjectProgress, Refusal> {
        self.at(at)?;
        // ATL-64: a project that measures nothing yet has nothing to count.
        if self.library.is_none() {
            return Ok(ProjectProgress::default());
        }
        // ATL-55.10: the project's sets on the session's platform, resolved once (as measured/ is
        // read); ATL-77: each counted by its list, the queue's own path, so that its tally is the
        // queue's groups.
        let root = self.root_path();
        let sets_dir = crate::launch::under(&root, "sets");
        let platform = self.held.borrow().inputs.platform().to_string();
        let (sets, resolving) = self.with_preview(|p, _| p.sets(&root, &sets_dir, &platform))?;
        // ATL-78: each library counted by the session's marks, as its queue counts it, unsaved
        // edits included, and no generated header read from disk (orbdata holds none); one whose
        // marks are not built for its revision is computing, shown as last built meanwhile.
        let libraries = self.with_preview(|p, g| p.libraries(g))?.map_err(refused)?;
        let (rows, computing) = self.library_rows(&libraries, false);
        // A set is listed once none of its libraries is computing, so that its list builds no
        // marks the libraries' rows wait for; until then it is shown as last counted, computing.
        let waiting: BTreeSet<&str> = computing.iter().map(String::as_str).collect();
        let mut counted = self.counted_sets.borrow_mut();
        let sets: Vec<(String, Result<FunctionList, String>)> = sets
            .into_iter()
            .filter_map(|(set, on)| {
                let on = match on {
                    Ok(on) => on,
                    Err(why) => return Some((set, Err(why))),
                };
                if on.members.iter().any(|(l, _)| waiting.contains(l.as_str())) {
                    return counted.get(&set).cloned().map(|l| (set, l));
                }
                let listed = self
                    .members_list(&ListQuery::default(), &on, Vec::new())
                    .map_err(|r| r.to_string());
                counted.insert(set.clone(), listed.clone());
                Some((set, listed))
            })
            .collect();
        let mut p = project::progress(&rows, computing, &sets);
        // Asked again while a set is still being resolved, as a library still being computed is
        // (a set waiting on a library is asked again with it).
        p.computing.extend(resolving);
        Ok(p)
    }

    fn configure(&mut self, c: Configure) -> Configured {
        self.at(c.against)?;
        let message = match &c.change {
            ProjectChange::Store { path } => {
                let store =
                    project::store(Some(Path::new(path))).map_err(|why| Refusal::Refused {
                        field: Some("store".into()),
                        why,
                    })?;
                let n = store.groups.len();
                let mut held = self.held.borrow_mut();
                held.store =
                    Some(std::fs::canonicalize(path).unwrap_or_else(|_| PathBuf::from(path)));
                held.forget_others();
                drop(held);
                format!("the store at {path}: {n} group(s)")
            }
            ProjectChange::Firmware { platform, firmware } => {
                let p = self.project(c.against)?;
                // docs/ui/redesign.md 11.7: the firmware the names are for on a platform is fixed
                // when the platform joins the project; another is only compared with.
                let held = p.platforms.iter().find(|h| h.platform == *platform);
                if let Some(fixed) = held
                    .and_then(|h| h.firmware.as_ref())
                    .filter(|f| *f != firmware)
                {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: atlas_api::firmware_fixed(platform, fixed),
                    });
                }
                let holds = p.store.as_ref().is_some_and(|s| {
                    s.firmwares()
                        .contains(&(platform.clone(), firmware.clone()))
                });
                if !holds {
                    return Err(Refusal::Refused {
                        field: Some("firmware".into()),
                        why: format!("the store holds no {platform} {firmware}"),
                    });
                }
                // ATL-66.5: the platform joins with it, written into store.needs.
                crate::commands::project::join(&self.root_path(), platform, firmware).map_err(
                    |why| Refusal::Refused {
                        field: Some("firmware".into()),
                        why,
                    },
                )?;
                if *platform == p.platform {
                    self.firmware = Some(firmware.clone());
                }
                self.held.borrow_mut().forget_others();
                if held.is_none() {
                    format!("{platform} {firmware} joins the project")
                } else {
                    format!("reading {platform} {firmware}")
                }
            }
        };
        match self.library.clone() {
            Some(library) => {
                let edits = self.edits_of(&library)?;
                self.history.edited(edits.clone(), edits, message.clone());
            }
            // ATL-64: a project that measures nothing yet has no edits to keep beside it.
            None => {
                self.history.changed();
            }
        }
        self.applied(message)
    }

    fn store_at(&self, at: Revision, path: &str) -> Result<atlas_api::Store, Refusal> {
        self.at(at)?;
        project::store(Some(Path::new(path))).map_err(|why| Refusal::Refused {
            field: Some("store".into()),
            why,
        })
    }

    fn dump_at(&self, at: Revision, path: &str) -> Result<atlas_api::DumpRead, Refusal> {
        self.at(at)?;
        crate::commands::store::dump_at(Path::new(path)).map_err(|why| Refusal::Refused {
            field: Some("dump".into()),
            why,
        })
    }

    fn pages_of(&self, at: Revision, function: &FunctionId) -> Result<FunctionPages, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        // Its page is written under the name it is shown by, in whichever library it is: names/'s,
        // else a known one (ATL-6).
        // ATL-17: its page as `atlas-cli manuals` would write it now, where its library's headers
        // declare it.
        let manual = self
            .with_preview(|p, g| p.declared_in(g, &function.library))?
            .unwrap_or_default()
            .into_iter()
            .find(|(_, nid)| *nid == function.function)
            .map(|(name, _)| PageId {
                name,
                section: "3".into(),
            });
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let freebsd = self
            .on_function(lib, nid, |wb| {
                let Some(m) = wb.carry(nid, MAN_WIDTH).matched else {
                    return Ok(None);
                };
                let tail = format!("/{}.{}", m.name, m.section);
                Ok(wb
                    .freebsd_pages(nid, MAN_WIDTH)
                    .iter()
                    .find(|p| p.manual.page.ends_with(&tail))
                    .filter(|p| p.manual.source.is_ok())
                    .map(|_| PageId {
                        name: m.name.clone(),
                        section: m.section.clone(),
                    }))
            })
            .unwrap_or(None);
        Ok(FunctionPages {
            function: function.clone(),
            manual,
            freebsd,
        })
    }

    fn history(&self, at: Revision) -> Result<History, Refusal> {
        self.at(at)?;
        Ok(self.history.summary())
    }

    fn unsaved(&self, at: Revision) -> Result<atlas_api::Unsaved, Refusal> {
        self.at(at)?;
        let held = self.held.borrow();
        Ok(held
            .workbench
            .as_ref()
            .map_or_else(atlas_api::Unsaved::default, |wb| wb.session.unsaved().api()))
    }

    fn listing(&self, at: Revision, function: &FunctionId) -> Result<Listing, Refusal> {
        self.at(at)?;
        let mut l = self.on_shown_function(function, |wb, shown| {
            let lines = wb.code_lines(shown).map_err(refused)?;
            let passed = wb.passed_along(shown).map_err(refused)?;
            let mut l = code::listing_with(function, &lines, None, &passed, |jump| {
                wb.jump_destination(shown, jump)
            });
            l.exports = match lines.iter().find_map(|line| line.address) {
                Some(address) => wb.exports_at(shown, address).map_err(refused)?,
                None => Vec::new(),
            };
            l.image = wb.image_read(shown);
            Ok(l)
        })?;
        l.banner = self.banner(function);
        Ok(l)
    }

    fn assembly_range(
        &self,
        at: Revision,
        range: &atlas_api::AssemblyRange,
    ) -> Result<atlas_api::AssemblyListing, Refusal> {
        self.at(at)?;
        self.on(&range.library, |wb| {
            let id = FunctionId {
                library: range.library.clone(),
                function: String::new(),
                image: range.image.clone(),
            };
            let measured = wb.function_measured(&id).map_err(refused)?;
            wb.code
                .as_ref()
                .ok_or_else(|| refused(Workbench::NO_CODE))?
                .assembly_range(&wb.session, &measured, range)
                .map_err(refused)
        })
    }

    fn listing_card(&self, at: Revision, call: &CallAt) -> Result<CallCard, Refusal> {
        self.at(at)?;
        let f = &call.function;
        let card = self.on_shown_function(f, |wb, shown| {
            wb.card(shown, CardFrom::Listing(call.line))
                .map(|card| code::card(&card))
                .map_err(refused)
        })?;
        Ok(card)
    }

    fn listing_menu(&self, at: Revision, token: &TokenAt) -> Result<TokenMenu, Refusal> {
        self.at(at)?;
        let m = self.menu_value(CodeView::Listing, token)?;
        let f = &token.function;
        code::menu(f, &m, |t| self.reading_pick(f, t))
            .map(|(m, _)| m)
            .map_err(unread)
    }

    fn follow(
        &self,
        at: Revision,
        view: View,
        call: &CallAt,
    ) -> Result<atlas_api::Followed, Refusal> {
        self.at(at)?;
        let f = &call.function;
        self.on_shown_function(f, |wb, shown| {
            let jump = match view {
                View::C => wb.jump_c(shown, call.line, call.call),
                View::Listing => wb.code_lines(shown).and_then(|lines| {
                    lines
                        .get(call.line)
                        .and_then(|line| line.jump.clone())
                        .ok_or_else(|| "nothing to follow on this line".into())
                }),
            }
            .map_err(refused)?;
            if matches!(jump, atlas_decomp::listing::Jump::Local(_)) {
                return match wb.follow(shown, call.line).map_err(refused)? {
                    crate::workbench::Followed::Line { line } => {
                        Ok(atlas_api::Followed::Line { line })
                    }
                    crate::workbench::Followed::Place { .. } => {
                        unreachable!("a local branch stays in the listing")
                    }
                };
            }
            let destination = wb.jump_destination(shown, &jump);
            let function = destination.function.ok_or_else(|| {
                refused(
                    destination
                        .unavailable
                        .clone()
                        .unwrap_or_else(|| "no function destination".into()),
                )
            })?;
            let mut message = destination.message;
            if let Some(why) = destination.unavailable {
                message.push_str(&format!("; code unavailable: {why}"));
            }
            Ok(atlas_api::Followed::Place { function, message })
        })
    }

    fn function_at(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::FunctionAt, Refusal> {
        self.at(at)?;
        let (function, name, start, end) =
            self.on(library, |wb| wb.function_at(address).map_err(refused))?;
        Ok(atlas_api::FunctionAt {
            function: FunctionId::base(library.to_string(), function),
            name,
            start,
            end,
        })
    }

    fn trial(&self, at: Revision, ask: &TrialAsk) -> Result<Vec<CodeLine>, Refusal> {
        self.at(at)?;
        ask.require_base_image()?;
        let TrialAsk::Local { local, name, ty } = ask else {
            let TrialAsk::Edits { function, edit } = ask else {
                unreachable!()
            };
            if let Some((_, _, answer)) = self
                .code_trials
                .borrow()
                .iter()
                .find(|(r, a, _)| *r == at && a == ask)
            {
                return answer.clone();
            }
            let answer = self.pending_code(function, edit);
            let mut trials = self.code_trials.borrow_mut();
            trials.retain(|(r, _, _)| *r == at);
            if trials.len() >= 64 {
                let _ = trials.remove(0);
            }
            trials.push((at, ask.clone(), answer.clone()));
            return answer;
        };
        let c = self.c_of(&local.function)?;
        let (i, j, _) = code::token_of(&c, local).ok_or_else(|| {
            missing(format!(
                "no token of the C is the local {}",
                local.storage.words()
            ))
        })?;
        let f = &local.function;
        let parts = vec![
            (crate::Part::Name, name.clone()),
            (crate::Part::Type, ty.clone()),
        ];
        self.on_edit_shown(f, |wb, shown| {
            let p = wb
                .trial_local(shown, (i, j), &parts)
                .map_err(|r| Refusal::Refused {
                    field: r.part.map(|p| {
                        match p {
                            crate::Part::Type => "type",
                            _ => "name",
                        }
                        .to_string()
                    }),
                    why: r.why,
                })?;
            code::function_c_with(f, &p, |jump| wb.jump_destination(shown, jump))
                .map(|c| c.lines)
                .map_err(unread)
        })
    }

    fn global_proposal(&self, at: Revision, token: &TokenAt) -> Result<GlobalProposal, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        let f = &token.function;
        let g = self.on(&f.library, |wb| {
            let shown = show(wb, &f.library, &f.function)?;
            wb.global_target(&shown, token.line, token.token)
                .map_err(refused)
        })?;
        let source = self
            .reading_pick(
                f,
                &Target::GlobalSource {
                    at: g.object.as_ref().map_or(g.start, |o| o.reading_at),
                },
            )
            .ok()
            .map(|pick| SourceLine {
                label: pick.words(),
                pick,
            });
        Ok(code::global(f, &g, source))
    }

    fn type_card(
        &self,
        at: Revision,
        ty: &atlas_api::TypeAt,
    ) -> Result<atlas_api::TypeCard, Refusal> {
        self.at(at)?;
        let f = &ty.function;
        self.on_shown_function(f, |wb, shown| {
            let mut card =
                code::type_card(&ty.name, |n| wb.type_described(shown, n)).map_err(refused)?;
            // ATL-85: a set of one's own says the person's notes, the family's and each value's.
            if let Some((note, values)) = wb.session.set_notes(&ty.name) {
                card.note = note;
                for v in &mut card.values {
                    v.note = values.get(&v.value).cloned();
                }
            }
            Ok(card)
        })
    }

    fn summary(&self, at: Revision, function: &FunctionId) -> Result<atlas_api::Summary, Refusal> {
        self.at(at)?;
        let f = function;
        let mut s = self.on_shown_function(f, |wb, shown| {
            let summary = wb.summary(shown).map_err(refused)?;
            let symbol = wb.decompile(shown).map_err(refused)?.name.clone();
            Ok(code::summary_with(f, &summary, &symbol, |jump| {
                wb.jump_destination(shown, jump)
            }))
        })?;
        // ATL-100.7 (decision-31): the known functions with the same code.
        if f.image.is_none() {
            s.same = self.held.borrow_mut().same_code(&f.library, &f.function);
        }
        Ok(s)
    }

    fn pointer_targets(
        &self,
        at: Revision,
        view: View,
        token: &TokenAt,
    ) -> Result<Vec<atlas_api::PointerTarget>, Refusal> {
        self.at(at)?;
        token.function.require_base_image()?;
        let line = match view {
            View::C => self.c_of(&token.function)?.lines.get(token.line).cloned(),
            View::Listing => self
                .listing(at, &token.function)?
                .lines
                .get(token.line)
                .map(|l| {
                    let mut line = l.line.clone();
                    line.addresses = l.address.into_iter().collect();
                    line
                }),
        }
        .ok_or_else(|| missing("No such code line"))?;
        let subject = line
            .tokens
            .get(token.token)
            .and_then(|t| t.subject.as_ref());
        let field = match subject {
            Some(Subject::Field { offset, .. }) => Some(*offset as i64),
            Some(Subject::Global { .. }) => None,
            _ => return Ok(Vec::new()),
        };
        self.on(&token.function.library, |wb| {
            let code = wb
                .code
                .as_ref()
                .ok_or_else(|| missing("No image is open"))?;
            let accesses = code.pointer_accesses(&wb.session).map_err(refused)?;
            let mut targets = Vec::new();
            for a in accesses
                .iter()
                .filter(|a| line.addresses.contains(&a.at) && field.is_none_or(|o| a.offset == o))
            {
                if let Some(Subject::Global { address }) = subject {
                    if a.global != *address {
                        continue;
                    }
                }
                let name = wb
                    .session
                    .global_proposal(a.global)
                    .ok()
                    .and_then(|p| p.scalar.map(|s| s.0))
                    .unwrap_or_else(|| format!("{:#x}", a.global));
                let target = atlas_api::PointerTarget {
                    library: token.function.library.clone(),
                    global: a.global,
                    name,
                    offset: a.offset,
                };
                if !targets.contains(&target) {
                    targets.push(target);
                }
            }
            Ok(targets)
        })
    }

    fn pointer_accesses(
        &self,
        at: Revision,
        target: &atlas_api::PointerTarget,
    ) -> Result<Vec<atlas_api::PointerAccess>, Refusal> {
        self.at(at)?;
        self.on(&target.library, |wb| {
            let code = wb
                .code
                .as_ref()
                .ok_or_else(|| missing("No image is open"))?;
            let accesses = code.pointer_accesses(&wb.session).map_err(refused)?;
            let mut rows = Vec::new();
            for a in accesses
                .iter()
                .filter(|a| a.global == target.global && a.offset == target.offset)
            {
                let (function, name, _, _) = wb.function_at(a.function).map_err(refused)?;
                let row = atlas_api::PointerAccess {
                    function: FunctionId::base(target.library.clone(), function),
                    name,
                    at: a.at,
                    width: a.width,
                    kind: match a.direction {
                        crate::pointer_access::Direction::Read => atlas_api::TouchKind::Read,
                        crate::pointer_access::Direction::Write => atlas_api::TouchKind::Write,
                        crate::pointer_access::Direction::ReadWrite => {
                            atlas_api::TouchKind::ReadWrite
                        }
                    },
                };
                if !rows.contains(&row) {
                    rows.push(row);
                }
            }
            rows.sort_by_key(|r| r.at);
            Ok(rows)
        })
    }

    fn touches(
        &self,
        at: Revision,
        library: &str,
        address: u64,
    ) -> Result<atlas_api::Touches, Refusal> {
        self.at(at)?;
        self.on(library, |wb| wb.session.touches(library, address))
    }

    fn data_xrefs(
        &self,
        at: Revision,
        ask: &atlas_api::DataXrefsAsk,
    ) -> Result<atlas_api::DataXrefs, Refusal> {
        self.at(at)?;
        ask.end()?;
        self.on(&ask.library, |wb| {
            let id = run::function_id(&ask.library, "", ask.image.as_deref());
            let measured = wb.function_measured(&id).map_err(missing)?;
            wb.session.data_xrefs(&measured, ask)
        })
    }

    fn call_sites(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        self.at(at)?;
        self.on_shown_function(function, |wb, _| {
            wb.call_sites(&function.function, function).map_err(refused)
        })
    }

    fn sony_constants(
        &self,
        at: Revision,
        library: &str,
        ask: &atlas_api::ConstantSearch,
    ) -> Result<atlas_api::SonyConstants, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            crate::constant_names::search(&wb.session, ask).map_err(|r| refused(r.0))
        })
    }

    fn call_sites_at(
        &self,
        at: Revision,
        library: &str,
        image: Option<&str>,
        address: u64,
    ) -> Result<atlas_api::CallSites, Refusal> {
        self.at(at)?;
        let Some(image) = image else {
            let function = self.function_at(at, library, address)?;
            return self.call_sites(at, &function.function);
        };
        let id = self.function_in_image(library, image, address)?;
        self.call_sites(at, &id)
    }

    fn kept_c(&self, at: Revision, function: &FunctionId) -> Result<FunctionC, Refusal> {
        self.at(at)?;
        if function.image.is_some() {
            self.on_shown_function(function, |_, _| {
                Err(missing(format!("no C of {} is kept", function.function)))
            })
        } else {
            self.kept_c_of(function)
        }
    }

    fn kept_current(&self, at: Revision, function: &FunctionId) -> Result<bool, Refusal> {
        self.at(at)?;
        self.kept_current_of(function)
    }

    fn library_find(
        &self,
        at: Revision,
        ask: &atlas_api::FindAsk,
    ) -> Result<atlas_api::LibraryFound, Refusal> {
        self.at(at)?;
        self.found
            .borrow()
            .iter()
            .find(|(r, f)| *r == at && f.ask == *ask)
            .map(|(_, f)| f.clone())
            .ok_or_else(|| {
                missing(format!(
                    "{:?} was not searched for in {} at this revision: Find over the whole \
                     library runs it",
                    ask.text, ask.library
                ))
            })
    }

    fn split_panel(&self, at: Revision, local: &LocalId) -> Result<atlas_api::SplitPanel, Refusal> {
        self.at(at)?;
        let f = &local.function;
        let storage = code::storage_of(&local.storage).map_err(refused)?;
        let form = self.customize_form(at, local).ok();
        self.on_edit_shown(f, |wb, shown| {
            wb.split_panel(shown, storage)
                .map(|(p, saved)| code::split_panel(local, &p, &saved, form.as_ref()))
                .map_err(refused)
        })
    }

    fn internal(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::Internal, Refusal> {
        self.at(at)?;
        let f = function;
        self.on_edit_shown(f, |wb, shown| {
            wb.internal(shown)
                .map(|i| code::internal(f, &i))
                .map_err(refused)
        })
    }

    fn image_structures(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::ImageStructures, Refusal> {
        self.at(at)?;
        let f = function;
        self.on_edit_shown(f, |wb, _| {
            let mut list = wb
                .image_structures()
                .map(|l| structures::list(f, l))
                .map_err(refused)?;
            list.globals = wb.image_globals().map_err(refused)?;
            list.image = wb.image_read_as().map_err(refused)?;
            Ok(list)
        })
    }

    fn image_structure(
        &self,
        at: Revision,
        of: &atlas_api::StructureAt,
    ) -> Result<atlas_api::ImageStructure, Refusal> {
        self.at(at)?;
        let f = &of.function;
        self.on_edit_shown(f, |wb, shown| {
            wb.image_structure(shown, &of.name)
                .map(|v| structures::view(f, v))
                .map_err(missing)
        })
    }

    fn field_type_size(
        &self,
        at: Revision,
        of: &atlas_api::TypeSizeAt,
    ) -> Result<Option<u64>, Refusal> {
        self.at(at)?;
        let f = &of.function;
        self.on_edit_shown(f, |wb, _| wb.field_type_size(&of.spelling).map_err(refused))
    }

    fn header(&self, at: Revision, library: &str) -> Result<HeaderPreview, Refusal> {
        self.at(at)?;
        let own = atlas_generate::generate::header_file(library);
        let (mut preview, blocks) = self.with_preview(|p, g| {
            let (files, refused) = match p.headers(g, library) {
                Ok(files) => {
                    let mut out: Vec<GeneratedFile> = files
                        .into_iter()
                        .filter(|(name, _)| name != atlas_generate::generate::TYPES_FILE)
                        .map(|(name, text)| GeneratedFile { name, text })
                        .collect();
                    out.sort_by_key(|f| f.name != own);
                    (out, None)
                }
                Err(why) => (Vec::new(), Some(why)),
            };
            // ATL-55.10: where each function the header declares stands in its own file, by the
            // link to its evidence, else by the block the header carries for it, generated alone
            // by the code that writes the header (ATL-56.1); kept for the library's revision.
            let kept = p.declarations(g, library);
            let spans = match (&refused, &kept) {
                (None, None) => {
                    let declared = p.declared_in(g, library).unwrap_or_default();
                    let text = files
                        .iter()
                        .find(|f| f.name == own)
                        .map(|f| f.text.clone())
                        .unwrap_or_default();
                    super::header::function_spans(
                        atlas_generate::platform::Target::of_dir(&g.paths.measured),
                        library,
                        &text,
                        declared,
                        |nid| p.header_block(g, library, nid),
                    )
                }
                _ => Vec::new(),
            };
            let blocks = (kept, spans);
            (
                HeaderPreview {
                    library: library.to_string(),
                    files,
                    refused,
                    asserts: p.asserts(g, library),
                    declarations: Vec::new(),
                },
                blocks,
            )
        })?;
        let (kept, spans) = blocks;
        if let Some(kept) = kept.filter(|_| preview.refused.is_none()) {
            preview.declarations = kept;
        } else if let Some(text) = preview
            .files
            .iter()
            .find(|f| f.name == own)
            .map(|f| f.text.clone())
        {
            let d = self.on(library, |wb| {
                Ok(super::header::declarations(library, &text, spans, wb))
            })?;
            self.with_preview(|p, g| p.keep_declarations(g, library, d.clone()))?;
            preview.declarations = d;
        }
        Ok(preview)
    }

    fn preview_page(&self, at: Revision, path: &str) -> Result<PreviewFile, Refusal> {
        self.at(at)?;
        if let Some(function) = super::image_preview::function(path)? {
            let c = self.function_c(at, &function)?;
            let reading = self.reading(at, &function)?;
            return Ok(super::image_preview::page(path, &c, &reading));
        }
        let mandoc = self.mandoc()?.0;
        let body = self.with_preview(|p, g| -> Result<Option<Vec<u8>>, String> {
            let site = p.site(g)?;
            atlas_generate::site::page(&site, &mandoc, path).transpose()
        })?;
        let body = match body {
            Ok(Some(b)) => b,
            Ok(None) => return Err(missing(format!("the site has no {path}"))),
            Err(why) => return Err(refused(format!("atlas-cli site refuses: {why}"))),
        };
        Ok(PreviewFile {
            path: path.to_string(),
            content_type: crate::preview::content_type(path).to_string(),
            body,
        })
    }

    fn preview_url(&self, at: Revision, function: &FunctionId) -> Result<String, Refusal> {
        self.at(at)?;
        if function.image.is_some() {
            self.on_shown_function(function, |_, _| Ok(()))?;
            return Ok(super::image_preview::url(function));
        }
        let declared = self
            .with_preview(|p, g| p.declared_in(g, &function.library))?
            .map_err(refused)?;
        Ok(declared
            .into_iter()
            .find(|(_, nid)| *nid == function.function)
            .map_or_else(
                || atlas_generate::reader::library_url(&function.library),
                |(name, _)| atlas_generate::reader::function_url(&function.library, &name),
            ))
    }

    fn command(&mut self, command: Command) -> Result<Applied, Refusal> {
        let applied = self.apply(command)?;
        // ATL-56.1: the library's check at the new revision, made once for it now, with the
        // edit, so the results asked next say whether it is written and stay as cheap as before
        // (the Manual view asks the same check at every revision).
        if let Some(library) = self.library.clone() {
            self.with_preview(|p, g| {
                p.verdict(g, &library);
            })?;
        }
        Ok(applied)
    }

    fn submit_function(
        &mut self,
        submission: atlas_api::SubmitFunction,
    ) -> atlas_api::SubmitResult {
        self.submit(submission)
    }

    fn save_submission(&mut self, against: Revision) -> Result<atlas_api::SubmissionSave, Refusal> {
        self.at(against)?;
        let (_, saved) = self.save_choices(&[], true)?;
        let report = self.history.summary().last_save.unwrap_or_default();
        let rolled_back = saved.preflight_refused;
        if rolled_back {
            let edits = self.history.rollback(self.history.revision())?;
            self.restore(edits)?;
        }
        let (written, not_written) = saved.results.into_iter().fold(
            (Vec::new(), Vec::new()),
            |(mut written, mut not_written), (path, result)| {
                if result.is_ok() {
                    written.push(path.display().to_string());
                } else {
                    not_written.push(path.display().to_string());
                }
                (written, not_written)
            },
        );
        Ok(atlas_api::SubmissionSave {
            save: report,
            rolled_back,
            written,
            not_written,
        })
    }

    fn preview_submit_function(
        &self,
        submission: atlas_api::SubmitFunction,
    ) -> atlas_api::SubmitPreviewResult {
        self.preview_submission(submission)
    }

    fn result(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<atlas_api::FunctionResult, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.result_of(function)
    }

    fn preview_edit(&self, at: Revision, edit: &Edit) -> Result<atlas_api::EditPreview, Refusal> {
        self.at(at)?;
        edit.require_base_image()?;
        self.preview_of(edit)
    }

    fn review(&self, at: Revision) -> Result<atlas_api::Review, Refusal> {
        self.at(at)?;
        Ok(self.reviewing()?.review())
    }

    fn review_detail(
        &self,
        at: Revision,
        change: usize,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        self.at(at)?;
        self.reviewing()?
            .live()
            .detail(&atlas_api::ReviewAsk::Change(change))
    }

    fn pull_requests(&self, at: Revision) -> Result<Vec<atlas_api::PullRequestReview>, Refusal> {
        self.at(at)?;
        let ask = self.review_ask(crate::review::Of::Pull(String::new()))?;
        let pulls = crate::review::pulls::list(
            &ask.place.root,
            &ask.cache,
            Some(&ask.inputs.modules),
            &self.pull_requests,
            &self.pulls_read,
        )
        .map_err(refused)?;
        self.stop_moved(&pulls);
        Ok(pulls)
    }

    fn pull_requests_known(
        &self,
        at: Revision,
        asked: u64,
    ) -> Result<atlas_api::KnownPullRequests, Refusal> {
        self.at(at)?;
        let ask = self.review_ask(crate::review::Of::Pull(String::new()))?;
        let known = self.listing.known(ask, (asked, at))?;
        // Heads named before are not those the host has now.
        if !known.asking {
            self.stop_moved(&known.pulls);
        }
        Ok(known)
    }

    fn review_function_detail(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        self.at(at)?;
        self.reviewing()?
            .live()
            .detail(&atlas_api::ReviewAsk::Compared(function.clone()))
    }

    fn review_function_after(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::ReviewDetail, Refusal> {
        self.at(at)?;
        self.reviewing()?
            .live()
            .detail(&atlas_api::ReviewAsk::After(function.clone()))
    }

    fn review_call_sites(
        &self,
        at: Revision,
        function: &atlas_api::ReviewFunctionId,
    ) -> Result<atlas_api::CallSites, Refusal> {
        self.at(at)?;
        self.reviewing()?.live().call_sites(function)
    }

    fn review_ready(&self, at: Revision, ask: &atlas_api::ReviewAsk) -> Result<bool, Refusal> {
        self.at(at)?;
        self.reviewing()?.live().ready(ask)
    }

    fn open_review(&mut self, id: JobId) -> Result<Applied, Refusal> {
        let shown = self.jobs.listed(id)?;
        self.keep_review(shown)?;
        self.history.changed();
        self.applied("the pull request is open; its checks are still running".into())
    }

    fn merge_review(&mut self, merge: atlas_api::MergeReview) -> Result<Applied, Refusal> {
        self.at(merge.against)?;
        let review = self.reviewing()?.review();
        let ask = self.review_ask(crate::review::Of::Pull(merge.pr.clone()))?;
        let message = crate::review::pulls::merge(
            &ask.place.root,
            &ask.cache,
            Some(&ask.inputs.modules),
            &review,
            &merge,
            &self.pull_requests,
            &self.pulls_read,
        )
        .map_err(refused)?;
        if let Some(review) = self.review.as_ref() {
            review.live().change(|r| r.merged = true);
        }
        // The branch it merged into moved, and others may be compared with it.
        self.listing.read_again();
        self.history.changed();
        self.applied(message)
    }

    fn review_functions(&self, at: Revision) -> Result<Vec<atlas_api::ReviewFunction>, Refusal> {
        self.at(at)?;
        let live = self.reviewing()?.live();
        let pr = live.with(|r| r.pr.clone());
        let ask = self.review_ask(crate::review::Of::Pull(pr.clone()))?;
        crate::review::marks::get(
            &crate::review::marks::path(&ask.cache, &ask.place.root),
            &pr,
            live.functions(),
        )
        .map_err(refused)
    }

    fn mark_review(&mut self, mark: atlas_api::MarkReview) -> Result<Applied, Refusal> {
        self.at(mark.against)?;
        if matches!(&mark.mark, atlas_api::ReviewMark::Returned { comment } if comment.trim().is_empty())
        {
            return Err(Refusal::Refused {
                field: Some("comment".into()),
                why: "returning a function needs a comment".into(),
            });
        }
        let live = self.reviewing()?.live();
        if live.with(|r| r.mine.is_some() || r.merged || r.pr != mark.pr) {
            return Err(refused(
                "open this pull request before marking its function",
            ));
        }
        let ask = self.review_ask(crate::review::Of::Pull(mark.pr.clone()))?;
        // The head now, before deciding: an external correction must not be approved from the C and
        // choices of an earlier commit. It waits for no fetch, the list's or a review's.
        let head = crate::review::git::head(&ask.place.root, &mark.pr, &ask.cache)
            .map_err(|why| refused(atlas_api::words::mark_not_recorded(&why)))?;
        if live.with(|r| r.head != head) {
            live.stop(crate::review::live::MOVED);
            return Err(refused(crate::review::live::MOVED));
        }
        crate::review::marks::set(
            &crate::review::marks::path(&ask.cache, &ask.place.root),
            &mark,
            live.functions(),
        )
        .map_err(refused)?;
        live.marked(
            &mark.function,
            matches!(mark.mark, atlas_api::ReviewMark::Unread),
        );
        self.history.changed();
        self.applied("function review kept".into())
    }

    fn start_job(&mut self, start: StartJob) -> Result<Started, Refusal> {
        self.at(start.against)?;
        if let atlas_api::Job::Review { pr } = &start.job {
            let ask = self.review_ask(crate::commands::review::Of::Pull(pr.clone()))?;
            return jobs::start_review(&mut self.jobs, &start.job, ask);
        }
        // ATL-72: the working tree reviewed, the session's unsaved edits named and left out.
        if let atlas_api::Job::ReviewChanges = &start.job {
            let unsaved = self.history.summary().undo;
            let ask = self.review_ask(crate::commands::review::Of::WorkingTree { unsaved })?;
            return jobs::start_review(&mut self.jobs, &start.job, ask);
        }
        if let atlas_api::Job::Commit { .. } = &start.job {
            return self.start_commit_as(&start.job, None);
        }
        if let atlas_api::Job::Find { library, .. } = &start.job {
            let (apart, ids, unshown) = self.find_inputs(library)?;
            return jobs::start_find(
                &mut self.jobs,
                &start.job,
                start.against,
                apart,
                ids,
                unshown,
            );
        }
        // ATL-66.3: Measure without a platform measures the session's (a PS5 library into
        // measured/ps5/); Regenerate covers every platform store.needs names.
        let platform = self.held.borrow().inputs.platform().to_string();
        let unsaved = !self.history.summary().undo.is_empty();
        let place = self.held.borrow().place();
        jobs::start(&mut self.jobs, &start.job, &place, unsaved, &platform)
    }

    fn finish_job(&mut self, id: JobId) -> Result<Applied, Refusal> {
        if self.jobs.measuring(id) && !self.history.summary().undo.is_empty() {
            return Err(refused(
                "the session has unsaved edits: save or discard them, then finish the job",
            ));
        }
        let (staged, message, staging) = self.jobs.take(id)?;
        // Firmware notes were saved before take consumed the pending result.
        if !matches!(staged, jobs::Staged::Firmware { .. }) {
            jobs::apply(&staged, staging.as_deref())
                .map_err(|e| refused(format!("{message}: not applied ({e}); nothing changed")))?;
        }
        if let jobs::Staged::Review(made) = staged {
            self.keep_review(made)?;
            self.history.changed();
            return self.applied(message);
        }
        if let jobs::Staged::Found(made) = staged {
            return self.keep_found(*made, message);
        }
        if let jobs::Staged::Committed(made) = staged {
            // ATL-72: the files are as they were; the review shows the commits made from it.
            if let Some(r) = self.review.as_deref_mut() {
                r.committed(made);
            }
            self.history.changed();
            return self.applied(message);
        }
        let mut held = self.held.borrow_mut();
        held.forget_others();
        match staged {
            jobs::Staged::Store | jobs::Staged::Firmware { .. } => {
                drop(held);
                self.history.changed();
            }
            jobs::Staged::File { .. } | jobs::Staged::Measured { .. } => {
                // measured/ changed under the session: it is read again on the next query.
                held.workbench = None;
                // ATL-64: a project that measured nothing before opens the library it measured.
                if self.library.is_none() {
                    self.library = crate::commands::project::first_library(
                        &held.inputs.root,
                        held.inputs.platform(),
                    );
                }
                drop(held);
                // What the preview computed from the old measured/ is computed again.
                *self.preview.borrow_mut() = crate::preview::Preview::default();
                if matches!(staged, jobs::Staged::Measured { .. }) {
                    if let Some(i) = self.digest_note.take() {
                        if i < self.notes.len() {
                            self.notes.remove(i);
                        }
                    }
                }
                self.history.discarded();
            }
            jobs::Staged::Review(_) | jobs::Staged::Found(_) | jobs::Staged::Committed(_) => {}
        }
        self.applied(message)
    }

    fn firmware_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::FirmwareComparison, Refusal> {
        self.at(at)?;
        self.on(library, |wb| {
            crate::compare::firmware_comparison(wb, other).map_err(refused)
        })
    }

    fn code_comparison(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        self.on_function(&function.library, &function.function, |wb| {
            crate::compare::code_comparison(wb, &function.function, other).map_err(refused)
        })
    }

    fn nid_of(&self, at: Revision, name: &str) -> Result<String, Refusal> {
        self.at(at)?;
        Ok(atlas_shared::nid(name))
    }

    fn select(&mut self, s: atlas_api::Select) -> Result<Applied, Refusal> {
        self.at(s.against)?;
        let platform = s.selection.platform;
        let root = self.root_path();
        let held = crate::commands::project::held_platforms(&root);
        let Some((_, firmware)) = held.iter().find(|(p, _)| *p == platform).cloned() else {
            return Err(Refusal::Refused {
                field: Some("platform".into()),
                why: format!(
                    "the project holds no {platform}: a firmware of it joins it in Project"
                ),
            });
        };
        if self.held.borrow().inputs.platform() == platform {
            return self.applied(format!("already on {platform}"));
        }
        let unsaved = self
            .unsaved(self.history.revision())
            .map(|u| u.edits())
            .unwrap_or(0);
        if unsaved > 0 {
            return Err(refused(
                "save first: another platform opens another names file",
            ));
        }
        {
            let mut held = self.held.borrow_mut();
            held.inputs.platform = Some(platform.clone());
            held.workbench = None;
            held.forget_others();
        }
        // What was read on the other platform is read again on this one.
        *self.preview.borrow_mut() = crate::preview::Preview::default();
        *self.reads.borrow_mut() = None;
        self.found.borrow_mut().clear();
        self.firmware = firmware.clone();
        self.library = crate::commands::project::first_library(&root, &platform);
        // Nothing is unsaved: what Undo held was of the other platform's session.
        self.history.discarded();
        let fw = firmware.map(|f| format!(" {f}")).unwrap_or_default();
        self.applied(format!("on {platform}{fw}"))
    }

    fn other_sides(
        &self,
        at: Revision,
        function: &FunctionId,
    ) -> Result<Vec<atlas_api::OtherSide>, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        // ATL-66.8: its record and the layouts reached through it, as the platform comparison
        // compares them.
        let (here, here_layouts) = self.on(lib, |wb| {
            let doc = wb.session.shown_measured().unwrap_or(wb.session.measured());
            let layouts: std::collections::BTreeMap<String, serde_json::Value> =
                crate::compare::layouts_of(doc, nid)
                    .into_iter()
                    .map(|(k, v)| (k, v.clone()))
                    .collect();
            Ok((wb.session.record(nid).clone(), layouts))
        })?;
        let here_layouts: std::collections::BTreeMap<String, &serde_json::Value> =
            here_layouts.iter().map(|(k, v)| (k.clone(), v)).collect();
        let root = self.root_path();
        let current = self.held.borrow().inputs.platform().to_string();
        let mut out = Vec::new();
        for (platform, firmware) in crate::commands::project::held_platforms(&root) {
            if platform == current {
                continue;
            }
            // ATL-66.7: what its entry there offers to take, by the take's own path.
            let entry = self
                .offer_of(function, &platform, TakeCheck::OnceReady)?
                .map(|o| o.there);
            let mut held = self.held.borrow_mut();
            let (is, facts) = match held.measured_on(&platform, lib) {
                Some(doc) => {
                    let there = &doc["functions"][nid];
                    if there.is_null() {
                        (atlas_api::OtherIs::Absent, Vec::new())
                    } else {
                        let facts = crate::compare::differing(crate::compare::facts_on_both(
                            (&here, &here_layouts),
                            (there, &crate::compare::layouts_of(&doc, nid)),
                        ));
                        if facts.is_empty() {
                            (atlas_api::OtherIs::Same, facts)
                        } else {
                            (atlas_api::OtherIs::Differs, facts)
                        }
                    }
                }
                None => match held.nids_on(&platform, firmware.as_deref(), lib) {
                    Some((nids, _)) if nids.contains(nid) => {
                        (atlas_api::OtherIs::NotMeasured, Vec::new())
                    }
                    _ => (atlas_api::OtherIs::Absent, Vec::new()),
                },
            };
            // ATL-100.7 (decision-31 point 7): its code there against its code here, read from
            // both images, never written.
            let code = match is {
                atlas_api::OtherIs::Same | atlas_api::OtherIs::Differs => {
                    held.code_there(lib, nid, &platform)
                }
                _ => None,
            };
            drop(held);
            // ATL-73: this entry offered to take there, where every fact is the same.
            let send = if is == atlas_api::OtherIs::Same {
                self.send_of(function, &platform, true, TakeCheck::OnceReady)?
                    .map(|o| atlas_api::EntrySend {
                        holds: o.there.holds,
                        reading: o.there.reading,
                        ready: o.there.ready,
                        there: o.there.here,
                        needs: o.there.needs,
                    })
            } else {
                None
            };
            out.push(atlas_api::OtherSide {
                platform,
                firmware,
                is,
                facts,
                entry,
                send,
                code,
            });
        }
        Ok(out)
    }

    fn platform_comparison(
        &self,
        at: Revision,
        library: &str,
        other: &str,
    ) -> Result<atlas_api::PlatformComparison, Refusal> {
        self.at(at)?;
        let (firmware, there, names) = self.other_platform(library, other)?;
        let platform = self.held.borrow().inputs.platform().to_string();
        // The firmware the names are for on this platform, as the project holds it.
        let own = crate::commands::project::held_platforms(&self.root_path())
            .into_iter()
            .find(|(p, _)| *p == platform)
            .and_then(|(_, f)| f);
        let other = crate::compare::OtherPlatform {
            platform: other,
            firmware: firmware.as_deref(),
            measured: &there,
            names: names.as_deref(),
        };
        // The measurements compared once while neither changes; the names each time.
        let key = (other.platform.to_string(), library.to_string());
        let cached = self.held.borrow().other_facts.get(&key).cloned();
        let (answer, made) = self.on(library, |wb| {
            let facts = cached.unwrap_or_else(|| {
                std::sync::Arc::new(crate::compare::platform_facts(
                    wb.session.measured(),
                    other.measured,
                ))
            });
            let answer =
                crate::compare::platform_comparison(wb, &platform, own.as_deref(), &other, &facts);
            Ok((answer, facts))
        })?;
        self.held.borrow_mut().other_facts.insert(key, made);
        Ok(answer)
    }

    fn platform_code(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodeComparison, Refusal> {
        self.at(at)?;
        function.require_base_image()?;
        let (firmware, there, _) = self.other_platform(&function.library, other)?;
        let platform = self.held.borrow().inputs.platform().to_string();
        let other = crate::compare::OtherPlatform {
            platform: other,
            firmware: firmware.as_deref(),
            measured: &there,
            names: None,
        };
        self.on_function(&function.library, &function.function, |wb| {
            crate::compare::platform_code(wb, &function.function, &platform, &other)
                .map_err(refused)
        })
    }

    fn code_pairs(
        &self,
        at: Revision,
        function: &FunctionId,
        other: &str,
    ) -> Result<atlas_api::CodePairs, Refusal> {
        self.at(at)?;
        self.pairs_beside(function, other)
    }
}

/// How many finished Finds the session keeps the matches of (ATL-59.12).
const FOUND_KEPT: usize = 8;

impl App {
    /// ATL-59.12: what a Find over `library` reads: its C apart from the session, and every
    /// function of its image the code view shows, by identity, by its start: an export by the NID
    /// its measurement knows it by, any other start as `fn_<address>`; and the exports it
    /// measures by none of their NIDs, which the code view cannot show, with why.
    #[allow(clippy::type_complexity)]
    fn find_inputs(
        &self,
        library: &str,
    ) -> Result<
        (
            crate::code::Apart,
            Vec<(u64, FunctionId)>,
            Vec<(FunctionId, String)>,
        ),
        Refusal,
    > {
        self.on(library, |wb| {
            let code = wb
                .code
                .as_ref()
                .ok_or_else(|| refused(Workbench::NO_CODE))?;
            let measured = wb.session.shown_measured().map_err(refused)?;
            let apart = code.apart(&wb.session, measured).map_err(refused)?;
            let known = &wb.session.measured()["functions"];
            let id = |function: String| FunctionId::base(library.to_string(), function);
            let (mut ids, mut unshown) = (Vec::new(), Vec::new());
            for (address, nids) in &apart.starts {
                if nids.is_empty() {
                    ids.push((*address, id(format!("fn_{address:x}"))));
                    continue;
                }
                match nids.iter().find(|n| known.get(n.as_str()).is_some()) {
                    Some(nid) => ids.push((*address, id(nid.clone()))),
                    None => unshown.push((
                        id(nids[0].clone()),
                        format!(
                            "{library} measures none of the NIDs exported at {address:#x}, so its 
                             code is not shown"
                        ),
                    )),
                }
            }
            Ok((apart, ids, unshown))
        })
    }

    /// ATL-59.12: a Find finished: its matches kept for [`Atlas::library_find`] at the revision
    /// it searched, the C it read taken into the session's where decomp is still told what it
    /// was. Nothing of the project changes, so the revision stays; a find of a revision the
    /// project has left is refused, its C dropped.
    fn keep_found(&mut self, made: jobs::Found, message: String) -> Result<Applied, Refusal> {
        if made.at != self.history.revision() {
            return Err(refused(format!(
                "{message}: the project changed while it ran, so it is dropped: find again"
            )));
        }
        let library = made.found.ask.library.clone();
        let kept = self
            .on(&library, |wb| {
                let measured = wb.session.shown_measured().map_err(refused)?;
                Ok(wb.code.as_ref().map_or(0, |code| {
                    code.adopt(&wb.session, measured, &made.key, made.read)
                }))
            })
            .unwrap_or(0);
        let mut found = self.found.borrow_mut();
        found.retain(|(r, f)| *r == made.at && f.ask != made.found.ask);
        found.push((made.at, made.found));
        let excess = found.len().saturating_sub(FOUND_KEPT);
        found.drain(..excess);
        drop(found);
        self.applied(format!("{message}; the C of {kept} more function(s) kept"))
    }

    fn save_choices(
        &mut self,
        confirmed: &[String],
        require_all: bool,
    ) -> Result<(Applied, crate::workbench::Saved), Refusal> {
        let paths: Vec<PathBuf> = confirmed.iter().map(PathBuf::from).collect();
        let saved = {
            let mut held = self.held.borrow_mut();
            let wb = held
                .workbench
                .as_mut()
                .ok_or_else(|| refused("no library is open: nothing to save"))?;
            let mut saved = wb.save_with_policy(&paths, require_all);
            let files: Vec<Option<(String, crate::FileOf)>> = saved
                .results
                .iter()
                .map(|(p, _)| wb.session.file_of(p))
                .collect();
            let current = wb.session.library().to_string();
            let mut preview = self.preview.borrow_mut();
            let transposed = match if require_all && saved.results.iter().any(|(_, r)| r.is_err()) {
                Ok(None)
            } else {
                held.write_transposition(&mut preview.transpositions)
            } {
                Ok(note) => note,
                Err(why) if crate::model_batch::transaction::is_active() => {
                    return Err(refused(why))
                }
                Err(why) => Some(why),
            };
            if let Some(note) = transposed {
                saved.message = format!("{} · {note}", saved.message);
            }
            (saved, files, current)
        };
        let (saved, files, current) = saved;
        if saved.results.iter().all(|(_, r)| r.is_ok()) {
            self.history.saved();
            return Ok((self.applied(saved.message.clone())?, saved));
        }
        // ATL-62: every file whose check passes is written; the edits of one refused stay.
        self.partly_saved(&saved, files, &current, saved.preflight_refused)?;
        Ok((self.applied(saved.message.clone())?, saved))
    }

    /// [`Atlas::command`]'s edit applied.
    fn apply(&mut self, command: Command) -> Result<Applied, Refusal> {
        self.at(command.against)?;
        match &command.edit {
            Edit::Undo => {
                let (edits, message, _) = self.history.undo(command.against)?;
                self.restore(edits)?;
                return self.applied(message);
            }
            Edit::Redo => {
                let (edits, message, _) = self.history.redo(command.against)?;
                self.restore(edits)?;
                return self.applied(message);
            }
            Edit::Save { confirmed } => {
                return self
                    .save_choices(confirmed, false)
                    .map(|(applied, _)| applied);
            }
            Edit::Discard => {
                let discarded = {
                    let mut held = self.held.borrow_mut();
                    let wb = held
                        .workbench
                        .as_mut()
                        .ok_or_else(|| refused("no library is open: nothing to discard"))?;
                    wb.discard().map_err(refused)
                }?;
                self.history.discarded();
                return self.applied(discarded.message);
            }
            _ => {}
        }
        let reqs = self.requests(&command.edit)?;
        let library = match reqs.first() {
            Some(r) => r.library().to_string(),
            None => return Err(refused("an edit of nothing")),
        };
        let before = self.edits_of(&library)?;
        let functions = edited(&command.edit).into_iter();
        let (reasons_only, others): (Vec<_>, Vec<_>) = functions
            .filter(|(function, _)| function.library == library)
            .partition(|(_, only_reasons)| *only_reasons);
        let run = || -> Result<Vec<String>, Refusal> {
            // atl-107.77: the followed names are written with the edit, one entry of the history.
            // A reason changes nothing of the C, so where there is nothing else they are written
            // over the C the function has already.
            for (function, _) in &reasons_only {
                self.write_followed(function)?;
            }
            reqs.iter().map(|r| self.run(r)).collect()
        };
        let ran = match reasoned(&command.edit) {
            Some(first) => self.reason_reads.holding(first, run),
            None => run(),
        };
        let messages = ran.and_then(|messages| {
            // The C is another one now, and can number its variables otherwise.
            for (function, _) in &others {
                self.write_followed(function)?;
            }
            Ok(messages)
        });
        let messages = match messages {
            Ok(messages) => messages,
            Err(refused) => {
                self.restore(before)?;
                return Err(refused);
            }
        };
        let after = self.edits_of(&library)?;
        let message = messages.join(" · ");
        self.history.edited(before, after, message.clone());
        self.applied(message)
    }
}

/// The functions `edit` changes an entry of, on the session's own platform: not one whose C only
/// shows what is edited. Each with whether it changes nothing but saved reasons of it.
fn edited(edit: &Edit) -> BTreeMap<FunctionId, bool> {
    let one = |function: &FunctionId| BTreeMap::from([(function.clone(), false)]);
    match edit {
        Edit::Batch { edits } => {
            let mut all = BTreeMap::new();
            for (function, only_reasons) in edits.iter().flat_map(edited) {
                *all.entry(function).or_insert(true) &= only_reasons;
            }
            all
        }
        Edit::ReadingOpen { function, .. } => BTreeMap::from([(function.clone(), true)]),
        Edit::Local(local) => one(&local.local.function),
        Edit::Value { function, .. }
        | Edit::SplitLocal { function, .. }
        | Edit::MergeRanges { function, .. }
        | Edit::ErrorName { function, .. } => one(function),
        Edit::Label {
            function, address, ..
        } => one(&FunctionId {
            function: format!("fn_{address:x}"),
            ..function.clone()
        }),
        other => other.function().map(one).unwrap_or_default(),
    }
}

/// The function the first reason of `edit` is of.
fn reasoned(edit: &Edit) -> Option<&FunctionId> {
    match edit {
        Edit::Batch { edits } => edits.iter().find_map(reasoned),
        Edit::ReadingOpen { function, .. } => Some(function),
        _ => None,
    }
}

/// ATL-66.7 (decision-20): an entry taken from the other platform in one step.
impl App {
    /// ATL-66.8: the platform `other` a comparison of `library` is with: its firmware, its
    /// measurement of the library and its names file, read once ([`Held::measured_on`],
    /// [`Held::names_on`]); refused at field `other` for the session's own platform, a platform
    /// the project does not hold and one the library is not measured on.
    #[allow(clippy::type_complexity)]
    pub(crate) fn other_platform(
        &self,
        library: &str,
        other: &str,
    ) -> Result<
        (
            Option<String>,
            std::sync::Arc<Value>,
            Option<std::sync::Arc<serde_json::Map<String, Value>>>,
        ),
        Refusal,
    > {
        let firmware = self.held_other(other)?;
        let mut h = self.held.borrow_mut();
        let Some(measured) = h.measured_on(other, library) else {
            let said = format!("{library} is not measured on {other}: Measure it there in Project");
            return Err(Refusal::Refused {
                field: Some("other".into()),
                why: h.unmeasured_said(said, other, library),
            });
        };
        let names = h.names_on(other, library);
        Ok((firmware, measured, names))
    }

    /// The firmware the project holds the other platform `other` at; refused at field `other` for
    /// the session's own platform and one the project does not hold.
    pub(crate) fn held_other(&self, other: &str) -> Result<Option<String>, Refusal> {
        let at_other = |why: String| Refusal::Refused {
            field: Some("other".into()),
            why,
        };
        if other == self.held.borrow().inputs.platform() {
            return Err(at_other(format!(
                "the session is on {other}: a library is compared with another platform"
            )));
        }
        crate::commands::project::held_platforms(&self.root_path())
            .into_iter()
            .find(|(p, _)| p == other)
            .map(|(_, firmware)| firmware)
            .ok_or_else(|| at_other(format!("the project holds no {other}")))
    }

    /// What the platform `from` offers to take for `function` ([`crate::take::offer`]): its
    /// entry there, as its file is on disk, where the function is measured there and the entry
    /// holds more than its name; `None` otherwise.
    pub(crate) fn offer_of(
        &self,
        function: &FunctionId,
        from: &str,
        check: TakeCheck,
    ) -> Result<Option<crate::take::Offer>, Refusal> {
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let (here_entry, here_structures) = self.on(lib, |wb| {
            let s = &wb.session;
            let entry = s
                .function_entry(nid)
                .and_then(|i| s.names().get("functions")?.get(i).cloned());
            let structures = s
                .names()
                .get("structures")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            Ok((entry, structures))
        })?;
        // ATL-73: what the session holds of that platform's file, a take sent there unsaved.
        let there = self.names_there(lib, from);
        let Some(measured) = self.held.borrow_mut().measured_on(from, lib) else {
            return Ok(None);
        };
        if !measured["functions"][nid].is_object() {
            return Ok(None);
        }
        let Some(there) = there else {
            return Ok(None);
        };
        let Some(mut offer) = crate::take::offer(
            nid,
            from,
            &there,
            &measured,
            here_entry.as_ref(),
            &here_structures,
        ) else {
            return Ok(None);
        };
        if check.made(offer.there.ready) {
            self.assess_take(function, &mut offer, None)?;
        }
        // ATL-73: what this platform must declare first, by the save's own see_also rule.
        offer.there.needs = self.needs_of(lib, |s| s.see_also_needs(&offer.entry))?;
        Ok(Some(offer))
    }

    /// ATL-73: the functions `needs` says a take waits on, each opened where the session's
    /// platform measures it in `lib`.
    fn needs_of(
        &self,
        lib: &str,
        needs: impl FnOnce(&mut crate::Session) -> Vec<(String, String)>,
    ) -> Result<Vec<atlas_api::Needed>, Refusal> {
        self.on(lib, |wb| {
            let found = needs(&mut wb.session);
            let measured = wb.session.measured();
            Ok(found
                .into_iter()
                .map(|(page, name)| {
                    let nid = atlas_shared::nid(&name);
                    atlas_api::Needed {
                        function: measured["functions"][&nid]
                            .is_object()
                            .then(|| FunctionId::base(lib.to_string(), nid)),
                        page,
                        name,
                    }
                })
                .collect())
        })
    }

    /// ATL-73: a take refused while it waits on `needs`, naming each: "Not taken: its see also
    /// names f(3), which PS5 does not declare yet. Take f there first."
    fn waits_on(needs: &[atlas_api::Needed], on: &str, first: &str) -> Option<Refusal> {
        if needs.is_empty() {
            return None;
        }
        let pages: Vec<&str> = needs.iter().map(|n| n.page.as_str()).collect();
        let names: Vec<&str> = needs.iter().map(|n| n.name.as_str()).collect();
        Some(Refusal::Refused {
            field: Some("needs".into()),
            why: format!(
                "Not taken: its see also names {}, which {} does not declare yet. Take {} {first}.",
                pages.join(", "),
                on.to_uppercase(),
                names.join(", ")
            ),
        })
    }

    /// The request [`Edit::Take`] is: refused for a platform the project does not hold or the
    /// session is on, and where there is nothing to take.
    pub(crate) fn take_requests(
        &self,
        function: &FunctionId,
        from: &str,
    ) -> Result<Vec<Req>, Refusal> {
        let at_from = |why: String| Refusal::Refused {
            field: Some("from".into()),
            why,
        };
        let current = self.held.borrow().inputs.platform().to_string();
        if from == current {
            return Err(at_from(format!(
                "the session is on {from}: an entry is taken from another platform"
            )));
        }
        let held = crate::commands::project::held_platforms(&self.root_path());
        if !held.iter().any(|(p, _)| p == from) {
            return Err(at_from(format!("the project holds no {from}")));
        }
        let offer = self.offer_of(function, from, TakeCheck::Always)?;
        let offer = offer.ok_or_else(|| {
            at_from(format!(
                "{from} has no entry of {} to take: an entry is offered where the function is \
                 measured there and its entry there holds more than its name",
                function.function
            ))
        })?;
        if offer.there.here == atlas_api::HereHolds::Taken {
            return Err(at_from(format!(
                "{current}'s entry holds {from}'s already: there is nothing to take"
            )));
        }
        if let Some(r) = Self::waits_on(&offer.there.needs, &current, "here first") {
            return Err(r);
        }
        Ok(vec![Req::Take {
            lib: function.library.clone(),
            nid: function.function.clone(),
            from: from.to_string(),
            offer: Box::new(offer),
        }])
    }

    /// The take made on the session ([`crate::Session::take_entry`]); a refusal names the
    /// measurement of this platform that refuses it.
    pub(crate) fn take(
        &self,
        lib: &str,
        nid: &str,
        from: &str,
        offer: &crate::take::Offer,
    ) -> Result<String, Refusal> {
        let mut offer = offer.clone();
        self.assess_take(&FunctionId::base(lib, nid), &mut offer, None)?;
        let platform = self.held.borrow().inputs.platform().to_string();
        let here = match &self.firmware {
            Some(fw) => format!("{platform} {fw}"),
            None => platform.clone(),
        };
        self.on_function(lib, nid, |wb| {
            // Check's own sentence names the measurement it holds the entry to.
            wb.session.take_entry(nid, &offer).map_err(|r| {
                refused(format!(
                    "{from}'s entry is not taken: {here}'s measurement refuses it: {}",
                    r.0
                ))
            })?;
            Ok(format!(
                "{}'s entry taken: {}, with its portable sources (from: {from}). {}",
                from.to_uppercase(),
                holds_said(&offer.there.holds),
                atlas_api::words::take_reading(
                    &offer.there.reading,
                    &from.to_uppercase(),
                    &platform.to_uppercase()
                )
            ))
        })
    }
}

/// What a take carries, said: `the return type, 1 parameter`.
fn holds_said(h: &atlas_api::EntryHolds) -> String {
    let mut parts = Vec::new();
    if h.returns {
        parts.push("the return type".to_string());
    }
    match h.params {
        0 => {}
        1 => parts.push("1 parameter".into()),
        n => parts.push(format!("{n} parameters")),
    }
    if h.arity {
        parts.push("the arity chosen".into());
    }
    if h.documentation {
        parts.push("the documentation".into());
    }
    match h.structures {
        0 => {}
        1 => parts.push("1 structure".into()),
        n => parts.push(format!("{n} structures")),
    }
    parts.join(", ")
}

/// atl-107.68: when an offer is tried on the platform it writes to ([`App::assess_take`]). Trying
/// it reads the function's C there, too long to wait for after every edit of an entry still being
/// written.
#[derive(Clone, Copy)]
pub(crate) enum TakeCheck {
    /// What a view shows: once the entry it starts from is marked ready. Until then the offer says
    /// its reading is not checked ([`atlas_api::TakeReading::NotChecked`]).
    OnceReady,
    /// What a take writes.
    Always,
}

impl TakeCheck {
    fn made(self, ready: bool) -> bool {
        match self {
            TakeCheck::OnceReady => ready,
            TakeCheck::Always => true,
        }
    }
}

/// ATL-73 (decision-20, a take sent from this side): this platform's entry taken into another
/// platform's names without switching, by the take's own path: [`crate::take::offer`] with this
/// platform as the source, and [`crate::Session::take_entry`] over that platform's file and
/// measurement ([`crate::Session::on_across`]).
impl App {
    /// One assessment for offers and application, including requests resolved before an
    /// earlier edit in a batch changed the destination. Read only the state the take writes.
    fn assess_take(
        &self,
        function: &FunctionId,
        offer: &mut crate::take::Offer,
        to: Option<&str>,
    ) -> Result<(), Refusal> {
        self.takes_tried.set(self.takes_tried.get() + 1);
        let paths = to.map(|to| self.across_paths(&function.library, to));
        let (reading, complete) = self.on_code(&function.library, |wb| {
            if let (Some(to), Some((names, measured))) = (to, paths) {
                wb.session
                    .open_across(to, names, &measured)
                    .map_err(refused)?;
            }
            wb.take_reading(function, offer, to)
        })?;
        offer.there.reading = reading;
        if to.is_some() {
            offer.there.ready &= complete;
            offer.entry.remove("ready");
            if offer.there.ready {
                offer.entry.insert("ready".into(), Value::Bool(true));
            }
        }
        Ok(())
    }

    /// The other platform `to`'s names of `lib`: the session's, unsaved edits included, where it
    /// opened that file, else as it is on disk.
    fn names_there(&self, lib: &str, to: &str) -> Option<crate::api::NamesDoc> {
        let held = self.on(lib, |wb| Ok(wb.session.across_names(to).cloned()));
        match held {
            Ok(Some(doc)) => Some(std::sync::Arc::new(doc)),
            _ => self.held.borrow_mut().names_on(to, lib),
        }
    }

    /// What taking this platform's entry of `function` into `to`'s names writes, where it is
    /// offered: `to` holds nothing of its own of it (nothing past its name, or this entry taken
    /// there before and changed here since), and `same`, every fact `to` measures the same, makes
    /// it ready there where it is ready here.
    pub(crate) fn send_of(
        &self,
        function: &FunctionId,
        to: &str,
        same: bool,
        check: TakeCheck,
    ) -> Result<Option<crate::take::Offer>, Refusal> {
        let (lib, nid) = (function.library.as_str(), function.function.as_str());
        let current = self.held.borrow().inputs.platform().to_string();
        let there = self.names_there(lib, to);
        let entry = there
            .as_deref()
            .and_then(|d| crate::entry_of(d, nid).cloned());
        let structures = there
            .as_deref()
            .and_then(|d| d.get("structures"))
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        // Over the session's names and measurement as they are, never a copy of them (ATL-99: a
        // copy of libkernel's measurement on every function's sides).
        let offer = self.on(lib, |wb| {
            Ok(crate::take::offer(
                nid,
                &current,
                wb.session.names(),
                wb.session.measured(),
                entry.as_ref(),
                &structures,
            ))
        })?;
        let Some(mut offer) = offer else {
            return Ok(None);
        };
        if !matches!(
            offer.there.here,
            atlas_api::HereHolds::Nothing | atlas_api::HereHolds::Changed
        ) {
            return Ok(None);
        }
        let checked = check.made(offer.there.ready);
        offer.there.ready &= same;
        if checked {
            self.assess_take(function, &mut offer, Some(to))?;
        }
        // ATL-73: what `to` must declare first, by the save's own see_also rule over its file.
        let (names_path, measured_dir) = self.across_paths(lib, to);
        let entry = offer.entry.clone();
        offer.there.needs = self.needs_of(lib, |s| {
            // An entry that lists no page waits on none: `to`'s file and measurement are not
            // opened for it (ATL-99: libkernel's opened on the sides of its first edit).
            if entry.get("see_also").and_then(Value::as_array).is_none()
                || s.open_across(to, names_path, &measured_dir).is_err()
            {
                return Vec::new();
            }
            s.on_across(to, |s| s.see_also_needs(&entry))
                .unwrap_or_default()
        })?;
        Ok(Some(offer))
    }

    /// `to`'s names file of `lib` and its measured directory, in the project.
    pub(super) fn across_paths(&self, lib: &str, to: &str) -> (PathBuf, PathBuf) {
        let held = self.held.borrow();
        let root = &held.inputs.root;
        (
            crate::launch::under(
                root,
                crate::launch::of_platform("names", to, &format!("{lib}.yaml")),
            ),
            crate::launch::under(root, crate::launch::of_platform("measured", to, "")),
        )
    }

    /// The request [`Edit::TakeThere`] is: refused for the session's own platform, one the
    /// project does not hold, where a fact differs there or it is not measured there, and where
    /// there is nothing to take.
    pub(crate) fn take_there_requests(
        &self,
        function: &FunctionId,
        to: &str,
    ) -> Result<Vec<Req>, Refusal> {
        let at_to = |why: String| Refusal::Refused {
            field: Some("to".into()),
            why,
        };
        let current = self.held.borrow().inputs.platform().to_string();
        if to == current {
            return Err(at_to(format!(
                "the session is on {to}: an entry is taken to another platform"
            )));
        }
        let sides = self.other_sides(self.history.revision(), function)?;
        let Some(side) = sides.into_iter().find(|s| s.platform == to) else {
            return Err(at_to(format!("the project holds no {to}")));
        };
        if side.is != atlas_api::OtherIs::Same {
            return Err(at_to(format!(
                "{to} does not measure every fact of {} the same: its entry is taken there from \
                 {to}'s own side",
                function.function
            )));
        }
        let offer = self.send_of(function, to, true, TakeCheck::Always)?;
        let offer = offer.ok_or_else(|| {
            at_to(format!(
                "nothing to take to {to}: this entry holds nothing past its name, or {to} holds \
                 an entry of its own or this one already"
            ))
        })?;
        if let Some(r) = Self::waits_on(&offer.there.needs, to, "there first") {
            return Err(r);
        }
        Ok(vec![Req::TakeThere {
            lib: function.library.clone(),
            nid: function.function.clone(),
            to: to.to_string(),
            offer: Box::new(offer),
        }])
    }

    /// The take sent: `to`'s names file of `lib` opened beside the session, the entry taken
    /// there held to `to`'s measurement; a refusal names it.
    pub(crate) fn take_there(
        &self,
        lib: &str,
        nid: &str,
        to: &str,
        offer: &crate::take::Offer,
    ) -> Result<String, Refusal> {
        let mut offer = offer.clone();
        self.assess_take(&FunctionId::base(lib, nid), &mut offer, Some(to))?;
        let (names, measured_dir) = self.across_paths(lib, to);
        let current = self.held.borrow().inputs.platform().to_string();
        self.on_function(lib, nid, |wb| {
            wb.session
                .open_across(to, names, &measured_dir)
                .map_err(refused)?;
            wb.session
                .on_across(to, |s| s.take_entry(nid, &offer))
                .map_err(refused)?
                .map_err(|r| {
                    refused(format!(
                        "{current}'s entry is not taken to {to}: {to}'s measurement refuses it: {}",
                        r.0
                    ))
                })?;
            let ready = if offer.there.ready {
                ", ready there"
            } else {
                ""
            };
            Ok(format!(
                "This entry taken to {}: {}, with its portable sources (from: {current}){ready}. {}",
                to.to_uppercase(),
                holds_said(&offer.there.holds),
                atlas_api::words::take_reading(
                    &offer.there.reading,
                    &current.to_uppercase(),
                    &to.to_uppercase()
                )
            ))
        })
    }
}

impl App {
    /// `q.library`'s list (ATL-55.6), its rows narrowed to `members` where they are given: a
    /// set's in that library, the one path a set's list reads each of its libraries by (ATL-74).
    fn library_list(
        &self,
        q: &ListQuery,
        members: Option<&BTreeSet<String>>,
        sets: Vec<String>,
    ) -> Result<FunctionList, Refusal> {
        use crate::marks::View as V;
        use atlas_generate::progress::Group;
        let lib = q.library.as_str();
        let view = match q.view {
            ListView::All => V::All,
            ListView::Sce => V::Sce,
            ListView::Named => V::Named,
            ListView::Unnamed => V::Unnamed,
            ListView::Contradiction => V::Contradiction,
            // ATL-39: the starts the image does not export, apart from the naming queue.
            ListView::Internal => return self.internal_list(q),
        };
        // ATL-66.5: where each NID is exported, among the platforms the project holds, where the
        // list is narrowed by it.
        let on = self.platforms_of(lib, q.on.is_some());
        let (marks, shown, identities, unavailable_images) = self.on(lib, |wb| {
            let marks = wb.marks();
            let lefts = wb.lefts();
            // ATL-55.6: what the check says each function conflicts with, its first fault.
            let mut conflicts: std::collections::BTreeMap<String, atlas_api::ListConflict> =
                Default::default();
            for f in &marks.faults {
                if let Some(crate::marks::Place::Function { nid, .. }) =
                    crate::marks::place(&wb.session, &f.at)
                {
                    conflicts
                        .entry(nid)
                        .or_insert_with(|| atlas_api::ListConflict {
                            code: f.code.into(),
                            precise: f.message.clone(),
                            arguments: f.arguments.as_ref().map(|a| atlas_api::ArgumentConflict {
                                class: match a.class {
                                    "integer" => atlas_api::ArgumentClass::Integer,
                                    "float" => atlas_api::ArgumentClass::Float,
                                    _ => atlas_api::ArgumentClass::Stack,
                                },
                                entered: a.entered,
                                measured: a.measured,
                                bound: if a.minimum {
                                    atlas_api::ArgumentBound::Minimum
                                } else {
                                    atlas_api::ArgumentBound::Maximum
                                },
                            }),
                        });
                }
            }
            let measured = wb.session.shown_measured().map_err(unread)?;
            let admitted = marks.rows.iter().enumerate().filter(|(_, r)| {
                measured["functions"].get(&r.nid).is_some()
                    && view.admits(r)
                    && (q.search.is_empty()
                            || r.matches(&q.search)
                            || super::demangle::matches(r.shown(), &q.search)
                            // decision-20: a row reads its NID until its name is taken (board
                            // Unnamed), and is found by the name a list proposes for it.
                            || wb.session.proposed_name(&r.nid).is_some_and(|p| {
                                p.name.to_lowercase().contains(&q.search.to_lowercase())
                            }))
                    && members.as_ref().is_none_or(|m| m.contains(&r.nid))
                    && q.on.as_ref().is_none_or(|o| on.admits(o, &r.nid))
            });
            let order = crate::workbench::grouped(admitted.map(|(i, _)| i), |i| {
                (marks.rows[i].group, marks.rows[i].permille)
            });
            // What is left of each row shown, by the one path its steps are made by (ATL-55.6).
            let shown: Vec<(usize, Vec<atlas_api::Left>, Option<atlas_api::ListConflict>)> = order
                .into_iter()
                .map(|i| {
                    let r = &marks.rows[i];
                    let left = lefts.get(&r.nid).map_or(&[][..], Vec::as_slice);
                    (i, function::lefts(left), conflicts.get(&r.nid).cloned())
                })
                .collect();
            let measured = wb.session.shown_measured().map_err(unread)?;
            let identities: BTreeMap<_, _> = marks
                .rows
                .iter()
                .filter_map(|r| {
                    crate::code::recorded_function(measured, &r.nid).map(|id| (r.nid.clone(), id))
                })
                .collect();
            let unavailable = wb
                .code
                .as_ref()
                .map(|code| code.unavailable_images(&wb.session))
                .transpose()
                .map_err(unread)?
                .unwrap_or_default();
            Ok((marks.clone(), shown, identities, unavailable))
        })?;
        let groups = Group::ALL
            .into_iter()
            .map(|group| {
                let id = function::group_id(group);
                ListGroup {
                    label: id.replace('_', " "),
                    group: id.into(),
                    rows: shown
                        .iter()
                        .filter(|(i, _, _)| marks.rows[*i].group == group)
                        .map(|(i, left, conflict)| {
                            let r = &marks.rows[*i];
                            ListRow {
                                description: None,
                                function: identities[&r.nid].clone(),
                                demangled: super::demangle::name(r.shown()),
                                name: r.shown().to_string(),
                                named: r.name.is_some(),
                                listed: r.listed(),
                                tag: r.tag.clone(),
                                permille: r.permille,
                                contradiction: r.contradiction,
                                callers: None,
                                left: left.clone(),
                                conflict: conflict.clone(),
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        Ok(FunctionList {
            library: q.library.clone(),
            progress: marks.progress_line(),
            tally: function::tally(&marks.progress),
            sets,
            groups,
            libraries: Vec::new(),
            unmeasured: Vec::new(),
            unavailable_images,
        })
    }

    /// Set `set`'s list (ATL-74): the set's members on the session's platform, read again, listed
    /// by [`Self::members_list`].
    fn set_list(
        &self,
        q: &ListQuery,
        set: &str,
        sets: Vec<String>,
    ) -> Result<FunctionList, Refusal> {
        let on = self.held.borrow_mut().set_members(set).map_err(missing)?;
        self.members_list(q, &on, sets)
    }

    /// A set's list of its members `on` the session's platform (ATL-74), the one path the queue
    /// and the project's count of a set read (ATL-77): its members in every library that measures
    /// one, each library's read by [`Self::library_list`], their groups joined in the list's
    /// order, a group's rows ordered as one library's are, the libraries in name order between
    /// equals; each library's tally of what it lists beside it, and the members no library
    /// measures.
    fn members_list(
        &self,
        q: &ListQuery,
        on: &crate::launch::SetOn,
        sets: Vec<String>,
    ) -> Result<FunctionList, Refusal> {
        use atlas_generate::progress::Group;
        let mut by_library: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (library, nid) in &on.members {
            by_library
                .entry(library.clone())
                .or_default()
                .insert(nid.clone());
        }
        if q.view == ListView::Internal {
            // A set's members are exports: the view of what the image does not export lists none
            // of them (ATL-39), whichever library it is asked of.
            return Ok(FunctionList {
                library: String::new(),
                progress: String::new(),
                tally: function::tally_of(&[]),
                sets,
                groups: ["named", "unnamed"]
                    .into_iter()
                    .map(|id| ListGroup {
                        group: id.into(),
                        label: format!("internal, {}", id.replace('_', " ")),
                        rows: Vec::new(),
                    })
                    .collect(),
                libraries: Vec::new(),
                unmeasured: on.unmeasured.clone(),
                unavailable_images: Vec::new(),
            });
        }
        let mut groups: Vec<ListGroup> = Group::ALL
            .into_iter()
            .map(|g| {
                let id = function::group_id(g);
                ListGroup {
                    label: id.replace('_', " "),
                    group: id.into(),
                    rows: Vec::new(),
                }
            })
            .collect();
        let mut libraries = Vec::new();
        let mut unavailable_images = Vec::new();
        for (library, nids) in &by_library {
            let one = ListQuery {
                library: library.clone(),
                set: None,
                ..q.clone()
            };
            let listed = match self.library_list(&one, Some(nids), Vec::new()) {
                Ok(listed) => listed,
                Err(why) => {
                    // Set members can be measured only at another firmware. Keep the
                    // readable libraries and report the unavailable context explicitly.
                    let project = self.project(self.revision())?;
                    unavailable_images.push(atlas_api::UnavailableImage {
                        library: library.clone(),
                        platform: project.platform,
                        firmware: project.firmware.unwrap_or_default(),
                        image: String::new(),
                        reason: why.to_string(),
                    });
                    continue;
                }
            };
            unavailable_images.extend(listed.unavailable_images);
            libraries.push((library.clone(), function::tally_of(&listed.groups)));
            for g in listed.groups {
                if let Some(h) = groups.iter_mut().find(|h| h.group == g.group) {
                    h.rows.extend(g.rows);
                }
            }
        }
        // Each group's rows as one library's are ordered (in progress, the nearest to done first).
        for (g, group) in groups.iter_mut().zip(Group::ALL) {
            let order = crate::workbench::grouped(0..g.rows.len(), |i| (group, g.rows[i].permille));
            let mut rows: Vec<Option<ListRow>> = g.rows.drain(..).map(Some).collect();
            g.rows = order.into_iter().filter_map(|i| rows[i].take()).collect();
        }
        Ok(FunctionList {
            library: String::new(),
            progress: String::new(),
            tally: function::tally_of(&groups),
            sets,
            groups,
            libraries,
            unmeasured: on.unmeasured.clone(),
            unavailable_images,
        })
    }
}
