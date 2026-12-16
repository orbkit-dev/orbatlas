// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One queue for MCP and the describe harness. Review decisions are read on the source App.
use super::*;
use atlas_api::{FunctionReturn, NextFunction, NextFunctionItem, ReviewFunctionId};

impl App {
    pub(crate) fn next_function_of(&self, libraries: &[String]) -> Result<NextFunction, Refusal> {
        let returned = crate::review::returned(self).map_err(refused)?;
        self.next_function_returned(libraries, returned)
    }

    fn next_function_returned(
        &self,
        libraries: &[String],
        returned: Vec<crate::review::Returned>,
    ) -> Result<NextFunction, Refusal> {
        self.next_function_run(libraries, returned, &[])
    }

    pub(crate) fn next_function_after_of(
        &self,
        libraries: &[String],
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        let returned = crate::review::returned(self).map_err(refused)?;
        self.next_function_run(libraries, returned, attempted)
    }

    fn next_function_run(
        &self,
        libraries: &[String],
        returned: Vec<crate::review::Returned>,
        attempted: &[ReviewFunctionId],
    ) -> Result<NextFunction, Refusal> {
        if libraries.is_empty() {
            return Err(refused("next_function needs at least one library"));
        }
        let libraries: std::collections::BTreeSet<_> = libraries.iter().collect();
        let mut returns = BTreeMap::<ReviewFunctionId, Vec<FunctionReturn>>::new();
        for (pr, id, comment) in returned {
            if libraries.contains(&id.function.library) {
                returns
                    .entry(id)
                    .or_default()
                    .push(FunctionReturn { pr, comment });
            }
        }
        let mut images = Vec::new();
        let mut contexts = BTreeMap::new();
        // Open every returned image at its recorded platform and firmware. This neither switches
        // the viewer nor borrows the viewer's measurement to validate an identity.
        let exact: std::collections::BTreeSet<_> = returns
            .keys()
            .map(|id| (id.platform.clone(), id.firmware.clone()))
            .collect();
        for (platform, firmware) in exact {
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
                let mut graphs = library_graphs_for(library, &wb, &additional)?;
                retain_returned_starts(&mut wb, &mut graphs, &additional);
                images.extend(graphs);
                contexts.insert(
                    (library.to_string(), platform.clone(), firmware.clone()),
                    wb,
                );
            }
        }
        // Validate every requested library, including misspellings beside valid returns. A
        // library absent on the viewer's platform can still have work on a returned image.
        for library in libraries {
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
        let mut groups = queue_groups(images.clone());
        let mut not_answerable = take_not_answerable(&images, &groups, &mut returns);
        attach_returns(&mut groups, returns)?;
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

/// Retain exact return identities, including internals not enumerable without their binary.
fn retain_returned_starts(
    wb: &mut Workbench,
    graphs: &mut Vec<LibraryGraph>,
    functions: &[FunctionId],
) {
    for function in functions {
        let resolved = wb.shown_function(function).and_then(|shown| {
            let key = crate::code::graph_image_key(shown.measured(&wb.session)?);
            let start = wb.shown_address(&shown)?;
            let graph = graphs
                .iter_mut()
                .find(|(_, _, _, g)| g.image == key && g.nodes.contains_key(&start))
                .ok_or("the function has no start in its image call graph")?;
            graph
                .3
                .identities
                .entry(start)
                .or_default()
                .push(function.clone());
            Ok(())
        });
        if let Err(why) = resolved {
            let selection = wb.session.selection();
            graphs.push((
                function.library.clone(),
                selection.platform.clone(),
                selection.firmware.clone(),
                crate::xrefs::FunctionGraph {
                    unavailable: vec![(function.clone(), why)],
                    ..Default::default()
                },
            ));
        }
    }
}

type LibraryGraph = (String, String, String, crate::xrefs::FunctionGraph);

/// Remap image addresses to queue-local vertices, sorted by address then full identity. This
/// preserves ties across images and lets imports inside the requested scope join the same SCC.
fn queue_groups(images: Vec<LibraryGraph>) -> Vec<Vec<NextFunctionItem>> {
    use crate::xrefs::FunctionGraph;
    // A module may export several libraries. All its addresses stay in the graph, while
    // only identities belonging to the requested libraries can appear in the answer. Repeated
    // views of the same image share vertices, including an export shared by two libraries.
    let mut vertices = BTreeMap::<_, Vec<ReviewFunctionId>>::new();
    for (library, platform, firmware, graph) in &images {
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
    let mut exports = BTreeMap::new();
    for (_, platform, firmware, graph) in &images {
        for ((owner, nid), address) in &graph.export_ids {
            let requested = images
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
    for (_, platform, firmware, graph) in &images {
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
    combined
        .groups()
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
    let mut unavailable = Vec::new();
    for group in groups {
        let mut reads = BTreeMap::new();
        let mut readable = Vec::new();
        for item in group {
            match reading(&item.id) {
                Ok(read) => {
                    reads.insert(item.id.clone(), read);
                    readable.push(item);
                }
                Err(why) => unavailable.push(atlas_api::NextFunctionUnavailable {
                    id: item.id,
                    returned: item.returned,
                    reason: why.to_string(),
                }),
            }
        }
        if readable.is_empty() {
            continue;
        }
        let mut next = next_pending(vec![readable], |id| Ok(reads[id].clone()));
        if !next.functions.is_empty() {
            next.not_answerable = unavailable;
            return next;
        }
    }
    NextFunction {
        not_answerable: unavailable,
        ..Default::default()
    }
}

fn next_pending(
    groups: Vec<Vec<NextFunctionItem>>,
    mut reading: impl FnMut(&ReviewFunctionId) -> Result<atlas_api::Reading, Refusal>,
) -> NextFunction {
    for functions in groups {
        if functions.iter().any(|f| !f.returned.is_empty())
            || functions.iter().any(|f| {
                // Unavailable C cannot prove completeness. Never split a recursion group, even
                // when some members are complete: the queue schedules groups, not their members.
                !reading(&f.id).is_ok_and(|r| r.complete())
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
