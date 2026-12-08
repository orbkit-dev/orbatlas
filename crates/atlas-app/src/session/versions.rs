// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: versions (ps4-abi decision-29 §7, ABI-119).

use crate::*;

/// The codes of `atlas_choices::scopes::scope_faults`: a `when` itself refused, not the entry it scopes.
const SCOPE_CODES: &[&str] = &[
    "bad-when",
    "when-firmware-not-measured",
    "when-sdk-not-a-gate",
    "when-covers-nothing",
    "when-over-agreeing-facts",
    "unscoped-twice",
    "overlapping-scopes",
];

impl Session {
    /// The index in `section` of the entry `mine` picks that applies under the selection: a `when`
    /// variant covering it, else the one with no `when`: `atlas_choices::scopes::resolve`'s rule. `arm` is
    /// the selected arm, else the function's declared one.
    pub(crate) fn applying(
        &self,
        section: &str,
        mine: impl Fn(&Value) -> bool,
        arm: atlas_choices::scopes::Arm,
    ) -> Option<usize> {
        let list = self.list(section);
        let firmware = &self.selection.firmware;
        list.iter()
            .position(|e| {
                mine(e)
                    && e.get("when")
                        .is_some_and(|w| atlas_generate::versions::covers(w, firmware, arm))
            })
            .or_else(|| list.iter().position(|e| mine(e) && e.get("when").is_none()))
    }

    /// Select the current library's declared firmware/SDK while working on a platform
    /// copy, returning the viewer's selection to restore after the operation.
    pub(crate) fn select_declared(&mut self) -> atlas_generate::versions::Selection {
        let declared = atlas_generate::versions::Selection {
            platform: self.lib.platform.clone(),
            firmware: self.declared(),
            arm: None,
        };
        std::mem::replace(&mut self.selection, declared)
    }

    /// What is looked at: the platform, the firmware and the arm.
    pub fn selection(&self) -> &atlas_generate::versions::Selection {
        &self.selection
    }

    /// The firmwares measured for this library on the selected platform, oldest first; the last is
    /// the declared one.
    pub fn firmwares(&self) -> Vec<String> {
        if self.lib.firmwares.is_empty() {
            vec![self.lib.reference.clone()]
        } else {
            self.lib.firmwares.clone()
        }
    }

    /// The declared version's firmware: the newest (ps4-abi decision-29 §3).
    pub fn declared(&self) -> String {
        self.lib.declared().to_string()
    }

    /// The platforms with a root: PS4, and PS5 where `measured/ps5/` is (ps4-abi decision-29 §1,
    /// decision-26).
    pub fn platforms(&self) -> Vec<String> {
        let mut out = vec![atlas_format::conventions::DEFAULT_PLATFORM.to_string()];
        if let Some(c) = &self.catalog {
            for p in atlas_shared::platforms::PLATFORMS.iter().skip(1) {
                if c.base.0.join(p).is_dir() {
                    out.push(p.to_string());
                }
            }
        }
        if !out.contains(&self.lib.platform) {
            out.push(self.lib.platform.clone());
        }
        out
    }

    /// The names file open, as the bar names it.
    pub fn names_file(&self) -> String {
        self.lib.path.as_path().display().to_string()
    }

    /// The selected firmware's measurement of the current library, as the generator reads it, or
    /// why there is none.
    pub fn shown_measured(&self) -> Result<&Value, String> {
        if self.original_measurement.is_some() {
            return Ok(&self.lib.measured);
        }
        let fw = &self.selection.firmware;
        if *fw == self.lib.declared() {
            return Ok(&self.lib.measured);
        }
        self.lib
            .older
            .iter()
            .find(|(f, _)| f == fw)
            .map(|(_, d)| d)
            .ok_or_else(|| {
                format!(
                    "{} is not measured at {}: no root of that firmware holds it",
                    self.library(),
                    self.selection.tag()
                )
            })
    }

    /// The current library's measurement at `firmware` on the selected platform, as the generator
    /// reads it; `None` where no root of that firmware holds it.
    pub fn measured_at(&self, firmware: &str) -> Option<&Value> {
        if firmware == self.lib.declared() {
            return Some(&self.lib.measured);
        }
        self.lib
            .older
            .iter()
            .find(|(f, _)| f == firmware)
            .map(|(_, d)| d)
    }

    /// Function `nid`'s record at the selected firmware; null where it is not exported there.
    pub fn record(&self, nid: &str) -> &Value {
        static NULL: Value = Value::Null;
        match self.shown_measured() {
            Ok(doc) => doc["functions"].get(nid).unwrap_or(&NULL),
            Err(_) => &NULL,
        }
    }

    /// The selected arm, where function `nid`'s gates have it.
    pub fn selected_arm(&self, nid: &str) -> Option<atlas_choices::scopes::Arm> {
        self.selection
            .arm
            .filter(|a| self.gate_arms(nid).contains(a))
    }

    /// The arms of function `nid`'s gates at the selected firmware, lowest first: what `@` offers.
    pub fn gate_arms(&self, nid: &str) -> Vec<atlas_choices::scopes::Arm> {
        atlas_generate::versions::arms(self.record(nid))
    }

    /// The tag of the facts [`Self::record`] holds: the selected firmware's, and the declared arm's
    /// where the function is gated, since those are the facts its run planted (ps4-abi decision-29 §5).
    pub fn fact_tag(&self, nid: &str) -> String {
        atlas_generate::versions::tag(
            &self.lib.platform,
            &self.selection.firmware,
            atlas_generate::versions::declared_arm(self.record(nid)),
        )
    }

    /// The selected arm's own facts, with its tag, where it is not the declared arm.
    pub fn arm_line(&self, nid: &str) -> Option<(String, String)> {
        let arm = self.selected_arm(nid)?;
        let record = self.record(nid);
        if atlas_generate::versions::declared_arm(record) == Some(arm) {
            return None;
        }
        let a = atlas_generate::versions::arm_record(record, arm)?;
        let tag =
            atlas_generate::versions::tag(&self.lib.platform, &self.selection.firmware, Some(arm));
        let text = format!(
            "planted {} · floor {} · syscalls {} · stub calls {} · ended {}",
            fmt_value(&a["planted"]),
            fmt_value(&a["floor"]),
            a["syscalls"],
            a["stub_calls"],
            fmt_value(&a["end"]),
        );
        Some((tag, text))
    }

    /// Change the selection. A firmware must be one this platform's roots measured; another
    /// platform opens the current library from its root and its names file (ps4-abi decision-29 §2b), and
    /// is refused while an edit is not saved.
    pub fn select(&mut self, to: atlas_generate::versions::Selection) -> Result<(), String> {
        if to.platform != self.lib.platform {
            self.select_platform(&to.platform)?;
        }
        if !self.firmwares().contains(&to.firmware) {
            return Err(format!(
                "{} {} is not measured: the roots hold {}",
                to.platform,
                to.firmware,
                self.firmwares().join(", ")
            ));
        }
        self.selection = to;
        Ok(())
    }

    /// Open the current library on `platform`, from `measured/<platform>/` and `names/<platform>/`
    /// (PS4's from the directories the session was opened on).
    pub fn select_platform(&mut self, platform: &str) -> Result<(), String> {
        if !atlas_shared::platforms::is_platform(platform) {
            return Err(format!(
                "{platform} is no platform: one of {}",
                atlas_shared::platforms::PLATFORMS.join(", ")
            ));
        }
        if self.any_dirty() {
            return Err("save first: a platform switch opens another names file".into());
        }
        let Some(c) = self.catalog.as_ref() else {
            return Err("this session has no directory to open another platform from".into());
        };
        let measured = c.base.0.join(platform);
        let names_dir = if platform == atlas_format::conventions::DEFAULT_PLATFORM {
            c.base.1.clone()
        } else {
            c.base.1.join(platform)
        };
        let library = self.lib.name().to_string();
        let path = NamesPath::new(names_dir.join(format!("{library}.yaml")))?;
        let lib = Library::open(path, &measured, &library)
            .map_err(|e| format!("{library} on {platform}: {e}"))?;
        if let Some(c) = self.catalog.as_mut() {
            c.measured_dir = measured;
            c.names_dir = names_dir;
        }
        self.selection = atlas_generate::versions::Selection {
            platform: platform.to_string(),
            firmware: lib.reference.clone(),
            arm: None,
        };
        self.lib = lib;
        self.others.get_mut().clear();
        Ok(())
    }

    /// Which entry of function `nid` an edit changes, for the editor's title: `every version`, or
    /// the `when` of the variant that applies.
    pub fn function_scope(&self, nid: &str) -> String {
        let when = self
            .function_entry(nid)
            .and_then(|i| self.list("functions")[i].get("when"));
        atlas_generate::versions::when_words(when)
    }

    /// `W`: copy the entry of function `nid` that applies now into a `when` variant for the
    /// selection (ps4-abi decision-29 §7). Refused at the declared version with every SDK, where the
    /// unscoped entry applies, and when check refuses the variant.
    pub fn scope_function(&mut self, nid: &str) -> Result<String, Refusal> {
        let when = self.when_to_scope(nid)?;
        let Some(i) = self.function_entry(nid) else {
            return refuse("name the function first: every other choice hangs on its name");
        };
        self.scope_entry("functions", i, when, nid)
    }

    /// `W` on the structure screen: as [`Self::scope_function`], for the structure bound to the
    /// layout `key`, whose gates are its function's (`<library>:<nid>:arg<N>`).
    pub fn scope_structure(&mut self, key: &str) -> Result<String, Refusal> {
        let nid = key.split(':').nth(1).unwrap_or("");
        let when = self.when_to_scope(nid)?;
        let Some(i) = self.structure_entry(key) else {
            return refuse("name the structure first: a variant is of an entry that exists");
        };
        self.scope_entry("structures", i, when, key)
    }

    /// The `when` a variant for the selection carries, at function `nid`'s selected arm; refused at
    /// the declared version with every SDK, where the unscoped entry applies.
    pub(crate) fn when_to_scope(&self, nid: &str) -> Result<Value, Refusal> {
        let arm = self.selected_arm(nid);
        atlas_generate::versions::when_for(&self.selection.firmware, self.lib.declared(), arm)
            .ok_or_else(|| {
                Refusal(format!(
                    "{} is the declared version with every SDK: the unscoped entry is the one \
                     that applies. @ picks another firmware or an arm to scope to",
                    self.selection.tag()
                ))
            })
    }

    /// Entry `i` of `section` copied, whole, into a variant carrying `when`; taken back where a scope
    /// check refuses it. `shown` names the thing where the entry has no name.
    pub(crate) fn scope_entry(
        &mut self,
        section: &str,
        i: usize,
        when: Value,
        shown: &str,
    ) -> Result<String, Refusal> {
        let current = &self.list(section)[i];
        if current.get("when") == Some(&when) {
            return refuse(format!(
                "this entry already is the variant {}",
                atlas_generate::versions::when_words(Some(&when))
            ));
        }
        let mut copy = current.clone();
        if let Some(o) = copy.as_object_mut() {
            o.insert("when".into(), when.clone());
        }
        if section == "structures" {
            // A new version entry has its own identity within this file.
            copy.as_object_mut().expect("a structure").remove("id");
            atlas_choices::structure_id::assign(self.list("structures"), &mut copy);
        }
        let name_key = if section == "functions" {
            "function"
        } else {
            "structure"
        };
        let name = copy[name_key].as_str().unwrap_or(shown).to_string();
        let before = self.lib.names.clone();
        let revision = self.lib.revision;
        let dirty = self.lib.dirty;
        let had: std::collections::BTreeSet<(String, &'static str)> = self
            .lib
            .faults(&self.tools)
            .into_iter()
            .map(|f| (f.at, f.code))
            .collect();
        self.list_mut(section)?.push(copy);
        let new: Vec<Fault> = self
            .lib
            .faults(&self.tools)
            .into_iter()
            .filter(|f| !had.contains(&(f.at.clone(), f.code)))
            .collect();
        // A scope check refuses (atlas_choices::scopes::scope_faults): the variant is taken back.
        if let Some(f) = new.iter().find(|f| SCOPE_CODES.contains(&f.code)) {
            self.lib.names = before;
            self.lib.revision = revision;
            self.lib.dirty = dirty;
            return refuse(format!(
                "no variant {}: check refuses it, {}: {} ({})",
                atlas_generate::versions::when_words(Some(&when)),
                f.at,
                f.code,
                f.message
            ));
        }
        // A copy the version contradicts is kept: it is the entry to edit until it fits there.
        let fit = match new.first() {
            None => "check accepts it".to_string(),
            Some(f) => format!(
                "edit it to fit {}: {} {}",
                self.selection.tag(),
                f.at,
                f.code
            ),
        };
        Ok(format!(
            "{name} · {}: a variant of the entry, written in full · {fit}",
            atlas_generate::versions::when_words(Some(&when))
        ))
    }
}
