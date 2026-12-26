// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One queue for MCP and the describe harness. Review decisions are read on the source App.
use super::*;
use atlas_api::{
    FunctionReturn, NextFunction, NextFunctionItem, NextFunctionSelection, ReviewFunctionId,
};

impl App {
    pub(crate) fn next_function_of(&self, libraries: &[String]) -> Result<NextFunction, Refusal> {
        self.with_returned(|returned| self.next_function_returned(libraries, returned))
    }

    /// The queue over the functions returned now, with the pull requests that could not be read.
    fn with_returned(
        &self,
        queue: impl FnOnce(Vec<crate::review::Returned>) -> Result<NextFunction, Refusal>,
    ) -> Result<NextFunction, Refusal> {
        let returned = crate::review::returned(self).map_err(refused)?;
        let mut next = queue(returned.functions)?;
        next.unread_pull_requests = returned.unread;
        Ok(next)
    }

    fn next_function_returned(
        &self,
        libraries: &[String],
        returned: Vec<crate::review::Returned>,
    ) -> Result<NextFunction, Refusal> {
        self.next_function_run(libraries, returned, &[], None)
    }

    pub(crate) fn next_function_after_of(
        &self,
        libraries: &[String],
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        self.with_returned(|returned| self.next_function_run(libraries, returned, attempted, None))
    }

    pub(crate) fn next_function_selection(
        &self,
        selection: &NextFunctionSelection,
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        let targets = match selection {
            NextFunctionSelection::Libraries(libraries) => {
                return self.next_function_after_of(libraries, attempted);
            }
            NextFunctionSelection::Functions(functions) => {
                if functions.is_empty() {
                    return Err(refused("next_function needs at least one function"));
                }
                for (index, function) in functions.iter().enumerate() {
                    self.on(&function.library, |wb| {
                        wb.shown_function(function).map_err(missing)?;
                        Ok(())
                    })
                    .map_err(|why| {
                        refused(format!(
                            "functions[{}] {}:{}{}: {why}",
                            index + 1,
                            function.library,
                            function.function,
                            function
                                .image
                                .as_ref()
                                .map(|i| format!(" in image {i}"))
                                .unwrap_or_default(),
                        ))
                    })?;
                }
                functions.clone()
            }
            NextFunctionSelection::Set(name) => {
                let name = name.strip_prefix("sets/").unwrap_or(name);
                let name = name.strip_suffix(".list").unwrap_or(name);
                if name.is_empty() || name.contains(['/', '\\']) || name == ".." {
                    return Err(refused("invalid set name"));
                }
                let resolved = {
                    let mut held = self.held.borrow_mut();
                    let exports = held
                        .exports_on(atlas_format::conventions::DEFAULT_PLATFORM)
                        .map_err(refused)?;
                    crate::launch::resolved(&held.path("sets"), name, &exports).map_err(refused)?
                };
                let members = self.held.borrow_mut().set_members(name).map_err(refused)?;
                let mut targets = Vec::new();
                for entry in resolved {
                    let mut matching = Vec::new();
                    for (library, nid) in &members.members {
                        if *nid != entry.nid
                            || entry.entry.library.as_ref().is_some_and(|l| l != library)
                        {
                            continue;
                        }
                        if let Ok(Some(id)) = self.on(library, |wb| {
                            let measured = wb.session.shown_measured().map_err(unread)?;
                            Ok(crate::code::recorded_function(measured, nid))
                        }) {
                            matching.push(id);
                        }
                    }
                    if matching.is_empty() {
                        // Retain a diagnostic identity even when this platform exports nothing
                        // for the entry. No other platform's binary becomes session work.
                        let library = entry
                            .entry
                            .library
                            .as_ref()
                            .or(entry.measured.first())
                            .or(entry.known.first())
                            .cloned()
                            .unwrap_or_default();
                        targets.push(FunctionId::base(library, entry.nid));
                    } else {
                        targets.extend(matching);
                    }
                }
                targets
            }
        };
        let project = self.project(self.revision())?;
        let mut libraries: std::collections::BTreeSet<_> =
            project.libraries.into_iter().map(|l| l.library).collect();
        // Metadata identifies project libraries even when only another platform measures
        // them. Discovery opens their graphs only when a root's calls reach them in its context.
        let root = self.root_path();
        let sets = self.held.borrow().path("sets");
        for platform in atlas_shared::platforms::PLATFORMS {
            if *platform != project.platform {
                libraries.extend(
                    crate::launch::choices_on(&root, &sets, platform)
                        .libraries
                        .into_iter()
                        .map(|l| l.library),
                );
            }
        }
        let libraries: Vec<_> = libraries.into_iter().collect();
        self.with_returned(|returned| {
            self.next_function_run(&libraries, returned, attempted, Some(&targets))
        })
    }

    fn next_function_run(
        &self,
        libraries: &[String],
        returned: Vec<crate::review::Returned>,
        attempted: &[ReviewFunctionId],
        targets: Option<&[FunctionId]>,
    ) -> Result<NextFunction, Refusal> {
        if libraries.is_empty() && targets.is_none() {
            return Err(refused("next_function needs at least one library"));
        }
        let project_libraries = libraries;
        let (selected_images, needed) = if let Some(targets) = targets {
            let project = self.project(self.revision())?;
            load_target_graphs(
                libraries,
                targets,
                &project.platform,
                project.firmware.as_deref().unwrap_or_default(),
                |library, additional| {
                    self.on(library, |wb| {
                        let mut graphs = library_graphs_for(library, wb, additional)?;
                        retain_target_starts(wb, &mut graphs, additional);
                        Ok(graphs)
                    })
                },
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let scoped_libraries: Vec<_> = selected_images
            .iter()
            .map(|(library, _, _, _)| library.clone())
            .collect();
        let libraries: std::collections::BTreeSet<_> = if targets.is_some() {
            scoped_libraries.iter().collect()
        } else {
            libraries.iter().collect()
        };
        let mut returns = BTreeMap::<ReviewFunctionId, Vec<FunctionReturn>>::new();
        for (pr, id, comment) in returned {
            if project_libraries.contains(&id.function.library) {
                returns
                    .entry(id)
                    .or_default()
                    .push(FunctionReturn { pr, comment });
            }
        }
        let selected_contexts: std::collections::BTreeSet<_> = selected_images
            .iter()
            .map(|(library, platform, firmware, _)| {
                (library.clone(), platform.clone(), firmware.clone())
            })
            .collect();
        let mut images = selected_images;
        let mut contexts = BTreeMap::new();
        let mut returned_roots = BTreeMap::new();
        // Open every returned image at its recorded platform and firmware. This neither switches
        // the viewer nor borrows the viewer's measurement to validate an identity.
        let exact: std::collections::BTreeSet<_> = returns
            .keys()
            .map(|id| (id.platform.clone(), id.firmware.clone()))
            .collect();
        for (platform, firmware) in exact {
            let mut scoped_images = Vec::new();
            for library in &libraries {
                let inputs = crate::launch::Inputs {
                    platform: Some(platform.clone()),
                    firmware: None,
                    ..self.held.borrow().inputs.clone()
                };
                let measured = crate::launch::under(
                    &inputs.root,
                    crate::launch::of_platform("measured", &platform, library),
                );
                if !atlas_format::layout::is_measured(&measured) {
                    continue;
                }
                let mut wb = crate::launch::open_library(library, &inputs).map_err(refused)?;
                if wb.session.measured_at(&firmware).is_none() {
                    continue;
                }
                let mut selection = wb.session.selection().clone();
                selection.firmware = firmware.clone();
                wb.session.select(selection).map_err(refused)?;
                // Include unreturned libraries at this version too: an import cycle must not
                // lose a requested member merely because only its caller was returned.
                let additional: Vec<_> = returns
                    .keys()
                    .filter(|id| {
                        id.function.library == **library
                            && id.platform == platform
                            && id.firmware == firmware
                    })
                    .map(|id| id.function.clone())
                    .collect();
                let target_functions: Vec<_> = targets
                    .into_iter()
                    .flatten()
                    .filter(|id| id.library == **library)
                    .cloned()
                    .collect();
                let scan_functions: Vec<_> = additional
                    .iter()
                    .chain(&target_functions)
                    .cloned()
                    .collect();
                let mut graphs = library_graphs_for(library, &wb, &scan_functions)?;
                retain_target_starts(&mut wb, &mut graphs, &target_functions);
                retain_returned_starts(&mut wb, &mut graphs, &additional);
                scoped_images.extend(graphs);
                contexts.insert(
                    (library.to_string(), platform.clone(), firmware.clone()),
                    wb,
                );
            }
            if let Some(targets) = targets {
                let selected = selected_contexts
                    .iter()
                    .any(|(_, p, f)| p == &platform && f == &firmware);
                if selected {
                    images.extend(scoped_images);
                    continue;
                }
                // Preserve return admission in the target scope before letting a return
                // introduce libraries unique to its own platform and firmware.
                let scoped = queue_groups_selected(scoped_images.clone(), Some(targets));
                let included: std::collections::BTreeSet<_> =
                    scoped.iter().flatten().map(|f| f.id.clone()).collect();
                let unavailable =
                    take_not_answerable(&scoped_images, &scoped, &mut BTreeMap::new());
                let roots: Vec<_> = returns
                    .keys()
                    .filter(|id| {
                        id.platform == platform
                            && id.firmware == firmware
                            && (included.contains(*id)
                                || targets.contains(&id.function)
                                || unavailable.iter().any(|f| {
                                    &f.id == *id
                                        && (needed.contains(&id.function)
                                            || included.iter().any(|i| i.function == id.function))
                                }))
                    })
                    .map(|id| id.function.clone())
                    .collect();
                let (graphs, _) = load_target_graphs(
                    project_libraries,
                    &roots,
                    &platform,
                    &firmware,
                    |library, additional| {
                        let key = (library.to_string(), platform.clone(), firmware.clone());
                        let wb = match contexts.entry(key) {
                            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                            std::collections::btree_map::Entry::Vacant(entry) => {
                                let inputs = crate::launch::Inputs {
                                    platform: Some(platform.clone()),
                                    firmware: Some(firmware.clone()),
                                    ..self.held.borrow().inputs.clone()
                                };
                                entry.insert(
                                    crate::launch::open_library(library, &inputs)
                                        .map_err(refused)?,
                                )
                            }
                        };
                        let returned_functions: Vec<_> = returns
                            .keys()
                            .filter(|id| {
                                id.function.library == library
                                    && id.platform == platform
                                    && id.firmware == firmware
                            })
                            .map(|id| id.function.clone())
                            .collect();
                        let scan_functions: Vec<_> = additional
                            .iter()
                            .chain(&returned_functions)
                            .cloned()
                            .collect();
                        let mut graphs = library_graphs_for(library, wb, &scan_functions)?;
                        retain_target_starts(wb, &mut graphs, additional);
                        retain_returned_starts(wb, &mut graphs, &returned_functions);
                        Ok(graphs)
                    },
                );
                images.extend(graphs);
                returned_roots.insert((platform, firmware), roots);
            } else {
                images.extend(scoped_images);
            }
        }
        // Validate every requested library, including misspellings beside valid returns. A
        // library absent on the viewer's platform can still have work on a returned image.
        for library in libraries {
            if targets.is_some() {
                continue;
            }
            match self.on(library, |wb| library_graphs(library, wb)) {
                Ok(graphs) => images.extend(graphs),
                Err(_) if images.iter().any(|(name, _, _, _)| name == library) => {}
                Err(why) => return Err(why),
            }
        }
        let mut unavailable_images: Vec<_> = images
            .iter()
            .flat_map(|(_, _, _, graph)| graph.unavailable_images.clone())
            .collect();
        unavailable_images.sort();
        unavailable_images.dedup();
        let mut groups = queue_groups_rooted(images.clone(), targets, &returned_roots);
        // Unavailable callees have no answerable vertex. Attach their returns before
        // filtering unrelated work, then retain only reached unavailable items below.
        let mut not_answerable = take_not_answerable(&images, &groups, &mut returns);
        if let Some(targets) = targets {
            let included: std::collections::BTreeSet<_> =
                groups.iter().flatten().map(|f| f.id.clone()).collect();
            returns.retain(|id, _| included.contains(id) || targets.contains(&id.function));
        }
        if let Some(targets) = targets {
            let project = self.project(self.revision())?;
            let on_selected = |id: &ReviewFunctionId| {
                selected_contexts.contains(&(
                    id.function.library.clone(),
                    id.platform.clone(),
                    id.firmware.clone(),
                ))
            };
            for target in targets {
                if groups
                    .iter()
                    .flatten()
                    .any(|f| on_selected(&f.id) && &f.id.function == target)
                    || images.iter().any(|(library, platform, firmware, graph)| {
                        selected_contexts.contains(&(
                            library.clone(),
                            platform.clone(),
                            firmware.clone(),
                        )) && graph
                            .target_identities
                            .values()
                            .flatten()
                            .any(|id| id == target)
                    })
                    || not_answerable
                        .iter()
                        .any(|f| on_selected(&f.id) && &f.id.function == target)
                {
                    continue;
                }
                let id = ReviewFunctionId {
                    platform: project.platform.clone(),
                    firmware: project.firmware.clone().unwrap_or_default(),
                    function: target.clone(),
                };
                not_answerable.push(atlas_api::NextFunctionUnavailable {
                    returned: returns.remove(&id).unwrap_or_default(),
                    id,
                    reason: "target is not exported or has no function in the selected platform/firmware image".into(),
                });
            }
        }
        attach_returns(&mut groups, returns)?;
        if targets.is_some() {
            let included: std::collections::BTreeSet<_> = groups
                .iter()
                .flatten()
                .map(|f| f.id.function.clone())
                .collect();
            let foreign_needed = retain_returned_work(&images, &mut groups, &selected_contexts);
            not_answerable.retain(|f| {
                let in_scope = needed.iter().any(|id| {
                    id.library == f.id.function.library
                        && id.function == f.id.function.function
                        && (id.image.is_none() || id.image == f.id.function.image)
                }) || included.contains(&f.id.function);
                (in_scope
                    && (selected_contexts.contains(&(
                        f.id.function.library.clone(),
                        f.id.platform.clone(),
                        f.id.firmware.clone(),
                    )) || !f.returned.is_empty()))
                    || foreign_needed.iter().any(|id| {
                        id.platform == f.id.platform
                            && id.firmware == f.id.firmware
                            && id.function.library == f.id.function.library
                            && id.function.function == f.id.function.function
                            && (id.function.image.is_none()
                                || id.function.image == f.id.function.image)
                    })
            });
        }
        // Preserve the SCC's priority, then remove work already attempted in this run.
        for group in &mut groups {
            group.retain(|f| !attempted.contains(&f.id));
        }
        groups.retain(|group| !group.is_empty());
        let mut next = next_answerable(groups, |id| {
            let key = (
                id.function.library.clone(),
                id.platform.clone(),
                id.firmware.clone(),
            );
            match self.on(&id.function.library, |wb| {
                let selection = wb.session.selection();
                Ok(selection.platform == id.platform && selection.firmware == id.firmware)
            }) {
                Ok(true) => return self.reading_of(&id.function),
                Ok(false) => {}
                Err(why) => {
                    // A returned library can be absent on the viewer's platform. Its exact
                    // retained context is authoritative; otherwise keep the original failure.
                    if !contexts.contains_key(&key) {
                        return Err(why);
                    }
                }
            }
            let wb = contexts
                .get_mut(&key)
                .ok_or_else(|| refused("the queue function is on another firmware"))?;
            let shown = wb.shown_function(&id.function).map_err(missing)?;
            super::reading::reading(wb, &shown, &id.function)
        });
        // Graph-level failures have no scheduler vertex. Reading failures were counted
        // during scheduling already; retain the existing diagnostics without double counting.
        for item in &not_answerable {
            next.counts.total += 1;
            next.counts.returned += usize::from(!item.returned.is_empty());
        }
        not_answerable.append(&mut next.not_answerable);
        not_answerable.sort_by(|a, b| a.id.cmp(&b.id));
        next.not_answerable = not_answerable;
        next.unavailable_images = unavailable_images;
        for item in &mut next.functions {
            let id = &item.id;
            let key = (
                id.function.library.clone(),
                id.platform.clone(),
                id.firmware.clone(),
            );
            // Match reading's context: the viewer owns current unsaved choices.
            let on_viewer = self.on(&id.function.library, |wb| {
                let selection = wb.session.selection();
                Ok(selection.platform == id.platform && selection.firmware == id.firmware)
            });
            let sites = match on_viewer {
                Ok(true) => self.call_sites(self.revision(), &id.function),
                elsewhere => match contexts.get_mut(&key) {
                    Some(wb) => wb
                        .call_sites(&id.function.function, &id.function)
                        .map_err(refused),
                    None => Err(elsewhere
                        .err()
                        .unwrap_or_else(|| refused("the queue function is on another firmware"))),
                },
            };
            item.callers = atlas_api::CallerSummary::from_sites(sites);
        }
        Ok(next)
    }
}

/// Discover library inputs from reached vertices only. Failed inputs retain the reached
/// identity at this session, while imports outside the project remain unresolved.
fn load_target_graphs(
    libraries: &[String],
    targets: &[FunctionId],
    platform: &str,
    firmware: &str,
    mut load: impl FnMut(&str, &[FunctionId]) -> Result<Vec<LibraryGraph>, Refusal>,
) -> (Vec<LibraryGraph>, Vec<FunctionId>) {
    use std::collections::BTreeSet;
    let mut images = Vec::new();
    let mut loaded = BTreeSet::new();
    let mut failures = BTreeMap::new();
    let mut needed = targets.to_vec();
    loop {
        let pending: BTreeSet<_> = needed
            .iter()
            .map(|id| id.library.clone())
            .filter(|library| !loaded.contains(library))
            .collect();
        if pending.is_empty() {
            break;
        }
        for library in pending {
            loaded.insert(library.clone());
            let additional: Vec<_> = targets
                .iter()
                .filter(|id| id.library == library)
                .cloned()
                .collect();
            match load(&library, &additional) {
                Ok(graphs) => images.extend(graphs),
                Err(why) => {
                    failures.insert(library, why.to_string());
                }
            }
        }
        let queue = queue_graph(&images, Some(libraries));
        let reached: BTreeSet<_> = target_groups(&queue.graph, &queue.selectors, targets)
            .into_iter()
            .flat_map(|(_, _, group)| group)
            .collect();
        for (_, p, f, graph) in &images {
            let reached_at = |at| {
                reached.contains(&queue.indices[&(at, p.clone(), f.clone(), graph.image.clone())])
            };
            // Same-image foreign exports need their owning library as well as import targets.
            let dependencies = graph
                .export_ids
                .iter()
                .filter(|(_, at)| reached_at(**at))
                .map(|((library, nid), _)| (library, nid))
                .chain(
                    graph
                        .imports
                        .iter()
                        .filter(|(at, _, _)| reached_at(*at))
                        .map(|(_, library, nid)| (library, nid)),
                );
            for (library, nid) in dependencies {
                if libraries.contains(library) {
                    let id = FunctionId::base(library, nid);
                    if !needed.contains(&id) {
                        needed.push(id);
                    }
                }
            }
        }
    }
    for (library, why) in failures {
        images.push((
            library.clone(),
            platform.into(),
            firmware.into(),
            crate::xrefs::FunctionGraph {
                unavailable: needed
                    .iter()
                    .filter(|id| id.library == library)
                    .cloned()
                    .map(|id| {
                        (
                            id,
                            format!("target is unavailable at selected platform/firmware: {why}"),
                        )
                    })
                    .collect(),
                ..Default::default()
            },
        ));
    }
    (images, needed)
}

fn library_graphs(library: &str, wb: &Workbench) -> Result<Vec<LibraryGraph>, Refusal> {
    library_graphs_for(library, wb, &[])
}

fn library_graphs_for(
    library: &str,
    wb: &Workbench,
    additional: &[FunctionId],
) -> Result<Vec<LibraryGraph>, Refusal> {
    let code = wb
        .code
        .as_ref()
        .ok_or_else(|| refused("no image was opened for code"))?;
    let graphs = code
        .function_graphs(&wb.session, additional)
        .map_err(refused)?;
    let selection = wb.session.selection();
    Ok(graphs
        .into_iter()
        .map(|graph| {
            (
                library.into(),
                selection.platform.clone(),
                selection.firmware.clone(),
                graph,
            )
        })
        .collect())
}

/// Attach requested identities through the reading resolver, including explicit base images
/// and internals not enumerable without their binary.
fn retain_target_starts(
    wb: &mut Workbench,
    graphs: &mut Vec<LibraryGraph>,
    functions: &[FunctionId],
) {
    retain_starts(wb, graphs, functions, true);
}

/// Returned work keeps its exact identity in the answer, independently of target spellings.
fn retain_returned_starts(
    wb: &mut Workbench,
    graphs: &mut Vec<LibraryGraph>,
    functions: &[FunctionId],
) {
    retain_starts(wb, graphs, functions, false);
}

fn retain_starts(
    wb: &mut Workbench,
    graphs: &mut Vec<LibraryGraph>,
    functions: &[FunctionId],
    target: bool,
) {
    for function in functions {
        let resolved = wb.shown_function(function).and_then(|shown| {
            let key = crate::code::graph_image_key(shown.measured(&wb.session)?);
            let start = wb.shown_address(&shown)?;
            let graph = graphs
                .iter_mut()
                .find(|(_, _, _, g)| g.image == key && g.nodes.contains_key(&start))
                .ok_or("the function has no start in its image call graph")?;
            if target
                && !graph
                    .3
                    .identities
                    .get(&start)
                    .into_iter()
                    .flatten()
                    .any(|id| id.library == function.library)
            {
                // A shared export can be readable in an image other than its recorded owner.
                // Give that reached vertex an answerable identity when it has none of its own.
                graph
                    .3
                    .identities
                    .entry(start)
                    .or_default()
                    .push(function.clone());
            }
            let identities = if target {
                &mut graph.3.target_identities
            } else {
                &mut graph.3.identities
            };
            identities.entry(start).or_default().push(function.clone());
            Ok(())
        });
        if let Err(why) = resolved {
            let selection = wb.session.selection();
            graphs.push((
                function.library.clone(),
                selection.platform.clone(),
                selection.firmware.clone(),
                crate::xrefs::FunctionGraph {
                    unavailable: vec![(
                        function.clone(),
                        if target {
                            format!("target is unavailable at selected platform/firmware: {why}")
                        } else {
                            why
                        },
                    )],
                    ..Default::default()
                },
            ));
        }
    }
}

type LibraryGraph = (String, String, String, crate::xrefs::FunctionGraph);

/// Selected-session targets are ordinary roots. Other contexts contribute only surviving
/// in-scope returns and their dependencies, never independent copies of every target.
fn retain_returned_work(
    images: &[LibraryGraph],
    groups: &mut Vec<Vec<NextFunctionItem>>,
    selected_contexts: &std::collections::BTreeSet<(String, String, String)>,
) -> std::collections::BTreeSet<ReviewFunctionId> {
    use std::collections::BTreeSet;
    let selected = |id: &ReviewFunctionId| {
        selected_contexts.contains(&(
            id.function.library.clone(),
            id.platform.clone(),
            id.firmware.clone(),
        ))
    };
    let roots: BTreeSet<_> = groups
        .iter()
        .flatten()
        .filter(|f| !selected(&f.id) && !f.returned.is_empty())
        .map(|f| &f.id)
        .collect();
    if roots.is_empty() {
        groups.retain(|group| group.iter().any(|f| selected(&f.id)));
        return BTreeSet::new();
    }
    let queue = queue_graph(images, None);
    let mut pending: Vec<_> = queue
        .identities
        .iter()
        .filter(|(_, ids)| ids.iter().any(|id| roots.contains(id)))
        .map(|(&at, _)| at)
        .collect();
    let mut reached = BTreeSet::new();
    while let Some(at) = pending.pop() {
        if reached.insert(at) {
            pending.extend(queue.graph.edges.get(&at).into_iter().flatten().copied());
        }
    }
    let mut needed: BTreeSet<_> = reached
        .iter()
        .flat_map(|at| queue.identities[at].iter().cloned())
        .collect();
    // Missing imported binaries have no vertex. Keep their diagnostics only when a
    // surviving return actually reaches the import at that platform and firmware.
    for (_, platform, firmware, graph) in images {
        for (at, library, nid) in &graph.imports {
            if reached.contains(
                &queue.indices[&(*at, platform.clone(), firmware.clone(), graph.image.clone())],
            ) {
                needed.insert(ReviewFunctionId {
                    platform: platform.clone(),
                    firmware: firmware.clone(),
                    function: FunctionId::base(library, nid),
                });
            }
        }
    }
    groups.retain(|group| {
        group
            .iter()
            .any(|f| selected(&f.id) || needed.contains(&f.id))
    });
    needed
}

/// Remap image addresses to queue-local vertices, sorted by address then full identity. This
/// preserves ties across images and lets imports inside the requested scope join the same SCC.
#[cfg(test)]
fn queue_groups(images: Vec<LibraryGraph>) -> Vec<Vec<NextFunctionItem>> {
    queue_groups_selected(images, None)
}

fn queue_groups_selected(
    images: Vec<LibraryGraph>,
    targets: Option<&[FunctionId]>,
) -> Vec<Vec<NextFunctionItem>> {
    queue_groups_rooted(images, targets, &BTreeMap::new())
}

fn queue_groups_rooted(
    images: Vec<LibraryGraph>,
    targets: Option<&[FunctionId]>,
    returned_roots: &BTreeMap<(String, String), Vec<FunctionId>>,
) -> Vec<Vec<NextFunctionItem>> {
    let QueueGraph {
        graph: combined,
        identities,
        mut selectors,
        ..
    } = queue_graph(&images, None);
    let groups = match targets {
        None => combined.groups(),
        Some(targets) => {
            for ids in selectors.values_mut() {
                ids.retain(|id| {
                    returned_roots
                        .get(&(id.platform.clone(), id.firmware.clone()))
                        .map(Vec::as_slice)
                        .unwrap_or(targets)
                        .contains(&id.function)
                });
            }
            let roots: Vec<_> = targets
                .iter()
                .chain(returned_roots.values().flatten())
                .cloned()
                .collect();
            target_groups(&combined, &selectors, &roots)
        }
    };
    groups
        .into_iter()
        .filter_map(|(_, _, group)| {
            let functions: Vec<_> = group
                .into_iter()
                .flat_map(|at| identities[&at].iter().cloned())
                .map(|id| NextFunctionItem {
                    id,
                    returned: Vec::new(),
                    callers: Default::default(),
                })
                .collect();
            (!functions.is_empty()).then_some(functions)
        })
        .collect()
}

struct QueueGraph {
    graph: crate::xrefs::FunctionGraph,
    identities: BTreeMap<u64, Vec<ReviewFunctionId>>,
    selectors: BTreeMap<u64, Vec<ReviewFunctionId>>,
    indices: BTreeMap<(u64, String, String, String), u64>,
}

fn queue_graph(images: &[LibraryGraph], scope: Option<&[String]>) -> QueueGraph {
    use crate::xrefs::FunctionGraph;
    // A module may export several libraries. All its addresses stay in the graph, while
    // only identities belonging to the requested libraries can appear in the answer. Repeated
    // views of the same image share vertices, including an export shared by two libraries.
    let mut vertices = BTreeMap::<_, Vec<ReviewFunctionId>>::new();
    for (library, platform, firmware, graph) in images {
        for &address in graph.nodes.keys() {
            let ids = vertices
                .entry((
                    address,
                    platform.clone(),
                    firmware.clone(),
                    graph.image.clone(),
                ))
                .or_default();
            for function in graph.identities.get(&address).into_iter().flatten() {
                if function.library == *library {
                    ids.push(ReviewFunctionId {
                        platform: platform.clone(),
                        firmware: firmware.clone(),
                        function: function.clone(),
                    });
                }
            }
        }
    }

    let mut vertices: Vec<_> = vertices.into_iter().collect();
    for (_, ids) in &mut vertices {
        ids.sort();
        ids.dedup();
    }
    vertices.sort_by(|(a, ids_a), (b, ids_b)| (a.0, ids_a, a).cmp(&(b.0, ids_b, b)));
    let mut indices = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut combined = FunctionGraph::default();
    for (i, (key, ids)) in vertices.into_iter().enumerate() {
        let vertex = i as u64;
        indices.insert(key, vertex);
        combined.nodes.insert(vertex, String::new());
        identities.insert(vertex, ids);
    }
    let mut selectors = identities.clone();
    for (library, platform, firmware, graph) in images {
        for (at, functions) in &graph.target_identities {
            let vertex = indices[&(*at, platform.clone(), firmware.clone(), graph.image.clone())];
            selectors.entry(vertex).or_default().extend(
                functions
                    .iter()
                    .filter(|id| id.library == *library)
                    .cloned()
                    .map(|function| ReviewFunctionId {
                        platform: platform.clone(),
                        firmware: firmware.clone(),
                        function,
                    }),
            );
        }
    }
    let mut exports = BTreeMap::new();
    for (_, platform, firmware, graph) in images {
        for ((owner, nid), address) in &graph.export_ids {
            // During discovery, a project library's recorded owner is authoritative even
            // before its graph is loaded. A foreign export must not resolve its imports.
            let requested = scope.is_some_and(|libraries| libraries.contains(owner))
                || images
                    .iter()
                    .any(|(library, p, f, _)| library == owner && p == platform && f == firmware);
            if requested
                && !graph
                    .identities
                    .values()
                    .flatten()
                    .any(|id| id.library == *owner && id.function == *nid)
            {
                continue;
            }
            exports
                .entry((
                    owner.clone(),
                    platform.clone(),
                    firmware.clone(),
                    nid.clone(),
                ))
                .or_insert_with(std::collections::BTreeSet::new)
                .insert(
                    indices[&(
                        *address,
                        platform.clone(),
                        firmware.clone(),
                        graph.image.clone(),
                    )],
                );
        }
    }
    for (_, platform, firmware, graph) in images {
        let index = |at| indices[&(at, platform.clone(), firmware.clone(), graph.image.clone())];
        for &address in &graph.exports {
            combined.exports.insert(index(address));
        }
        for (&from, targets) in &graph.edges {
            for &to in targets {
                combined
                    .edges
                    .entry(index(from))
                    .or_default()
                    .insert(index(to));
            }
        }
        for (from, target_library, nid) in &graph.imports {
            // Resolve imports only within the recorded platform and firmware.
            if let Some(targets) = exports.get(&(
                target_library.clone(),
                platform.clone(),
                firmware.clone(),
                nid.clone(),
            )) {
                if targets.len() == 1 {
                    combined
                        .edges
                        .entry(index(*from))
                        .or_default()
                        .insert(*targets.first().unwrap());
                }
            }
        }
    }
    QueueGraph {
        graph: combined,
        identities,
        selectors,
        indices,
    }
}

/// Restrict the graph before ordering its SCCs. Dependency edges always win; internal sink
/// levels precede targets, then the earliest target's closure wins ties within a level.
fn target_groups(
    graph: &crate::xrefs::FunctionGraph,
    identities: &BTreeMap<u64, Vec<ReviewFunctionId>>,
    targets: &[FunctionId],
) -> Vec<(bool, usize, Vec<u64>)> {
    use std::collections::BTreeSet;
    let mut ranks = BTreeMap::<u64, usize>::new();
    let mut roots = BTreeSet::new();
    for (rank, target) in targets.iter().enumerate() {
        let starts: Vec<_> = identities
            .iter()
            .filter(|(_, ids)| ids.iter().any(|id| &id.function == target))
            .map(|(&at, _)| at)
            .collect();
        roots.extend(starts.iter().copied());
        let mut stack = starts;
        while let Some(at) = stack.pop() {
            if ranks.contains_key(&at) {
                continue;
            }
            ranks.insert(at, rank);
            stack.extend(graph.edges.get(&at).into_iter().flatten().copied());
        }
    }
    let mut selected = graph.clone();
    selected.nodes.retain(|at, _| ranks.contains_key(at));
    selected.edges.retain(|at, _| ranks.contains_key(at));
    // All components use one dependency phase: an exported callee must precede its internal
    // caller as well. The queue's library-only export-last policy remains unchanged.
    selected.exports.clear();
    let groups = selected.groups();
    let components: BTreeMap<_, _> = groups
        .iter()
        .enumerate()
        .flat_map(|(i, (_, _, group))| group.iter().map(move |at| (*at, i)))
        .collect();
    let mut dependencies = vec![BTreeSet::new(); groups.len()];
    for (from, tos) in &selected.edges {
        for to in tos {
            let (a, b) = (components[from], components[to]);
            if a != b {
                dependencies[a].insert(b);
            }
        }
    }
    let mut emitted = BTreeSet::new();
    let mut ordered = Vec::new();
    while emitted.len() < groups.len() {
        let next = (0..groups.len())
            .filter(|i| !emitted.contains(i) && dependencies[*i].is_subset(&emitted))
            .min_by_key(|i| {
                let group = &groups[*i].2;
                let target = group.iter().any(|at| roots.contains(at));
                (
                    target,
                    if target { 0 } else { groups[*i].1 },
                    group.iter().map(|at| ranks[at]).min().unwrap(),
                    group[0],
                )
            })
            .expect("SCC condensation is acyclic");
        emitted.insert(next);
        ordered.push(groups[next].clone());
    }
    ordered
}

/// Preserve concrete image failures and owner comments without scheduling unreadable work.
fn take_not_answerable(
    images: &[LibraryGraph],
    groups: &[Vec<NextFunctionItem>],
    returns: &mut BTreeMap<ReviewFunctionId, Vec<FunctionReturn>>,
) -> Vec<atlas_api::NextFunctionUnavailable> {
    let answerable: std::collections::BTreeSet<_> =
        groups.iter().flatten().map(|f| &f.id).collect();
    let mut unavailable = BTreeMap::new();
    for (_, platform, firmware, graph) in images {
        for (function, reason) in &graph.unavailable {
            let id = ReviewFunctionId {
                platform: platform.clone(),
                firmware: firmware.clone(),
                function: function.clone(),
            };
            if answerable.contains(&id) {
                continue;
            }
            let mut returned = returns.remove(&id).unwrap_or_default();
            returned.sort_by(|a, b| (&a.pr, &a.comment).cmp(&(&b.pr, &b.comment)));
            unavailable
                .entry(id.clone())
                .or_insert(atlas_api::NextFunctionUnavailable {
                    id,
                    returned,
                    reason: reason.clone(),
                });
        }
    }
    unavailable.into_values().collect()
}

fn attach_returns(
    groups: &mut [Vec<NextFunctionItem>],
    mut returns: BTreeMap<ReviewFunctionId, Vec<FunctionReturn>>,
) -> Result<(), Refusal> {
    for function in groups.iter_mut().flatten() {
        if let Some(mut returned) = returns.remove(&function.id) {
            returned.sort_by(|a, b| (&a.pr, &a.comment).cmp(&(&b.pr, &b.comment)));
            function.returned = returned;
        }
    }
    if let Some((id, _)) = returns.first_key_value() {
        return Err(refused(format!(
            "returned function {id:?} is absent from its recorded image"
        )));
    }
    // Stable ordering retains the graph's deterministic bottom-up order within each priority.
    groups.sort_by_key(|group| !group.iter().any(|f| !f.returned.is_empty()));
    Ok(())
}

/// Check C only as a component is considered, preserving its ordering and reading each member
/// once. Missing C is a concrete unavailable item rather than an endlessly pending function.
fn next_answerable(
    groups: Vec<Vec<NextFunctionItem>>,
    mut reading: impl FnMut(&ReviewFunctionId) -> Result<atlas_api::Reading, Refusal>,
) -> NextFunction {
    let mut next = NextFunction::default();
    for group in groups {
        let consider = next.functions.is_empty();
        let mut reads = BTreeMap::new();
        let mut readable = Vec::new();
        for item in group {
            next.counts.total += 1;
            let returned = !item.returned.is_empty();
            next.counts.returned += usize::from(returned);
            if !consider {
                // Count the rest in this same pass, without decompiling their C merely
                // for a count. An unread candidate may already satisfy may_submit.
                if !returned {
                    next.counts.pending_candidates += 1;
                    next.counts.pending = None;
                }
                continue;
            }
            match reading(&item.id) {
                Ok(read) => {
                    if !returned && !read.may_submit() {
                        next.counts.pending_candidates += 1;
                        if let Some(pending) = &mut next.counts.pending {
                            *pending += 1;
                        }
                    }
                    reads.insert(item.id.clone(), read);
                    readable.push(item);
                }
                Err(why) => next
                    .not_answerable
                    .push(atlas_api::NextFunctionUnavailable {
                        id: item.id,
                        returned: item.returned,
                        reason: why.to_string(),
                    }),
            }
        }
        if readable.is_empty() {
            continue;
        }
        next.functions = next_pending(vec![readable], |id| Ok(reads[id].clone())).functions;
    }
    next
}

fn next_pending(
    groups: Vec<Vec<NextFunctionItem>>,
    mut reading: impl FnMut(&ReviewFunctionId) -> Result<atlas_api::Reading, Refusal>,
) -> NextFunction {
    for functions in groups {
        if functions.iter().any(|f| !f.returned.is_empty())
            || functions.iter().any(|f| {
                // Unavailable C cannot prove submission eligibility. Never split a recursion
                // group, even when some members may submit: the queue schedules whole groups.
                !reading(&f.id).is_ok_and(|r| r.may_submit())
            })
        {
            return NextFunction {
                functions,
                ..Default::default()
            };
        }
    }
    NextFunction::default()
}

#[cfg(test)]
#[path = "../../tests/next_function/api.rs"]
mod tests;
