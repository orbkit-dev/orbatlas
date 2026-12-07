// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-45, the human-assisted split: a local's panel (its definitions and uses, or a stack slot's
//! ranges, from the instructions: [`atlas_decomp::split`]) with what a person named of it, and a
//! split written into annotations/ in one edit.

use super::*;
use crate::annotations::SplitPart;
use atlas_choices::annotations::Local;
use atlas_decomp::split::Panel;

impl Workbench {
    /// The split panel of the local at `storage` of the function `shown`, and the person's locals
    /// of that function in annotations/ (its names, its ranges).
    pub fn split_panel(
        &self,
        shown: &Shown,
        storage: Storage,
    ) -> Result<(Panel, Vec<Local>), String> {
        let code = self.code.as_ref().ok_or(Self::NO_CODE)?;
        let address = self.shown_address(shown)?;
        let measured = match shown {
            Shown::Unmeasured(u) => &u.image,
            _ => self.session.shown_measured()?,
        };
        let panel = code.split_panel(&self.session, measured, address, storage)?;
        let saved = match self.session.annotations_for(measured) {
            Some(Ok(a)) => a.locals_of(address).cloned().collect(),
            _ => Vec::new(),
        };
        Ok((panel, saved))
    }

    /// The key a split of the value token `token` of line `line` of the C prints is written
    /// with ('Split here', ATL-45): the definition holding it, else decomp's value, else the
    /// local itself. Refused for a stack slot, whose address is taken, with what serves it.
    pub fn split_here_target(
        &self,
        shown: &Shown,
        line: usize,
        token: usize,
    ) -> Result<(u64, Storage), String> {
        let (function, storage) = self.local_target(shown, line, token)?;
        if let Storage::Stack { .. } = storage {
            let (panel, _) = self.split_panel(shown, storage)?;
            let taken = panel
                .taken
                .iter()
                .map(|u| format!("{} at {:#x}", u.what, u.at))
                .collect::<Vec<_>>();
            return Err(split_refused(&panel.variable, &taken));
        }
        let (panel, _) = self.split_panel(shown, storage)?;
        if let Some(k) = panel
            .definitions
            .iter()
            .find(|d| d.tokens.contains(&(line, token)))
            .and_then(|d| d.key)
        {
            return Ok((function, k));
        }
        let pseudo = self.decompile(shown)?;
        let value = pseudo.lines[line].tokens[token]
            .value
            .and_then(|v| pseudo.values.get(v))
            .and_then(|v| v.storage);
        Ok((function, value.unwrap_or(storage)))
    }

    /// A local split (ATL-45): `parts` written into the annotations of the function `shown` in one
    /// edit, each backed by the source `pick` gives; held to check's rules after every part.
    pub fn split_local(
        &mut self,
        shown: &Shown,
        parts: &[SplitPart],
        pick: &serde_json::Map<String, Value>,
    ) -> Result<String, crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        if let Shown::Unmeasured(_) = shown {
            return Err(FieldRefusal::whole(
                "a library nothing measures is read-only: its annotations/ is not this session's",
            ));
        }
        if parts.is_empty() {
            return Err(FieldRefusal::whole("a split of nothing: no part is named"));
        }
        let function = self.shown_address(shown).map_err(FieldRefusal::whole)?;
        let (source, _) = self.held_source_of(
            Some(shown),
            crate::reading::ReadingAbout::Code,
            "name",
            &["type".into()],
            pick,
            &self.quote_address(shown),
        )?;
        let (named, taken) = self
            .session
            .shown_annotations()
            .and_then(|mut f| f.set_splits(function, parts, source))
            .map_err(|r| FieldRefusal::whole(r.0))?;
        let names: BTreeSet<&str> = parts
            .iter()
            .map(|p| p.name.trim())
            .filter(|n| !n.is_empty())
            .collect();
        Ok(format!(
            "split of {function:#x}: {named} part(s) named ({}){}, in annotations/",
            names.into_iter().collect::<Vec<_>>().join(", "),
            if taken > 0 {
                format!(", {taken} taken back")
            } else {
                String::new()
            }
        ))
    }
}

/// Why a stack slot is not split here (ATL-45): its address is taken, so decomp keeps it as one
/// variable; its ranges are named by the display, or a union type serves it.
pub fn split_refused(variable: &str, taken: &[String]) -> String {
    let passed = if taken.is_empty() {
        "it is a stack slot".to_string()
    } else {
        format!("its address is passed to {}", taken.join(", "))
    };
    format!(
        "{variable} is not split here: {passed}, so decomp keeps it as one variable. Name its \
         ranges in its split panel (shown by the display only), or give it a union type (ATL-46)"
    )
}
