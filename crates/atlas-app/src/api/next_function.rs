// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One queue for MCP and the describe harness. Review decisions are read on the source App.
use super::*;
use atlas_api::{FunctionReturn, NextFunction, NextFunctionItem, ReviewFunctionId};

impl App {
    pub(crate) fn next_function_of(&self, libraries: &[String]) -> Result<NextFunction, Refusal> {
        if libraries.is_empty() {
            return Err(refused("next_function needs at least one library"));
        }
        let libraries: std::collections::BTreeSet<_> = libraries.iter().collect();
        // Validate the entire scope before consulting returns, including a misspelled member.
        for library in &libraries {
            self.on(library, |_| Ok(()))?;
        }
        let returned = crate::review::returned(self).map_err(refused)?;
        let mut returns = BTreeMap::<ReviewFunctionId, Vec<FunctionReturn>>::new();
        for (pr, id, comment) in returned {
            if libraries.contains(&id.function.library) {
                returns
                    .entry(id)
                    .or_default()
                    .push(FunctionReturn { pr, comment });
            }
        }
        let returned = returns
            .into_iter()
            .min_by_key(|(id, _)| (self.queue_address(id), id.clone()));
        if let Some((id, mut returned)) = returned {
            returned.sort_by(|a, b| (&a.pr, &a.comment).cmp(&(&b.pr, &b.comment)));
            return Ok(NextFunction {
                functions: vec![NextFunctionItem { id, returned }],
            });
        }
        let mut images = Vec::new();
        for library in libraries {
            let (graph, selection) = self.on(library, |wb| {
                let code = wb
                    .code
                    .as_ref()
                    .ok_or_else(|| refused("no image was opened for code"))?;
                Ok((
                    code.function_graph(&wb.session).map_err(refused)?,
                    wb.session.selection().clone(),
                ))
            })?;
            images.push((
                library.clone(),
                selection.platform,
                selection.firmware,
                graph,
            ));
        }
        Ok(next_pending(queue_groups(images), |function| {
            self.reading_of(function)
        }))
    }

    fn queue_address(&self, id: &ReviewFunctionId) -> u64 {
        if let Some(at) = id
            .function
            .function
            .strip_prefix("fn_")
            .and_then(|a| u64::from_str_radix(a, 16).ok())
        {
            return at;
        }
        // Session's one measurement loader retains older firmwares as well as the declared one.
        let root = self.root_path();
        let names = crate::launch::under(
            &root,
            crate::launch::of_platform(
                "names",
                &id.platform,
                &format!("{}.yaml", id.function.library),
            ),
        );
        let measured = crate::launch::under(
            &root,
            crate::launch::of_platform("measured", &id.platform, &id.function.library),
        );
        let read = || -> Option<u64> {
            let session =
                crate::Session::open(crate::NamesPath::new(&names).ok()?, &measured).ok()?;
            session.measured_at(&id.firmware)?["functions"][&id.function.function]["address"]
                .as_str()
                .and_then(atlas_format::conventions::address)
        };
        read().unwrap_or(u64::MAX)
    }
}

/// Remap image addresses to queue-local vertices, sorted by address then full identity. This
/// preserves ties across images and lets imports inside the requested scope join the same SCC.
type LibraryGraph = (String, String, String, crate::xrefs::FunctionGraph);
fn queue_groups(images: Vec<LibraryGraph>) -> Vec<Vec<NextFunctionItem>> {
    use crate::xrefs::FunctionGraph;
    let mut vertices = Vec::new();
    for (library, platform, firmware, graph) in &images {
        for (&address, function) in &graph.nodes {
            vertices.push((
                address,
                ReviewFunctionId {
                    platform: platform.clone(),
                    firmware: firmware.clone(),
                    function: FunctionId {
                        library: library.clone(),
                        function: function.clone(),
                    },
                },
            ));
        }
    }
    vertices.sort();
    let mut indices = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut combined = FunctionGraph::default();
    for (i, (address, id)) in vertices.into_iter().enumerate() {
        let vertex = i as u64;
        indices.insert(
            (
                id.function.library.clone(),
                id.platform.clone(),
                id.firmware.clone(),
                address,
            ),
            vertex,
        );
        combined.nodes.insert(vertex, id.function.function.clone());
        identities.insert(vertex, id);
    }
    let mut exports = BTreeMap::new();
    for (library, platform, firmware, graph) in &images {
        for (nid, address) in graph
            .nodes
            .iter()
            .filter(|(a, _)| graph.exports.contains(a))
            .map(|(a, n)| (n, a))
            .chain(graph.export_ids.iter())
        {
            exports.insert(
                (
                    library.clone(),
                    platform.clone(),
                    firmware.clone(),
                    nid.clone(),
                ),
                indices[&(
                    library.clone(),
                    platform.clone(),
                    firmware.clone(),
                    *address,
                )],
            );
        }
    }
    for (library, platform, firmware, graph) in &images {
        let index = |at| indices[&(library.clone(), platform.clone(), firmware.clone(), at)];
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
            // An import resolves only within the same platform and firmware; never guess across
            // images. Calls outside the scope do not become queue vertices.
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
        .map(|(_, _, group)| {
            group
                .into_iter()
                .map(|at| NextFunctionItem {
                    id: identities[&at].clone(),
                    returned: Vec::new(),
                })
                .collect()
        })
        .collect()
}

fn next_pending(
    groups: Vec<Vec<NextFunctionItem>>,
    mut reading: impl FnMut(&FunctionId) -> Result<atlas_api::Reading, Refusal>,
) -> NextFunction {
    for group in groups {
        let functions: Vec<_> = group
            .into_iter()
            .filter(|f| {
                // Unavailable C cannot prove completeness: preserve the function as work.
                !reading(&f.id.function).is_ok_and(|r| r.complete())
            })
            .collect();
        if !functions.is_empty() {
            return NextFunction { functions };
        }
    }
    NextFunction::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xrefs::FunctionGraph;
    fn image(library: &str, platform: &str, firmware: &str) -> LibraryGraph {
        (
            library.into(),
            platform.into(),
            firmware.into(),
            FunctionGraph {
                nodes: [(1, "fn_1".into()), (2, "nid".into())].into(),
                exports: [2].into(),
                edges: [(2, [1].into())].into(),
                ..Default::default()
            },
        )
    }
    #[test]
    fn library_sets_order_by_address_keep_images_and_join_import_cycles_with_controls() {
        let a = image("a", "ps4", "test");
        let b = image("b", "ps5", "test");
        let groups = queue_groups(vec![b.clone(), a.clone()]);
        assert_eq!(groups, queue_groups(vec![a.clone(), b.clone()]));
        assert_eq!(
            groups
                .iter()
                .map(|g| (
                    &*g[0].id.function.library,
                    &*g[0].id.platform,
                    &*g[0].id.function.function
                ))
                .collect::<Vec<_>>(),
            vec![
                ("a", "ps4", "fn_1"),
                ("b", "ps5", "fn_1"),
                ("a", "ps4", "nid"),
                ("b", "ps5", "nid")
            ]
        );
        assert_ne!(groups, queue_groups(vec![a])); // removing an image changes the set
        let mut a = image("a", "ps4", "test");
        let mut b = image("b", "ps4", "test");
        a.3.imports.push((2, "b".into(), "nid".into()));
        b.3.imports.push((2, "a".into(), "nid".into()));
        assert_eq!(
            queue_groups(vec![a.clone(), b.clone()])
                .last()
                .unwrap()
                .len(),
            2
        );
        b.3.imports.clear();
        assert_eq!(
            queue_groups(vec![a.clone(), b.clone()])
                .last()
                .unwrap()
                .len(),
            1
        );
        b.2 = "other-firmware".into();
        assert!(queue_groups(vec![a, b]).iter().all(|g| g.len() == 1));
    }
    #[test]
    fn complete_readings_are_skipped_missing_c_stays_and_nothing_left_is_plain_with_controls() {
        let groups = queue_groups(vec![image("a", "ps4", "test")]);
        let complete = |f: &FunctionId| {
            Ok(atlas_api::Reading {
                function: f.clone(),
                image: "synthetic.sprx".into(),
                address: 1,
                items: Vec::new(),
            })
        };
        assert!(next_pending(groups.clone(), complete).functions.is_empty());
        let open = |f: &FunctionId| {
            let mut r = complete(f)?;
            if f.function == "nid" {
                r.items.push(atlas_api::ReadingItem {
                    key: "variable:value".into(),
                    label: "value".into(),
                    needs: vec![atlas_api::ReadingNeed::Name],
                    left_open: Some("explicitly left open still needs a choice".into()),
                });
            }
            Ok(r)
        };
        let next = next_pending(groups.clone(), open);
        assert_eq!(next.functions[0].id.function.function, "nid");
        // Taking completeness away restores the lower-address internal function.
        let unread = next_pending(groups, |_| Err(refused("synthetic missing C")));
        assert_eq!(unread.functions[0].id.function.function, "fn_1");
        assert_ne!(next, unread);
    }
}
