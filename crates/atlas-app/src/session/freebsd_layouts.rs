// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: FreeBSD's structures (ps4-abi decision-20).

use crate::*;

impl Session {
    /// The type FreeBSD gives argument `arg` of `nid`, from a prototype that agrees with the
    /// measurement, and where that prototype is.
    pub(crate) fn freebsd_param_type(&self, nid: &str, arg: usize) -> Option<(String, String)> {
        if let Ok((whole, _)) = self.freebsd_prototype(nid) {
            if let Some((_, ty, _)) = whole_param(&whole, arg) {
                return Some((ty.clone(), whole.from));
            }
        }
        let (proto, _) = self.freebsd_proposal(nid)?;
        let p = page_param(&proto.params, arg)?;
        Some((p.ty.clone(), format!("{} ({})", proto.name, proto.page)))
    }

    /// The name and the type FreeBSD's prototype gives argument `arg` of `nid`, as
    /// [`Self::freebsd_param_type`] finds it (ATL-15: what the constants view proposes from).
    pub(crate) fn freebsd_param(&self, nid: &str, arg: usize) -> Option<(Option<String>, String)> {
        if let Ok((whole, _)) = self.freebsd_prototype(nid) {
            if let Some((name, ty, _)) = whole_param(&whole, arg) {
                return Some((name.clone(), ty.clone()));
            }
        }
        let (proto, _) = self.freebsd_proposal(nid)?;
        let p = page_param(&proto.params, arg)?;
        Some((p.name.clone(), p.ty.clone()))
    }

    /// For the layout measured at `key`: the structure FreeBSD's prototype says the argument points
    /// to, from each pinned tree's headers, with the fields it proposes where every measured access
    /// and the extent agree with it, else every way they disagree.
    pub fn freebsd_layout_proposals(
        &self,
        key: &str,
    ) -> Result<Vec<(String, LayoutProposal)>, LayoutRefusal> {
        let record = &self.lib.measured["structures"][key];
        let (Some(nid), Some(arg)) = (
            record["from"]["function_nid"].as_str(),
            record["from"]["arg"].as_u64(),
        ) else {
            return Err(LayoutRefusal::NotAnArgument(key.to_string()));
        };
        let Some((ty, from)) = self.freebsd_param_type(nid, arg as usize) else {
            return Err(LayoutRefusal::NoPrototype);
        };
        let Some((trees, llvm)) = &self.headers else {
            return Err(LayoutRefusal::NotPinned);
        };
        let mut out = Vec::new();
        for tree in trees {
            let proposal = match atlas_external::freebsd_layout::read(tree, llvm, &ty) {
                Ok(layout) => {
                    let wrong = atlas_choices::layout::disagreements(&layout, record);
                    if wrong.is_empty() {
                        let fields = atlas_choices::layout::fields(&layout, record);
                        Ok((layout, fields))
                    } else {
                        Err(wrong)
                    }
                }
                Err(e) => Err(vec![format!("`{ty}` from {from}: {e}")]),
            };
            out.push((tree.label(), proposal));
        }
        Ok(out)
    }

    /// The first pinned tree, in pins.toml's order, whose structure the layout at `key` agrees
    /// with; else a refusal naming every disagreement.
    pub fn freebsd_layout_proposal(
        &self,
        key: &str,
    ) -> Result<(atlas_external::freebsd_layout::Layout, Vec<Value>), LayoutRefusal> {
        let mut why = Vec::new();
        for (label, proposal) in self.freebsd_layout_proposals(key)? {
            match proposal {
                Ok(found) => return Ok(found),
                Err(wrong) => why.extend(wrong.into_iter().map(|w| format!("{label}: {w}"))),
            }
        }
        Err(LayoutRefusal::Disagrees(why))
    }

    /// Write [`Self::freebsd_layout_proposal`]'s fields over the structure bound to `key`, each with
    /// its `freebsd` source, and say where they came from in the structure's note. The layout must
    /// be named first: FreeBSD's tag is libc's, and a second definition beside libc's would not
    /// compile (ps4-abi decision-17).
    pub fn accept_freebsd_layout(&mut self, key: &str) -> Result<String, Refusal> {
        if self.structure_entry(key).is_none() {
            return refuse(
                "name the structure first: FreeBSD's tag is libc's, and a second definition beside \
                 libc's would not compile (decision-17)",
            );
        }
        let (layout, fields) = self.freebsd_layout_proposal(key)?;
        let what = format!(
            "struct {} ({} at {})",
            layout.tag,
            layout.at(layout.line),
            layout.tree
        );
        let note = format!(
            "Fields proposed from FreeBSD's {what}, laid out for amd64 by the pinned clang, agreeing \
             with every measured access and the extent (decision-20), accepted by a person."
        );
        let entry = self.structure_mut(key)?;
        entry.remove("opaque");
        entry.insert("fields".into(), json!(fields));
        let note = match entry.get("note").and_then(Value::as_str) {
            Some(old) if !old.contains(&note) => format!("{old} {note}"),
            Some(old) => old.to_string(),
            None => note,
        };
        entry.insert("note".into(), json!(note));
        self.lib.touch();
        Ok(what)
    }
}
