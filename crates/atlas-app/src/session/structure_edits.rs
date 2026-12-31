// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: edits: structures.

use crate::*;

impl Session {
    /// Bind a structure name to the layout measured at `key`. With an extent it starts as one run of
    /// filler over all of it — the honest starting point, which the person then divides; without
    /// one it can only be opaque.
    pub fn name_structure(&mut self, key: &str, name: &str) -> Result<(), Refusal> {
        let name = name.trim();
        if name.is_empty() {
            return refuse("a structure needs a name");
        }
        if let Some(i) = self.structure_entry(key) {
            self.rename_public_structure(i, name)?;
            return Ok(());
        }
        let mut entry = match atlas_choices::reach::largest(&[key], &self.lib.measured) {
            Some((extent, _)) => {
                json!({"structure": name, "measured": key, "fields": [filler(extent)]})
            }
            None => json!({"structure": name, "measured": key, "opaque": true}),
        };
        atlas_choices::structure_id::assign(self.list("structures"), &mut entry);
        let doc = Map::from_iter([("structures".into(), json!([entry.clone()]))]);
        if let Some(fault) = atlas_choices::structure_id::check(&doc).first() {
            return refuse(&fault.message);
        }
        self.list_mut("structures")?.push(entry);
        Ok(())
    }

    pub(crate) fn structure_mut(&mut self, key: &str) -> Result<&mut Map<String, Value>, Refusal> {
        let Some(i) = self.structure_entry(key) else {
            return refuse("name the structure first");
        };
        match self.list_mut("structures")?.get_mut(i) {
            Some(Value::Object(entry)) => Ok(entry),
            _ => refuse("that entry is not an object"),
        }
    }

    /// Opaque drops the fields, which is what opaque means; un-opaque starts again from filler.
    pub fn toggle_opaque(&mut self, key: &str) -> Result<(), Refusal> {
        // The size of every layout it binds, as check takes it (ps4-abi decision-22).
        let extent = self.structure_entry(key).and_then(|i| {
            let keys = names::bound_keys(&self.list("structures")[i]);
            atlas_choices::reach::largest(&keys, &self.lib.measured)
        });
        let entry = self.structure_mut(key)?;
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            let Some((extent, _)) = extent else {
                return refuse(
                    "this layout has no measured extent, so opaque is the only honest declaration",
                );
            };
            entry.remove("opaque");
            entry.insert("fields".into(), json!([filler(extent)]));
        } else {
            entry.remove("fields");
            entry.insert("opaque".into(), json!(true));
            // What gave its size gives it no more: an opaque structure has none.
            unsource(entry, &[json!(atlas_choices::reach::SIZE)]);
        }
        Ok(())
    }

    /// The structure bound to `key` is `size` bytes, by the length the library hands on with its
    /// pointer, which `source` cites (atl-107.95): laid out from filler to there where it has no
    /// fields, and after its last field where they end before. Refused, naming the edit's field,
    /// where the code does not say so ([`atlas_choices::reach::cited_size`]).
    pub fn size_structure(
        &mut self,
        key: &str,
        size: u64,
        source: Value,
    ) -> Result<(), crate::source_form::FieldRefusal> {
        use crate::source_form::FieldRefusal;
        use atlas_format::measured::StructureRecord as _;
        let Some(i) = self.structure_entry(key) else {
            return Err(FieldRefusal::on("layout", "name the structure first"));
        };
        let mut entry = self.list("structures")[i].clone();
        let Some(map) = entry.as_object_mut() else {
            return Err(FieldRefusal::on("layout", "that entry is not an object"));
        };
        put_source(map, source);
        let measured = &self.lib.measured["structures"];
        let records: Vec<(&str, atlas_format::measured::Structure)> = names::bound_keys(&entry)
            .into_iter()
            .map(|k| (k, measured[k].structure().into_owned()))
            .collect();
        match atlas_choices::reach::cited_size(&entry, &records) {
            Some(Ok((_, extent))) if extent.bytes != size => {
                return Err(FieldRefusal::on(
                    "size",
                    format!(
                        "the library hands on {:#x} ({}) with the pointer at the cited \
                         instruction, not {size}",
                        extent.bytes, extent.bytes
                    ),
                ))
            }
            Some(Ok(_)) => {}
            Some(Err(why)) => return Err(FieldRefusal::on("source", why)),
            None => return Err(FieldRefusal::on("source", "a size needs a source")),
        }
        let sizes = names::constant_set_sizes(&self.lib.names);
        let end = match entry["fields"].as_array().map(Vec::is_empty) {
            None | Some(true) => Some(0),
            Some(false) => atlas_choices::reach::fields_end(&entry, &sizes),
        };
        let Some(end) = end.filter(|end| *end <= size) else {
            return Err(FieldRefusal::on(
                "size",
                format!("the structure's fields do not end within {size} bytes: change them first"),
            ));
        };
        let map = entry.as_object_mut().expect("held above");
        map.remove("opaque");
        let fields = map.entry("fields").or_insert_with(|| json!([]));
        if let Some(fields) = fields.as_array_mut().filter(|_| end < size) {
            let fact = format!("the number the library hands on with the pointer, {size} bytes");
            fields.push(crate::layouts::filler(end, size - end, fact));
        }
        match self.list_mut("structures").map(|list| list.get_mut(i)) {
            Ok(Some(slot)) => *slot = entry,
            _ => return Err(FieldRefusal::on("layout", "no such structure")),
        }
        self.lib.touch();
        Ok(())
    }

    /// Mark the structure bound to `key` ready, or unmark it (ps4-abi ABI-104): the person's judgement.
    pub fn toggle_structure_ready(&mut self, key: &str) -> Result<(), Refusal> {
        toggle(self.structure_mut(key)?, "ready");
        Ok(())
    }

    pub fn toggle_structure_unsure(&mut self, key: &str) -> Result<(), Refusal> {
        toggle(self.structure_mut(key)?, "unsure");
        Ok(())
    }

    pub fn add_field(&mut self, key: &str) -> Result<(), Refusal> {
        let entry = self.structure_mut(key)?;
        let fields = entry.entry("fields").or_insert_with(|| json!([]));
        let none = std::collections::BTreeMap::<String, u64>::new();
        let end = fields.as_array().into_iter().flatten().fold(0, |end, f| {
            let size = f["type"]
                .as_str()
                .and_then(|t| atlas_shared::types::type_size(t, &none))
                .unwrap_or(0);
            end.max(f["offset"].as_u64().unwrap_or(0) + size)
        });
        if let Some(list) = fields.as_array_mut() {
            // Named by its offset alone, which the layout's measurement backs; the placeholder
            // type needs a source once a person sets it (ps4-abi decision-18).
            list.push(
                json!({"offset": end, "name": format!("field{end}"), "type": "uint8_t[1]",
                             "sources": [{"for": ["name"], "kind": "measurement",
                                          "fact": format!("the offset, {end}")}]}),
            );
        }
        Ok(())
    }

    /// Field `i` of the structure bound to `key` removed; refused where it has none.
    pub fn remove_field(&mut self, key: &str, i: usize) -> Result<(), Refusal> {
        match self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(Value::as_array_mut)
        {
            Some(list) if i < list.len() => {
                list.remove(i);
                Ok(())
            }
            _ => refuse(format!("the structure has no field {i}")),
        }
    }

    pub fn set_field(
        &mut self,
        key: &str,
        i: usize,
        part: Part,
        text: &str,
    ) -> Result<(), Refusal> {
        let value = match part {
            Part::Name => json!(text.trim()),
            Part::Type => json!(text.trim()),
            Part::Offset => match parse_offset(text) {
                Some(n) => json!(n),
                None => return refuse(format!("{text:?} is not an offset")),
            },
        };
        let key_name = match part {
            Part::Name => "name",
            Part::Type => "type",
            Part::Offset => "offset",
        };
        let field = self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(|f| f.get_mut(i))
            .and_then(Value::as_object_mut);
        match field {
            Some(field) => {
                field.insert(key_name.into(), value);
                if key_name != "offset" {
                    unsource(field, &[json!(key_name)]);
                }
                Ok(())
            }
            None => refuse("no such field"),
        }
    }

    /// The fields of the structure bound to `key`, all at once: what a split, a merge or a taken type
    /// on the structure screen writes (ps4-abi ABI-68). Nothing here checks them; `check` does, on save.
    pub fn replace_fields(&mut self, key: &str, fields: Vec<Value>) -> Result<(), Refusal> {
        let entry = self.structure_mut(key)?;
        if entry.get("opaque") == Some(&Value::Bool(true)) {
            return refuse("an opaque structure has no fields: o makes it complete first");
        }
        entry.insert("fields".into(), Value::Array(fields));
        self.lib.touch();
        Ok(())
    }

    /// The definition of the structure bound to `key` the generator would write now, part by part,
    /// or why there is none (ps4-abi doc-5 §7.3): the generator's own code.
    pub fn structure_definition(
        &self,
        key: &str,
    ) -> Result<atlas_generate::generate::Declaration, String> {
        let i = self
            .structure_entry(key)
            .ok_or("no structure is bound to this layout")?;
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        atlas_generate::generate::structure_definition(&self.lib.names, name)
    }

    /// The block the header will carry for the structure bound to `key`, every `_Static_assert`
    /// with it, or why it carries none: the generator's own code (ps4-abi doc-5 §7.3).
    pub fn structure_block(&self, key: &str) -> Result<Vec<String>, String> {
        let i = self
            .structure_entry(key)
            .ok_or("no structure is bound to this layout")?;
        let name = self.list("structures")[i]["structure"]
            .as_str()
            .unwrap_or("");
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        atlas_generate::generate::structure_block(
            &self.lib.measured,
            &self.lib.names,
            name,
            &atlas_generate::generate::names_input(names_dir, self.library()),
        )
    }

    pub fn toggle_field_unsure(&mut self, key: &str, i: usize) -> Result<(), Refusal> {
        let field = self
            .structure_mut(key)?
            .get_mut("fields")
            .and_then(|f| f.get_mut(i))
            .and_then(Value::as_object_mut);
        match field {
            Some(field) => {
                toggle(field, "unsure");
                Ok(())
            }
            None => refuse("no such field"),
        }
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn field_edit_drops_from_with_unchanged_structure_control() {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        let text = names::write(
            json!({"schema":names::SCHEMA,"library":"libSynthetic",
                "structures":[{"id":"str_e6975d845a60a5e208db9cd388232b9970509363ba1e1231bcc636af23d1db90", "structure":"Legacy","measured":"layout","from":"ps4",
                    "fields":[{"offset":0,"name":"word","type":"int32_t"}]}]
            })
            .as_object()
            .unwrap(),
            "",
        );
        for changed in [false, true] {
            let mut session = Session::from_parts(
                NamesPath::new(root.join("names/libSynthetic.yaml")).unwrap(),
                json!({"library":"libSynthetic","functions":{},"structures":{}}),
                Some(&text),
            )
            .unwrap();
            let before = session.names().clone();
            if changed {
                session
                    .set_field("layout", 0, Part::Name, "corrected")
                    .unwrap();
            } else {
                // A judgement-only edit preserves the take's origin.
                session.toggle_structure_ready("layout").unwrap();
            }
            assert!(session.names()["structures"][0].get("id").is_some());
            session.settle_takes(&before);
            assert_eq!(
                session.names()["structures"][0].get("from").is_none(),
                changed
            );
        }
    }

    #[test]
    fn names_structure_edit_allocates_id_and_rename_keeps_fields_references_and_comments() {
        let temp = atlas_testkit::temp::TempDir::new().unwrap();
        let path = NamesPath::new(temp.join("names/libSynthetic.yaml")).unwrap();
        let mut session = Session::from_parts(
            path,
            json!({"library":"libSynthetic", "functions":{}, "structures":{}}),
            None,
        )
        .unwrap();
        session
            .name_structure("synthetic-layout", "Before")
            .unwrap();
        session.set_source("synthetic-layout", Sourced::Structure,
            json!({"for":["structure"], "kind":"reading", "image":"libSynthetic.sprx", "at":"0x10"})).unwrap();
        assert_eq!(session.save_check().unwrap(), []);
        let original_id = session.list("structures")[0]["id"].clone();
        assert!(atlas_choices::structure_id::check(session.names()).is_empty());
        let mut missing = session.names().clone();
        missing["structures"][0]
            .as_object_mut()
            .unwrap()
            .remove("id");
        assert_eq!(
            atlas_choices::structure_id::check(&missing)[0].code,
            "missing-structure-id"
        );
        let saved = session.lib.names.clone();
        session.lib.names = missing;
        let refused = session.save_check().unwrap();
        assert!(refused.iter().any(|f| f.code == "missing-structure-id"
            && f.message.contains("Before")
            && f.message.contains("atlas-cli migrate-structure-ids <file>")));
        session.lib.names = saved;
        session.lib.names["structures"][0]["fields"] =
            json!([{"offset":0,"name":"next","type":"struct Before *"}]);
        session.lib.names.insert("functions".into(), json!([{"function":"synthetic", "returns":"Before *", "params":[{"name":"p","type":"Before *"}]}]));
        session.lib.names.insert(
            "bindings".into(),
            json!([{"set":"Synthetic", "structure":"Before", "field":0}]),
        );
        let text = names::write(session.names(), "").replacen(
            "  fields:",
            "  # Keep the field comment\n  fields:",
            1,
        );
        let (doc, comments) = names::read_commented(&text).unwrap();
        session.lib.names = doc;
        session.lib.comments = comments;
        session.name_structure("synthetic-layout", "After").unwrap();
        let entry = &session.list("structures")[0];
        assert_eq!(entry["id"], original_id);
        assert_eq!(entry["fields"][0]["name"], "next");
        assert_eq!(entry["fields"][0]["type"], "struct After *");
        assert_eq!(session.names()["functions"][0]["returns"], "After *");
        assert_eq!(
            session.names()["functions"][0]["params"][0]["type"],
            "After *"
        );
        assert_eq!(session.names()["bindings"][0]["structure"], "After");
        let written = names::write_commented(session.names(), "", &session.lib.comments);
        assert!(written.contains("# Keep the field comment"));
        assert!(!written.contains(names::MOVED));
        session.name_structure("other-layout", "Distinct").unwrap();
        assert_ne!(session.list("structures")[1]["id"], original_id);
    }
}
