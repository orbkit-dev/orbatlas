//! Variable reasons are bound to what the current C says of a variable, never to its name alone.
//! A local's storage is its identity, so its reason only needs the C to still have it.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_api::{FunctionId, ReadingItem, ReadingOpenStatus as Status, Refusal, StaleReadingOpen};
use atlas_decomp::{c::Pseudo, decomp::TokenKind};
use atlas_format::conventions::address;
use serde_json::{json, Value};

use super::reading::local_key;

fn is_local(key: &str) -> bool {
    key.starts_with("local:")
}

/// The keys `entries` keep a reason for at `function`, listed by its reading or not.
pub(super) fn saved_keys(entries: &[Value], function: u64) -> impl Iterator<Item = &str> {
    entries
        .iter()
        .filter(move |e| e["function"].as_str().and_then(address) == Some(function))
        .filter_map(|e| e["item"].as_str())
}

/// The storage keys of every local the C has, a named range of a slot beside its slot. The items
/// do not say it: definitions that share a name are one item, under the first one's key.
pub(super) fn locals(p: &Pseudo) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for token in p.lines.iter().flat_map(|l| &l.tokens) {
        // A field is no local, whatever a local of its name is.
        let Some(storage) = token.local.as_ref().filter(|_| token.field.is_none()) else {
            continue;
        };
        let storage = super::code::storage(storage);
        found.insert(local_key(&storage, None));
        found.insert(local_key(&storage, token.local_range));
    }
    found
}

/// What the C said of a variable. A part the C does not give (an undeclared `&stack0x...` has no
/// type, an unused declaration no instruction) is absent, in the file too: absence is compared
/// like any other answer, so such a variable can still be left open and is never guessed at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Fingerprint {
    ty: Option<String>,
    first_use: Option<u64>,
}
impl Fingerprint {
    pub(super) fn value(&self) -> Value {
        let mut value = serde_json::Map::new();
        if let Some(ty) = &self.ty {
            value.insert("type".into(), json!(ty));
        }
        if let Some(at) = self.first_use {
            value.insert("first_use".into(), json!(format!("{at:#x}")));
        }
        Value::Object(value)
    }

    fn read(value: &Value) -> Option<Self> {
        let value = value.as_object()?;
        Some(Self {
            ty: match value.get("type") {
                Some(ty) => Some(ty.as_str()?.into()),
                None => None,
            },
            first_use: match value.get("first_use") {
                Some(at) => Some(address(at.as_str()?)?),
                None => None,
            },
        })
    }
}

/// The exact declaration tokens, with whitespace normalized, retain pointer and array spelling.
/// A use/cast is not a declaration. An unknown declarator gives no type, never an invented one.
pub(super) fn fingerprints(p: &Pseudo) -> BTreeMap<String, Fingerprint> {
    let mut found = BTreeMap::<String, Fingerprint>::new();
    for line in &p.lines {
        for (i, token) in line.tokens.iter().enumerate() {
            if !matches!(token.kind, TokenKind::Variable | TokenKind::Parameter)
                || token.local.is_some()
                || token.global.is_some()
                || token.field.is_some()
                || token.text == "NULL"
            {
                continue;
            }
            let key = format!("variable:{}", token.text);
            let print = found.entry(key).or_default();
            if let Some(at) = token.address {
                print.first_use = Some(print.first_use.map_or(at, |a| a.min(at)));
            }
            if token.address.is_some() || !line.addresses.is_empty() {
                continue;
            }
            let prefix = &line.tokens[..i];
            let start = prefix
                .iter()
                .rposition(|t| matches!(t.text.trim(), "(" | "," | ";" | "{"))
                .map_or(0, |i| i + 1);
            let declaration = &prefix[start..];
            if !declaration.iter().any(|t| t.kind == TokenKind::Type)
                || declaration.iter().any(|t| {
                    !matches!(
                        t.kind,
                        TokenKind::Type
                            | TokenKind::Syntax
                            | TokenKind::Operator
                            | TokenKind::Keyword
                    ) || (t.kind == TokenKind::Operator && t.text.trim() != "*")
                })
            {
                continue;
            }
            let mut ty: String = declaration.iter().map(|t| t.text.as_str()).collect();
            // An array suffix belongs to the type, not to the generated identifier.
            let suffix: String = line.tokens[i + 1..]
                .iter()
                .take_while(|t| !matches!(t.text.trim(), ";" | "," | ")"))
                .map(|t| t.text.as_str())
                .collect();
            if !suffix.trim().is_empty() && !suffix.trim().starts_with('[') {
                continue;
            }
            ty.push_str(&suffix);
            let ty = ty.split_whitespace().collect::<Vec<_>>().join(" ");
            if !ty.is_empty() {
                print.ty = Some(ty);
            }
        }
    }
    found
}

pub(super) fn for_reason(p: &Pseudo, key: &str) -> Value {
    fingerprints(p).remove(key).unwrap_or_default().value()
}

/// A new reason under `key` refused where the C has neither the variable nor the local.
pub(super) fn in_c(
    reading: &atlas_api::Reading,
    locals: &BTreeSet<String>,
    key: &str,
) -> Result<(), Refusal> {
    let item = reading.items.iter().find(|i| i.key == key);
    let orphan = |i: &ReadingItem| i.stale.as_ref().is_some_and(|s| s.status == Status::Orphan);
    if item.map_or(!locals.contains(key), orphan) {
        return Err(super::refused(
            "the current C, with these choices, has no such item: give no reason for this key, \
             and remove a saved one with `reason: null`",
        ));
    }
    Ok(())
}

/// Asked where a reason is applied, after the batch's earlier edits: one of them may have removed
/// the stale reason (which allows a new one) or changed the C (which may take the key away).
pub(super) fn check_reason(
    reading: &atlas_api::Reading,
    locals: &BTreeSet<String>,
    key: &str,
    reason: Option<&str>,
) -> Result<(), Refusal> {
    if reason.is_none() {
        return Ok(());
    }
    in_c(reading, locals, key)?;
    let item = reading.items.iter().find(|i| i.key == key);
    if item
        .and_then(|i| i.stale.as_ref())
        .is_some_and(|s| s.status == Status::Moved)
    {
        return Err(super::refused("this reading key is stale; remove its old reason and re-read the current C before writing a new reason"));
    }
    Ok(())
}

/// What a reading says of one function's reasons saved without a fingerprint, or under a key that
/// is gone.
pub(crate) struct Unverified {
    pub function: FunctionId,
    pub address: u64,
    /// The annotations file the session reads for the function.
    pub file: Option<PathBuf>,
    /// The unverified keys, each with the fingerprint an ordinary save gives it now.
    pub in_c: BTreeMap<String, Value>,
    /// The keys the current C does not have.
    pub orphans: BTreeSet<String>,
}

impl super::App {
    /// Whether a reason is saved for `key` of `function`, whatever its reading lists: definitions
    /// that share a name are one item.
    pub(super) fn has_saved_reason(
        &self,
        function: &FunctionId,
        key: &str,
    ) -> Result<bool, Refusal> {
        self.on_shown_function(function, |wb, shown| {
            let measured = shown.measured(&wb.session).map_err(super::unread)?;
            let at = wb.shown_address(shown).map_err(super::unread)?;
            let file = wb
                .session
                .read_annotations_file(measured)
                .map_err(super::unread)?;
            Ok(file.is_some_and(|f| saved_keys(f.list("reading_open"), at).any(|k| k == key)))
        })
    }

    /// A new reason for `key` refused where the C of `function` does not have it.
    pub(super) fn key_in_c(&self, function: &FunctionId, key: &str) -> Result<(), Refusal> {
        self.on_shown_function(function, |wb, shown| {
            let reading = super::reading::reading(wb, shown, function)?;
            let p = wb.decompile(shown).map_err(super::refused)?;
            in_c(&reading, &locals(&p), key)
        })
    }

    /// Whether `library` is measured in the image `image`.
    pub(crate) fn has_image(&self, library: &str, image: &str) -> bool {
        self.on_code(library, |wb| {
            wb.function_measured(&FunctionId::in_image(library, "", image))
                .map(|_| ())
                .map_err(super::missing)
        })
        .is_ok()
    }

    /// The reasons of the function at `address` of `library`'s image `image` a back-fill is about,
    /// as its reading ([`apply`]) says them. Changes nothing.
    pub(crate) fn unverified_reasons(
        &self,
        library: &str,
        image: &str,
        address: u64,
    ) -> Result<Unverified, Refusal> {
        let function = self.function_in_image(library, image, address)?;
        self.on_shown_function(&function, |wb, shown| {
            let reading = super::reading::reading(wb, shown, &function)?;
            let p = wb.decompile(shown).map_err(super::refused)?;
            let measured = shown.measured(&wb.session).map_err(super::unread)?;
            let mut out = Unverified {
                function: function.clone(),
                address: reading.address,
                file: wb.session.annotations_path(measured),
                in_c: BTreeMap::new(),
                orphans: BTreeSet::new(),
            };
            for item in reading.items {
                match item.stale.map(|s| s.status) {
                    Some(Status::Unverified) => {
                        let fingerprint = for_reason(&p, &item.key);
                        out.in_c.insert(item.key, fingerprint);
                    }
                    Some(Status::Orphan) => {
                        out.orphans.insert(item.key);
                    }
                    Some(Status::Moved) | None => {}
                }
            }
            Ok(out)
        })
    }

    /// `found`'s fingerprints written into the annotations file at `path` of `library`, read as
    /// `read`, by the ordinary save; with `dry_run` the save's whole preflight and no write.
    pub(crate) fn fill_fingerprints(
        &mut self,
        library: &str,
        path: &Path,
        read: &str,
        found: &BTreeMap<(u64, String), Value>,
        dry_run: bool,
    ) -> Result<(), Refusal> {
        self.on_code(library, |wb| {
            let refused = |why: String| super::refused(why);
            wb.session
                .fill_fingerprints(path, read, found)
                .map_err(|why| refused(why.to_string()))?;
            if dry_run {
                return match wb.session.preflight_save(&[]).refused.remove(path) {
                    Some(why) => Err(refused(why.to_string())),
                    None => Ok(()),
                };
            }
            // The workbench's save, not the App's: that one also writes external/freebsd-man again.
            for (_, result) in wb.save(&[]).results {
                result.map_err(refused)?;
            }
            Ok(())
        })
    }
}

/// The one comparison path used by reading, the queue, submission, review and store tests.
pub(super) fn apply(
    items: &mut BTreeMap<String, ReadingItem>,
    entries: &[Value],
    function: u64,
    current: &BTreeMap<String, Fingerprint>,
    locals: &BTreeSet<String>,
) {
    for entry in entries {
        if entry["function"].as_str().and_then(address) != Some(function) {
            continue;
        }
        let Some(key) = entry["item"].as_str().filter(|k| atlas_api::is_of_c(k)) else {
            continue;
        };
        let Some(reason) = entry["reason"].as_str() else {
            continue;
        };
        let status = if !items.contains_key(key) && !locals.contains(key) {
            Some(Status::Orphan)
        } else if is_local(key) {
            None
        } else {
            let now = current.get(key).cloned().unwrap_or_default();
            match Fingerprint::read(&entry["fingerprint"]) {
                Some(saved) if saved == now => None,
                Some(_) => Some(Status::Moved),
                None => Some(Status::Unverified),
            }
        };
        if let Some(status) = status {
            let item = items.entry(key.into()).or_insert_with(|| ReadingItem {
                key: key.into(),
                label: key.split_once(':').map_or(key, |(_, name)| name).into(),
                needs: Vec::new(),
                left_open: None,
                stale: None,
            });
            item.left_open = None;
            item.stale = Some(StaleReadingOpen {
                status,
                reason: reason.into(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_decomp::c::{CLine, CToken, Said};

    fn token(kind: TokenKind, text: &str, address: Option<u64>) -> CToken {
        CToken {
            kind,
            text: text.into(),
            address,
            said: None,
            local: None,
            local_range: None,
            temporary: true,
            global: None,
            person: false,
            value: None,
            field: None,
            passed: None,
            reading: None,
            display: None,
        }
    }

    #[test]
    fn fingerprints_use_declarations_pointer_and_array_spelling_and_first_instruction() {
        use TokenKind::{Operator, Syntax, Type, Variable};
        let mut p = Pseudo {
            name: "synthetic".into(),
            address: 0x10,
            said: Said::Guess("synthetic".into()),
            lines: vec![
                CLine {
                    tokens: vec![
                        token(Type, "uint32_t", None),
                        token(Syntax, " ", None),
                        token(Operator, "*", None),
                        token(Variable, "uVar1", None),
                        token(Syntax, "[4]", None),
                        token(Syntax, ";", None),
                    ],
                    ..Default::default()
                },
                CLine {
                    tokens: vec![token(Variable, "uVar1", Some(0x30))],
                    addresses: vec![0x30],
                    ..Default::default()
                },
                CLine {
                    tokens: vec![token(Variable, "uVar1", Some(0x20))],
                    addresses: vec![0x20],
                    ..Default::default()
                },
            ],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let expected = Fingerprint {
            ty: Some("uint32_t *[4]".into()),
            first_use: Some(0x20),
        };
        assert_eq!(fingerprints(&p).get("variable:uVar1"), Some(&expected));
        assert_eq!(for_reason(&p, "variable:uVar1"), expected.value());
        // Control: a later use does not supply the first use's identity.
        p.lines.pop();
        assert_eq!(fingerprints(&p)["variable:uVar1"].first_use, Some(0x30));
        p.lines.pop();
        // A declaration no instruction uses says its type alone: no address is invented.
        assert_eq!(
            for_reason(&p, "variable:uVar1"),
            json!({"type":"uint32_t *[4]"})
        );
        // A use without a declaration says its address alone: no type is invented.
        p.lines[0] = CLine {
            tokens: vec![token(Variable, "uVar1", Some(0x20))],
            addresses: vec![0x20],
            ..Default::default()
        };
        assert_eq!(
            for_reason(&p, "variable:uVar1"),
            json!({"first_use":"0x20"})
        );
        // What is written is what is read back, whichever parts it has.
        for (ty, first_use) in [
            (Some("int"), Some(1)),
            (Some("int"), None),
            (None, Some(1)),
            (None, None),
        ] {
            let print = Fingerprint {
                ty: ty.map(str::to_string),
                first_use,
            };
            assert_eq!(Fingerprint::read(&print.value()), Some(print));
        }
        // Controls: a missing or malformed fingerprint is not an empty one.
        for bad in [
            Value::Null,
            json!({"type": 1}),
            json!({"first_use": "nowhere"}),
        ] {
            assert_eq!(Fingerprint::read(&bad), None, "{bad}");
        }
    }

    #[test]
    fn a_reason_needs_a_key_of_the_current_c_and_no_stale_reason_under_it() {
        let item = |stale: Option<Status>| ReadingItem {
            key: "variable:uVar1".into(),
            label: "uVar1".into(),
            needs: vec![atlas_api::ReadingNeed::Name],
            left_open: None,
            stale: stale.map(|status| StaleReadingOpen {
                status,
                reason: "Old reason".into(),
            }),
        };
        let mut reading = atlas_api::Reading {
            function: atlas_api::FunctionId::base("synthetic", "fn_10"),
            image: "synthetic.sprx".into(),
            address: 0x10,
            items: vec![],
            unlisted_reasons: vec![],
        };
        let key = "variable:uVar1";
        let none = BTreeSet::new();
        // The C lost the key (an earlier edit of the batch changed it): no reason is written.
        assert!(check_reason(&reading, &none, key, Some("New reason")).is_err());
        // Control: a local the C has under another definition's name is not said to be gone.
        let local = "local:stack:-0x28";
        assert!(in_c(&reading, &none, local).is_err());
        assert!(in_c(&reading, &BTreeSet::from([local.into()]), local).is_ok());
        for (stale, allowed) in [
            (None, true),
            (Some(Status::Unverified), true),
            (Some(Status::Moved), false),
            (Some(Status::Orphan), false),
        ] {
            reading.items = vec![item(stale)];
            assert_eq!(
                check_reason(&reading, &none, key, Some("New reason")).is_ok(),
                allowed,
                "{stale:?}"
            );
            assert!(
                check_reason(&reading, &none, key, None).is_ok(),
                "a reason can always be removed: {stale:?}"
            );
        }
    }

    #[test]
    fn addressless_and_settled_variables_cannot_silently_keep_old_reasons() {
        let key = "variable:uVar1";
        let mut items = BTreeMap::from([(
            key.into(),
            ReadingItem {
                key: key.into(),
                label: "uVar1".into(),
                needs: vec![],
                left_open: Some("Old reason".into()),
                stale: None,
            },
        )]);
        let entry = json!({"function":"0x10","item":key,"reason":"Old reason",
            "fingerprint":{"type":"uint32_t","first_use":"0x20"}});
        apply(
            &mut items,
            std::slice::from_ref(&entry),
            0x10,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert_eq!(items[key].stale.as_ref().unwrap().status, Status::Moved);
        assert!(!items[key].settled());
        assert!(items[key].left_open.is_none());
        // Control: exact current evidence restores the same settled row's validity.
        let current = BTreeMap::from([(
            key.into(),
            Fingerprint::read(&entry["fingerprint"]).unwrap(),
        )]);
        items.get_mut(key).unwrap().stale = None;
        apply(
            &mut items,
            std::slice::from_ref(&entry),
            0x10,
            &current,
            &BTreeSet::new(),
        );
        assert!(items[key].stale.is_none());
        assert!(items[key].settled());
        // A variable the C says nothing of is verified by the empty fingerprint its save records,
        // so its function does not come back for ever.
        let mut silent = entry.clone();
        silent["fingerprint"] = json!({});
        apply(
            &mut items,
            &[silent],
            0x10,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(items[key].stale.is_none());
        // Control: without any fingerprint the same entry is unverified.
        let mut legacy = entry.clone();
        legacy.as_object_mut().unwrap().remove("fingerprint");
        apply(
            &mut items,
            &[legacy],
            0x10,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert_eq!(
            items[key].stale.as_ref().unwrap().status,
            Status::Unverified
        );
        items.get_mut(key).unwrap().stale = None;
        // A reason at another function never produces an orphan here.
        apply(
            &mut items,
            &[entry],
            0x11,
            &BTreeMap::new(),
            &BTreeSet::new(),
        );
        assert!(items[key].stale.is_none());
    }

    #[test]
    fn a_local_reason_is_an_orphan_only_where_neither_an_item_nor_the_c_has_its_storage() {
        use atlas_choices::annotations::Storage;
        let slot = Storage::Stack { offset: -0x28 };
        let mut named = token(TokenKind::Variable, "shared_name", Some(0x20));
        named.local = Some(slot);
        named.local_range = Some((0x20, 0x30));
        let mut field = token(TokenKind::Variable, "local_18", Some(0x24));
        field.local = Some(Storage::Stack { offset: -0x18 });
        field.field = Some(("Synthetic".into(), 8));
        let mut p = Pseudo {
            name: "synthetic".into(),
            address: 0x10,
            said: Said::Guess("synthetic".into()),
            lines: vec![CLine {
                tokens: vec![named, field],
                ..Default::default()
            }],
            warnings: vec![],
            annotations: vec![],
            values: vec![],
            folds: vec![],
        };
        let (slot, range) = ("local:stack:-0x28", "local:stack:-0x28:from:0x20:to:0x30");
        let field = "local:stack:-0x18";
        assert_eq!(locals(&p), BTreeSet::from([slot.into(), range.into()]));
        let said = |p: &Pseudo, key: &str, listed: bool| {
            let mut items = BTreeMap::new();
            if listed {
                items.insert(
                    key.to_string(),
                    ReadingItem {
                        key: key.into(),
                        label: "shared_name".into(),
                        needs: vec![],
                        left_open: Some("Old reason".into()),
                        stale: None,
                    },
                );
            }
            let entry = json!({"function":"0x10","item":key,"reason":"Old reason"});
            apply(&mut items, &[entry], 0x10, &fingerprints(p), &locals(p));
            items.remove(key)
        };
        // In the C and not listed: nothing is said of it, and no item is made up.
        assert_eq!(said(&p, slot, false), None);
        assert_eq!(said(&p, range, false), None);
        // Listed: its reason stays as it is, settled item or not, without a fingerprint.
        for key in [slot, field] {
            let item = said(&p, key, true).unwrap();
            assert!(item.stale.is_none() && item.left_open.is_some(), "{item:?}");
        }
        // Another range, a field that has a local's name, and the same keys once the C lost them.
        let gone = |p: &Pseudo, key: &str| {
            let item = said(p, key, false).expect(key);
            assert_eq!(item.stale.unwrap().status, Status::Orphan, "{key}");
            assert_eq!(format!("local:{}", item.label), key);
        };
        gone(&p, "local:stack:-0x28:from:0x40:to:0x50");
        gone(&p, field);
        p.lines[0].tokens[0].local_range = None;
        gone(&p, range);
        assert_eq!(said(&p, slot, false), None);
        p.lines.clear();
        gone(&p, slot);
        // Control: the other kinds of keys are not compared here.
        assert_eq!(said(&p, "function:0x40", false), None);
    }
}
