// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The same linear call-site scan as xrefs, including internal targets. No decompiler graph.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(crate) struct FunctionGraph {
    pub image: String,
    /// Identities resolved once against the complete library and this image's measurement.
    pub identities: BTreeMap<u64, Vec<atlas_api::FunctionId>>,
    /// Validated target spellings select vertices without adding duplicate queue work.
    pub target_identities: BTreeMap<u64, Vec<atlas_api::FunctionId>>,
    pub unavailable: Vec<(atlas_api::FunctionId, String)>,
    pub unavailable_images: Vec<atlas_api::UnavailableImage>,
    pub nodes: BTreeMap<u64, String>,
    pub exports: BTreeSet<u64>,
    pub export_ids: BTreeMap<(String, String), u64>,
    pub imports: Vec<(u64, String, String)>,
    pub edges: BTreeMap<u64, BTreeSet<u64>>,
    /// How many direct calls and jumps of the image reach each node.
    pub direct_callers: BTreeMap<u64, usize>,
}

impl FunctionGraph {
    pub fn read(
        elf: &[u8],
        image: &atlas_image::image::Image,
        evidence: &crate::reading::Evidence,
    ) -> Result<Self, String> {
        use atlas_image::callsites::Class;
        let exports = atlas_image::sce::SceImage::parse(elf).map_err(|e| e.to_string())?;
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
        let mut graph = Self {
            image: atlas_shared::sha256(elf),
            direct_callers: nodes.keys().map(|a| (*a, 0)).collect(),
            nodes,
            exports: image.exports().keys().copied().collect(),
            export_ids: exports
                .exports
                .into_iter()
                .filter(|e| e.is_function)
                .map(|e| ((e.library, e.nid), e.address))
                .collect(),
            ..Self::default()
        };
        for site in &evidence.import_sites {
            if !matches!(site.class, Class::Call | Class::Tail | Class::Indirect) {
                continue;
            }
            let import = &image.imports()[site.import];
            if let (Some((from, _)), Some(library)) = (site.function, &import.library) {
                if graph.nodes.contains_key(&from) {
                    graph
                        .imports
                        .push((from, library.clone(), import.nid.clone()));
                }
            }
        }
        for site in &evidence.calls {
            if !graph.nodes.contains_key(&site.target)
                || !matches!(site.class, Class::Call | Class::Tail)
            {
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
#[path = "../../tests/next_function/graph.rs"]
mod tests;
