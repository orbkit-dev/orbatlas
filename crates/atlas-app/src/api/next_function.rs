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
                images.extend(library_graphs(library, &wb)?);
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
        let mut groups = queue_groups(images.clone());
        let not_answerable = take_not_answerable(&images, &groups, &mut returns);
        attach_returns(&mut groups, returns)?;
        // Preserve the SCC's priority, then remove work already attempted in this run.
        for group in &mut groups {
            group.retain(|f| !attempted.contains(&f.id));
        }
        groups.retain(|group| !group.is_empty());
        let mut next = next_pending(groups, |id| {
            // Ordinary groups use the viewer's platform and firmware. Returned groups are
            // selected whole before completeness is consulted, including complete members.
            if self.submitted_function(&id.function)? != *id {
                return Err(refused("the queue function is on another image"));
            }
            self.reading_of(&id.function)
        });
        next.not_answerable = not_answerable;
        Ok(next)
    }
}

fn library_graphs(library: &str, wb: &Workbench) -> Result<Vec<LibraryGraph>, Refusal> {
    let code = wb
        .code
        .as_ref()
        .ok_or_else(|| refused("no image was opened for code"))?;
    let selection = wb.session.selection();
    Ok(code
        .function_graphs(&wb.session)
        .map_err(refused)?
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

/// Remap image addresses to queue-local vertices, sorted by address then full identity. This
/// preserves ties across images and lets imports inside the requested scope join the same SCC.
type LibraryGraph = (String, String, String, crate::xrefs::FunctionGraph);
fn queue_groups(images: Vec<LibraryGraph>) -> Vec<Vec<NextFunctionItem>> {
    use crate::xrefs::FunctionGraph;
    // A module may export several libraries. All its addresses stay in the graph, while
    // only identities belonging to the requested libraries can appear in the answer. Repeated
    // views of the same image share vertices, including an export shared by two libraries.
    let mut vertices = BTreeMap::<_, Vec<ReviewFunctionId>>::new();
    for (library, platform, firmware, graph) in &images {
        let mut owned = BTreeMap::<_, Vec<_>>::new();
        for ((owner, nid), address) in &graph.export_ids {
            if owner == library {
                owned.entry(*address).or_default().push(nid.clone());
            }
        }
        for (&address, function) in &graph.nodes {
            let ids = vertices
                .entry((
                    address,
                    platform.clone(),
                    firmware.clone(),
                    graph.image.clone(),
                ))
                .or_default();
            let functions: Vec<_> = if graph.graph_only {
                Vec::new()
            } else if graph.exports.contains(&address) {
                owned.remove(&address).unwrap_or_default()
            } else {
                vec![function.clone()]
            };
            for function in functions {
                ids.push(ReviewFunctionId {
                    platform: platform.clone(),
                    firmware: firmware.clone(),
                    function: FunctionId {
                        library: library.clone(),
                        function,
                    },
                });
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
            exports.insert(
                (
                    owner.clone(),
                    platform.clone(),
                    firmware.clone(),
                    nid.clone(),
                ),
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
            if let Some(&to) = exports.get(&(
                target_library.clone(),
                platform.clone(),
                firmware.clone(),
                nid.clone(),
            )) {
                combined.edges.entry(index(*from)).or_default().insert(to);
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
                })
                .collect();
            (!functions.is_empty()).then_some(functions)
        })
        .collect()
}

/// Keep unanswerable returns visible without scheduling identities that select base-image C.
fn take_not_answerable(
    images: &[LibraryGraph],
    groups: &[Vec<NextFunctionItem>],
    returns: &mut BTreeMap<ReviewFunctionId, Vec<FunctionReturn>>,
) -> Vec<atlas_api::NextFunctionUnavailable> {
    let answerable: std::collections::BTreeSet<_> =
        groups.iter().flatten().map(|f| &f.id).collect();
    let mut unavailable = BTreeMap::new();
    for (library, platform, firmware, graph) in images {
        if !graph.graph_only {
            continue;
        }
        let functions = graph
            .export_ids
            .iter()
            .filter(|((owner, _), _)| owner == library)
            .map(|((_, nid), _)| nid.clone())
            .chain(
                graph
                    .nodes
                    .iter()
                    .filter(|(at, _)| !graph.exports.contains(at))
                    .map(|(_, function)| function.clone()),
            );
        for function in functions {
            let id = ReviewFunctionId {
                platform: platform.clone(),
                firmware: firmware.clone(),
                function: FunctionId {
                    library: library.clone(),
                    function,
                },
            };
            if answerable.contains(&id) {
                continue;
            }
            if let Some(mut returned) = returns.remove(&id) {
                returned.sort_by(|a, b| (&a.pr, &a.comment).cmp(&(&b.pr, &b.comment)));
                unavailable.insert(id.clone(), atlas_api::NextFunctionUnavailable {
                    id,
                    returned,
                    reason: "image identity: this function is measured in an alternate image, but reads, writes, source validation and opening resolve in the library's base image".into(),
                });
            }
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
