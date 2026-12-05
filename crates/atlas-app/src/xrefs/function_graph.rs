// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same linear call-site scan as xrefs, including internal targets. No decompiler graph.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct FunctionGraph {
    pub nodes: BTreeMap<u64, String>,
    pub exports: BTreeSet<u64>,
    pub export_ids: BTreeMap<String, u64>,
    pub imports: Vec<(u64, String, String)>,
    pub edges: BTreeMap<u64, BTreeSet<u64>>,
    pub direct_callers: BTreeMap<u64, usize>,
}

impl FunctionGraph {
    pub fn read(elf: &[u8], image: &atlas_image::image::Image) -> Result<Self, String> {
        use atlas_image::callsites::{Class, Image};
        let parsed = Image::parse(elf)?;
        // Use the code view's starts: it already excludes PLT stubs, which are imports and
        // cannot be described as internal functions of this image.
        let mut nodes: BTreeMap<_, _> = image
            .unexported_starts()
            .map(|at| (at, format!("fn_{at:x}")))
            .collect();
        for (at, nids) in image.exports() {
            if let Some(nid) = nids.first() {
                nodes.insert(*at, nid.clone());
            }
        }
        let (imports, direct) = parsed.sites_and_direct(
            &(0..parsed.imports.len()).collect(),
            &nodes.keys().copied().collect(),
        );
        let mut graph = Self {
            nodes,
            exports: image.exports().keys().copied().collect(),
            export_ids: image
                .exports()
                .iter()
                .flat_map(|(a, nids)| nids.iter().map(move |nid| (nid.clone(), *a)))
                .collect(),
            direct_callers: image.exports().keys().map(|a| (*a, 0)).collect(),
            ..Self::default()
        };
        for site in imports {
            if !matches!(site.class, Class::Call | Class::Tail | Class::Indirect) {
                continue;
            }
            let import = &parsed.imports[site.import];
            if let (Some((from, _)), Some(library)) = (site.function, &import.library) {
                if graph.nodes.contains_key(&from) {
                    graph
                        .imports
                        .push((from, library.clone(), import.nid.clone()));
                }
            }
        }
        for site in direct {
            if !matches!(site.class, Class::Call | Class::Tail) {
                continue;
            }
            if let Some(n) = graph.direct_callers.get_mut(&site.target) {
                *n += 1;
            }
            if let Some((from, _)) = site.function {
                if graph.nodes.contains_key(&from) {
                    graph.edges.entry(from).or_default().insert(site.target);
                }
            }
        }
        Ok(graph)
    }

    /// Iterative Kosaraju avoids exhausting the stack on a large image. Sink components form
    /// one level. Internal groups precede export groups; ties use the lowest address.
    pub fn groups(&self) -> Vec<(bool, usize, Vec<u64>)> {
        let mut seen = BTreeSet::new();
        let mut finished = Vec::new();
        let mut reverse = BTreeMap::<u64, Vec<u64>>::new();
        for (&from, targets) in &self.edges {
            for &to in targets {
                reverse.entry(to).or_default().push(from);
            }
        }
        for &root in self.nodes.keys() {
            let mut stack = vec![(root, false)];
            while let Some((at, done)) = stack.pop() {
                if done {
                    finished.push(at);
                    continue;
                }
                if !seen.insert(at) {
                    continue;
                }
                stack.push((at, true));
                for &to in self.edges.get(&at).into_iter().flatten().rev() {
                    stack.push((to, false));
                }
            }
        }
        seen.clear();
        let mut groups = Vec::<Vec<u64>>::new();
        let mut component = BTreeMap::new();
        for &root in finished.iter().rev() {
            if seen.contains(&root) {
                continue;
            }
            let mut group = Vec::new();
            let mut stack = vec![root];
            while let Some(at) = stack.pop() {
                if !seen.insert(at) {
                    continue;
                }
                component.insert(at, groups.len());
                group.push(at);
                stack.extend(reverse.get(&at).into_iter().flatten());
            }
            group.sort_unstable();
            groups.push(group);
        }
        let exported: Vec<_> = groups
            .iter()
            .map(|g| g.iter().any(|a| self.exports.contains(a)))
            .collect();
        let mut dependencies = vec![BTreeSet::new(); groups.len()];
        for (from, targets) in &self.edges {
            for to in targets {
                let (a, b) = (component[from], component[to]);
                if a != b && exported[a] == exported[b] {
                    dependencies[a].insert(b);
                }
            }
        }
        let mut out = Vec::new();
        let mut emitted = BTreeSet::new();
        for phase in [false, true] {
            let mut depth = 0;
            loop {
                let mut level: Vec<_> = (0..groups.len())
                    .filter(|i| {
                        exported[*i] == phase
                            && !emitted.contains(i)
                            && dependencies[*i].is_subset(&emitted)
                    })
                    .collect();
                if level.is_empty() {
                    break;
                }
                level.sort_by_key(|i| groups[*i][0]);
                for i in level {
                    emitted.insert(i);
                    out.push((phase, depth, groups[i].clone()));
                }
                depth += 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn graph(edges: &[(u64, u64)], exports: &[u64]) -> FunctionGraph {
        FunctionGraph {
            exports: exports.iter().copied().collect(),
            nodes: (1..=4)
                .map(|a| {
                    (
                        a,
                        if exports.contains(&a) {
                            format!("nid{a}")
                        } else {
                            format!("fn_{a:x}")
                        },
                    )
                })
                .collect(),
            edges: edges.iter().fold(BTreeMap::new(), |mut m, &(a, b)| {
                m.entry(a).or_default().insert(b);
                m
            }),
            ..Default::default()
        }
    }
    #[test]
    fn scanned_starts_exclude_import_stubs_with_a_planted_stub_control() {
        let dir = std::env::temp_dir().join(format!("atlas-queue-stubs-{}", std::process::id()));
        let path = atlas_testkit::sce::build_caller(&dir).unwrap();
        let raw = std::fs::read(path).unwrap();
        let elf = atlas_image::sce::unwrap_self(raw).unwrap();
        let image = atlas_image::image::Image::read(elf.clone()).unwrap();
        let mut graph = FunctionGraph::read(&elf, &image).unwrap();
        let stub = *image
            .plt()
            .keys()
            .next()
            .expect("synthetic caller has imports");
        let only_functions = |graph: &FunctionGraph| {
            graph
                .nodes
                .keys()
                .all(|a| image.exports().contains_key(a) || image.unexported(*a).is_some())
        };
        assert!(only_functions(&graph));
        assert!(!graph.nodes.contains_key(&stub));
        graph.nodes.insert(stub, format!("fn_{stub:x}"));
        assert!(!only_functions(&graph));
    }

    #[test]
    fn leaves_before_callers_and_address_order_with_edge_removal_control() {
        let expected = vec![vec![2], vec![4], vec![3], vec![1]];
        assert_eq!(
            graph(&[(1, 3), (3, 4)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_ne!(
            graph(&[], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_ne!(
            graph(&[(1, 3)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            graph(&[(3, 4), (1, 3)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
    }
    #[test]
    fn mutual_recursion_is_one_group_with_broken_cycle_control() {
        let expected = vec![vec![1, 2], vec![3], vec![4]];
        assert_eq!(
            graph(&[(1, 2), (2, 1)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_ne!(
            graph(&[(1, 2)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            graph(&[(1, 1)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            graph(&[], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn a_mixed_cycle_stays_together_in_the_export_phase_with_classification_control() {
        let groups = |exports: &[u64]| {
            graph(&[(1, 2), (2, 1)], exports)
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>()
        };
        let expected = vec![vec![3], vec![4], vec![1, 2]];
        assert_eq!(groups(&[1]), expected);
        assert_ne!(groups(&[]), expected);
    }

    #[test]
    fn exports_last_even_when_their_addresses_sort_first_with_export_control() {
        let expected = vec![vec![3], vec![4], vec![2], vec![1]];
        assert_eq!(
            graph(&[(1, 2)], &[1, 2])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
        assert_ne!(
            graph(&[(1, 2)], &[])
                .groups()
                .into_iter()
                .map(|(_, _, g)| g)
                .collect::<Vec<_>>(),
            expected
        );
    }
}
