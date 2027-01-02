// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Whether what a run says it called is an export of the module it names, by what lists the exports
//! of the run's platform: ps4libdoc's dumps for PS4, and for another platform `measured/`'s own
//! reading of the library at the run's firmware, because no outside list of it is pinned
//! (atl-107.120). A PS5 run is never held to PS4's exports.

use atlas_external::known::Known;

use super::*;

/// What lists the exports a run is held to.
pub(super) struct Exports<'a> {
    external: &'a Path,
    /// `measured/`, every platform's.
    measured: &'a Path,
    root: Root,
    /// ps4libdoc's names per library and module.
    known: BTreeMap<(String, String), BTreeMap<String, Known>>,
    /// The NIDs that the library's measurement of the run's firmware exports, per library and module.
    here: BTreeMap<(String, String), BTreeSet<String>>,
}

impl<'a> Exports<'a> {
    pub(super) fn new(external: &'a Path, measured: &'a Path, root: Root) -> Self {
        Exports {
            external,
            measured,
            root,
            known: BTreeMap::new(),
            here: BTreeMap::new(),
        }
    }

    /// The firmwares `function` is known to be an export of `module` on, under `library`:
    /// ps4libdoc's ranges, `None` in it where a list gives the name alone, or the run's own
    /// firmware. An error where it is no export there, for the entry `at` of the record.
    pub(super) fn of(
        &mut self,
        at: &str,
        function: &str,
        library: &str,
        module: &str,
    ) -> Result<Option<String>, String> {
        let id = nid(function);
        let key = (library.to_string(), module.to_string());
        if self.root.platform == DEFAULT_PLATFORM {
            let known = match self.known.get(&key) {
                Some(k) => k,
                None => {
                    let k = atlas_external::known::known_names(library, module, self.external)?;
                    self.known.entry(key).or_insert(k)
                }
            };
            return match known.get(&id).filter(|k| k.name == function) {
                Some(k) => Ok(k.firmware.clone()),
                None => Err(format!(
                    "{at}: {function} ({id}) is not an export of {library} in {module} according \
                     to external/"
                )),
            };
        }
        let here = match self.here.get(&key) {
            Some(h) => h,
            None => {
                let h = self.measured(library, module)?;
                self.here.entry(key).or_insert(h)
            }
        };
        match here.contains(&id) {
            true => Ok(Some(self.root.firmware.to_string())),
            false => Err(format!(
                "{at}: {function} ({id}) is not an export of {library} in {module} according to \
                 measured/{}/{library}/",
                self.root.dir()
            )),
        }
    }

    /// The NIDs that `measured/` has of `library` at the run's firmware, held to be of `module`.
    fn measured(&self, library: &str, module: &str) -> Result<BTreeSet<String>, String> {
        let dir = self.root.dir();
        let shown = format!("measured/{dir}/{library}/");
        let file = atlas_format::layout::file(&self.measured.join(&dir).join(library), "core");
        let text = std::fs::read_to_string(&file).map_err(|e| {
            format!(
                "{}: {e}: a {} run is held to the exports that {shown} has",
                file.display(),
                self.root.platform.to_uppercase()
            )
        })?;
        let doc: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let image = &doc["image"];
        let said = [
            ("platform", self.root.platform),
            ("firmware", self.root.firmware),
            ("source_path", module),
        ];
        if let Some((what, want)) = said.iter().find(|(k, want)| image[*k] != **want) {
            return Err(format!(
                "{shown} is of an image whose {what} is {}, and the run's is {want}",
                image[*what]
            ));
        }
        let functions = doc["functions"].as_object();
        Ok(functions
            .into_iter()
            .flatten()
            .map(|(k, _)| k.clone())
            .collect())
    }
}
