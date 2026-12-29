//! Variable reasons are bound to what the current C says of a variable, never to its name alone:
//! `reading_follow.rs` says which variable each is of.
//! Every other key is an identity, a storage, an address or a step, so its reason only needs the
//! function to still have it: [`Has::lost`] is the one rule for what it no longer has.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use atlas_api::{FunctionId, ReadingItem, ReadingOpenStatus as Status, Refusal, StaleReadingOpen};
use atlas_decomp::{c::Pseudo, decomp::TokenKind};
use atlas_format::conventions::address;
use serde_json::{json, Value};

use super::reading::local_key;
use super::reading_follow::{Current, Variables, VARIABLE};
use crate::workbench::{Shown, Workbench};

fn is_step(key: &str) -> bool {
    key.starts_with("step:")
}

/// What a function has that a saved reason can be of and its reading does not list.
#[derive(Default)]
pub(super) struct Has {
    /// See [`locals`].
    pub locals: BTreeSet<String>,
    /// The keys of its form's steps, done or not; `None` where nothing says which it has.
    pub steps: Option<BTreeSet<String>>,
}

impl Has {
    /// Whether what `key` names is gone from the function, `listed` where its reading has the item.
    /// An item is listed settled or not, so one that is not listed is none of the function's.
    fn lost(&self, key: &str, listed: bool) -> bool {
        if is_step(key) {
            return self.steps.as_ref().is_some_and(|s| !s.contains(key));
        }
        atlas_api::can_leave(key) && !listed && !self.locals.contains(key)
    }
}

/// The keys of the steps of the function `shown`, by the path its form is made by: those of every
/// name its image exports it under, since the names share its saved reasons. None for a function
/// no name exports, which has no form; `None` where the names are not measured in this image or
/// have no progress, so nothing says what their forms hold.
pub(super) fn steps(wb: &mut Workbench, shown: &Shown) -> Option<BTreeSet<String>> {
    fn keys(wb: &Workbench, names: &[String]) -> Option<BTreeSet<String>> {
        let mut found = BTreeSet::new();
        for nid in names {
            let entry = wb.function_progress(nid)?;
            let steps = crate::steps::kinds(&wb.session, nid, &entry);
            found.extend(steps.into_iter().map(|(kind, position)| {
                atlas_api::words::step_key_of(super::function::kind_word(kind), position)
            }));
        }
        Some(found)
    }
    let at = wb.shown_address(shown).ok()?;
    let mut names = wb.exports_at(shown, at).ok()?;
    if names.is_empty() {
        return Some(BTreeSet::new());
    }
    let measured = shown.measured(&wb.session).ok()?;
    names.retain(|nid| measured["functions"].get(nid).is_some());
    if names.is_empty() {
        return None;
    }
    // In the declared firmware an image's view keeps the library's records as they are, and which
    // steps a form has is said by its record and its names entry alone. So they are the same with
    // no view of the image, and only another firmware needs one.
    let other = wb.session.selection().firmware != wb.session.declared();
    if !other || wb.session.original_measurement.is_some() {
        return keys(wb, &names);
    }
    let measured = measured.clone();
    let annotations = wb.session.open_edit_annotations(&measured).ok()?;
    wb.editing_image(measured, annotations, |wb| keys(wb, &names).ok_or(()))
        .ok()
}

/// The keys `entries` keep a reason for at `function`, listed by its reading or not.
pub(super) fn saved_keys(entries: &[Value], function: u64) -> impl Iterator<Item = &str> {
    entries
        .iter()
        .filter(move |e| e["function"].as_str().and_then(address) == Some(function))
        .filter_map(|e| e["item"].as_str())
}

/// Whether the file holds a reason of the function shown under a key that `wanted` takes.
fn saved_in_file(
    wb: &Workbench,
    shown: &Shown,
    wanted: impl Fn(&str) -> bool,
) -> Result<bool, Refusal> {
    let measured = shown.measured(&wb.session).map_err(super::unread)?;
    let at = wb.shown_address(shown).map_err(super::unread)?;
    let file = wb
        .session
        .read_annotations_file(measured)
        .map_err(super::unread)?;
    Ok(file.is_some_and(|f| saved_keys(f.list("reading_open"), at).any(wanted)))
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
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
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

    /// Whether it says anything of its variable: the C can give neither part.
    pub(super) fn tells(&self) -> bool {
        self.ty.is_some() || self.first_use.is_some()
    }

    pub(super) fn read(value: &Value) -> Option<Self> {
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
            let key = format!("{VARIABLE}{}", token.text);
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

/// A new reason under `key` refused where the function has nothing it names.
fn present(items: &[ReadingItem], has: &Has, key: &str) -> Result<(), Refusal> {
    let orphan = |i: &ReadingItem| i.stale.as_ref().is_some_and(|s| s.status == Status::Orphan);
    let listed = items.iter().any(|i| i.key == key && !orphan(i));
    if has.lost(key, listed) {
        return Err(gone());
    }
    Ok(())
}

/// Why a new reason is refused where the function has nothing it names, wherever that is found.
pub(super) fn gone() -> Refusal {
    super::refused(
        "the function, with these choices, has no such item: leave this reason out, and remove a \
         saved one with `reason: null`",
    )
}

/// A new reason for the variable `key` refused where the reason saved under that name is stale, or
/// is another variable's whose own name is not free yet.
fn free(variables: &Variables, key: &str) -> Result<(), Refusal> {
    if variables.is_stale(key) {
        return Err(super::refused(
            "this reading key is stale; remove its old reason and re-read the current C before \
             writing a new reason",
        ));
    }
    if variables.is_held(key) {
        return Err(super::refused(
            "the file still keeps another variable's reason under this name, because a stale \
             reason holds that variable's own name: remove the function's stale reasons first",
        ));
    }
    Ok(())
}

/// What reasons are checked against, held while a submission gives one after another: a saved
/// reason changes nothing of the C or of the form. Any other edit makes it be read again.
#[derive(Default)]
struct Held {
    /// The function's items and its [`locals`].
    items: Option<(Vec<ReadingItem>, BTreeSet<String>)>,
    /// The form's steps as shown.
    shown: Option<Vec<atlas_api::Step>>,
    /// See [`steps`].
    steps: Option<Option<BTreeSet<String>>>,
    /// What the saved variable reasons are of, kept as the submission's own reasons change them:
    /// what is left of a group part of the way through is never paired again.
    variables: Option<Variables>,
}

/// Where a submission's [`Held`] is, of the one function it was read for.
#[derive(Default)]
pub(super) struct Reads(RefCell<Option<(FunctionId, Held)>>);

impl Reads {
    /// Run `body`, holding what the reasons it gives `function` are checked against. It is let go
    /// of however `body` ends: a job catches a panic and keeps its application.
    pub(super) fn holding<T>(&self, function: &FunctionId, body: impl FnOnce() -> T) -> T {
        struct LetGo<'a>(&'a Reads);
        impl Drop for LetGo<'_> {
            fn drop(&mut self) {
                self.0 .0.replace(None);
            }
        }
        self.0.replace(Some((function.clone(), Held::default())));
        let _let_go = LetGo(self);
        body()
    }

    /// Something but a reason is written: what was held is of the function before it.
    pub(super) fn forget(&self) {
        if let Some((_, held)) = &mut *self.0.borrow_mut() {
            *held = Held::default();
        }
    }

    /// A reason under `key` was written or removed. That changes an item only where it was stale:
    /// an orphan's goes, and another is judged again.
    pub(super) fn written(&self, key: &str) {
        if let Some((_, held)) = &mut *self.0.borrow_mut() {
            let mut items = held.items.iter().flat_map(|(items, _)| items);
            if items.any(|i| i.key == key && i.stale.is_some()) {
                held.items = None;
            }
        }
    }

    /// The variable reasons of `function` are now as `variables` says.
    fn keep(&self, function: &FunctionId, variables: Variables) {
        if let Some((its, held)) = &mut *self.0.borrow_mut() {
            if its == function {
                held.variables = Some(variables);
            }
        }
    }

    /// What is held of `function`, or `read`, and then held where it is the one reads are held of.
    fn get<T: Clone>(
        &self,
        function: &FunctionId,
        of: impl Fn(&mut Held) -> &mut Option<T>,
        read: impl FnOnce() -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let own = |held: &mut Option<(FunctionId, Held)>, now: Option<T>| {
            let (_, held) = held.as_mut().filter(|(its, _)| its == function)?;
            let kept = of(held);
            if now.is_some() {
                *kept = now;
            }
            kept.clone()
        };
        if let Some(had) = own(&mut self.0.borrow_mut(), None) {
            return Ok(had);
        }
        let now = read()?;
        own(&mut self.0.borrow_mut(), Some(now.clone()));
        Ok(now)
    }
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
            if key.starts_with(VARIABLE) {
                // A C that cannot be read stops no removal: the file's own names are left.
                if let Ok(variables) = self.variables(wb, shown, function) {
                    return Ok(variables.shows(key));
                }
            }
            saved_in_file(wb, shown, |k| k == key)
        })
    }

    /// What the variable reasons saved for `function` are of.
    fn variables(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
    ) -> Result<Variables, Refusal> {
        self.reason_reads.get(
            function,
            |h| &mut h.variables,
            || {
                let read = super::reading::placed(wb, shown, function, None)?;
                Ok(read.1)
            },
        )
    }

    /// `edit` made over what the variable reasons of `function` are of, before and after every
    /// followed one is written under its variable's name, in the file that `function` is edited in.
    fn renaming(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
        mut variables: Variables,
        edit: impl FnOnce(&mut Workbench, &mut Variables) -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        let address = wb.shown_address(shown).map_err(super::unread)?;
        let write = |wb: &mut Workbench, variables: &mut Variables| {
            let names = variables.rename();
            if names.is_empty() {
                return Ok(());
            }
            let mut file = wb
                .session
                .shown_annotations()
                .map_err(|r| super::refused(r.0))?;
            file.rename_reading_open(address, &names)
                .map_err(|r| super::refused(r.0))
        };
        write(wb, &mut variables)?;
        edit(wb, &mut variables)?;
        // A reason removed may have held the name of one that was followed.
        write(wb, &mut variables)?;
        self.reason_reads.keep(function, variables);
        Ok(())
    }

    /// The followed variable reasons of `function`, which an edit changed, written under the names
    /// their variables have now. Where the C cannot be read nothing is followed.
    pub(super) fn write_followed(&self, function: &FunctionId) -> Result<(), Refusal> {
        self.on_edit_shown(function, |wb, shown| {
            if !saved_in_file(wb, shown, |k| k.starts_with(VARIABLE)).unwrap_or(false) {
                return Ok(());
            }
            match self.variables(wb, shown, function) {
                Ok(variables) => self.renaming(wb, shown, function, variables, |_, _| Ok(())),
                Err(_) => Ok(()),
            }
        })
    }

    /// The reason of `item` written, or removed, in the annotations of the function shown.
    pub(super) fn write_reason(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
        item: &str,
        reason: Option<&str>,
        source: Value,
    ) -> Result<(), Refusal> {
        let address = wb.shown_address(shown).map_err(super::unread)?;
        let set = |wb: &mut Workbench, item: &str, reason: Option<&str>, fingerprint| {
            let mut file = wb
                .session
                .shown_annotations()
                .map_err(|r| super::refused(r.0))?;
            file.set_reading_open(address, item, reason, source.clone(), fingerprint)
                .map_err(|r| super::refused(r.0))
        };
        if !item.starts_with(VARIABLE) {
            return set(wb, item, reason, None);
        }
        let variables = match self.variables(wb, shown, function) {
            Ok(variables) => variables,
            // A removal needs no C.
            Err(_) if reason.is_none() => return set(wb, item, None, None),
            Err(why) => return Err(why),
        };
        let fingerprint = match reason {
            Some(_) => {
                let p = wb.decompile(shown).map_err(super::refused)?;
                Some(for_reason(&p, item))
            }
            None => None,
        };
        self.renaming(wb, shown, function, variables, |wb, variables| {
            let gone = match reason {
                Some(_) => variables.replaced(item),
                None => variables.removed(item).into_iter().collect(),
            };
            for key in gone {
                set(wb, &key, None, None)?;
                variables.drop_entry(&key);
            }
            if reason.is_some() {
                set(wb, item, reason, fingerprint)?;
                variables.given(item);
            }
            Ok(())
        })
    }

    /// What the variable reasons of `function` are of once a submission has made its edits, as those
    /// edits left them: a reason it gave is of its variable, and one that was stale and that it left
    /// as it was stays stale, whatever it did to the others of the group. `None` where it is not
    /// known, or where there are none.
    pub(super) fn known_variables(&self, function: &FunctionId) -> Option<Variables> {
        self.on_shown_function(function, |wb, shown| {
            if !saved_in_file(wb, shown, |k| k.starts_with(VARIABLE))? {
                return Ok(None);
            }
            self.variables(wb, shown, function).map(Some)
        })
        .ok()
        .flatten()
    }

    /// The items of `function` and its [`locals`], as it has them now.
    fn items_now(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
    ) -> Result<(Vec<ReadingItem>, BTreeSet<String>), Refusal> {
        self.reason_reads.get(
            function,
            |h| &mut h.items,
            || {
                let reading = super::reading::reading(wb, shown, function)?;
                let p = wb.decompile(shown).map_err(super::refused)?;
                Ok((reading.items, locals(&p)))
            },
        )
    }

    /// The items a reason of `function` can be given for, and the others of its reading.
    pub(super) fn reason_items(&self, function: &FunctionId) -> Result<Vec<ReadingItem>, Refusal> {
        self.on_shown_function(function, |wb, shown| {
            Ok(self.items_now(wb, shown, function)?.0)
        })
    }

    /// The form's steps of `function`.
    pub(super) fn reason_steps(
        &self,
        function: &FunctionId,
    ) -> Result<Vec<atlas_api::Step>, Refusal> {
        self.reason_reads.get(
            function,
            |h| &mut h.shown,
            || {
                use atlas_api::Atlas;
                Ok(self.steps(self.history.revision(), function)?.steps)
            },
        )
    }

    /// The items and the rest `key` is looked for in, as the function has them now. A step is no
    /// item, so the C is not read for one.
    fn now(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
        key: &str,
    ) -> Result<(Vec<ReadingItem>, Has), Refusal> {
        if is_step(key) {
            let steps =
                self.reason_reads
                    .get(function, |h| &mut h.steps, || Ok(steps(wb, shown)))?;
            let has = Has {
                steps,
                ..Has::default()
            };
            return Ok((Vec::new(), has));
        }
        let (items, locals) = self.items_now(wb, shown, function)?;
        let has = Has {
            locals,
            steps: None,
        };
        Ok((items, has))
    }

    /// Whether a new reason can be saved for `key`. Asked where it is applied, after the batch's
    /// earlier edits: one of them may have removed the stale reason (which allows a new one) or
    /// taken away what the key names.
    pub(super) fn check_reason(
        &self,
        wb: &mut Workbench,
        shown: &Shown,
        function: &FunctionId,
        key: &str,
    ) -> Result<(), Refusal> {
        if !atlas_api::can_leave(key) {
            return Ok(());
        }
        let (items, has) = self.now(wb, shown, function, key)?;
        present(&items, &has, key)?;
        if key.starts_with(VARIABLE) {
            // As the write finds them: the followed reasons get their names first.
            let mut variables = self.variables(wb, shown, function)?;
            variables.rename();
            free(&variables, key)?;
        }
        Ok(())
    }

    /// A new reason for `key` refused where `function` has nothing it names.
    pub(super) fn key_present(&self, function: &FunctionId, key: &str) -> Result<(), Refusal> {
        self.on_shown_function(function, |wb, shown| {
            let (items, has) = self.now(wb, shown, function, key)?;
            present(&items, &has, key)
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

/// The one comparison path used by reading, the queue, submission, review and store tests: what
/// each saved reason of `function` says of its `items`, and what each variable reason is of. See
/// [`Variables::paired`]; a submission says with `known` what its own edits left.
pub(super) fn apply(
    items: &mut BTreeMap<String, ReadingItem>,
    entries: &[Value],
    function: u64,
    current: &BTreeMap<String, Fingerprint>,
    has: &Has,
    known: Option<&Variables>,
) -> Variables {
    let listed: BTreeMap<String, Current> = items
        .iter()
        .filter(|(key, _)| key.starts_with(VARIABLE))
        .map(|(key, item)| {
            let print = current.get(key).cloned().unwrap_or_default();
            let open = !item.needs.is_empty();
            (key.clone(), Current { open, print })
        })
        .collect();
    let variables = match known {
        Some(known) => known.clone(),
        None => Variables::paired(entries, function, &listed),
    };
    let mut followed = Vec::new();
    for entry in entries {
        if entry["function"].as_str().and_then(address) != Some(function) {
            continue;
        }
        let Some(key) = entry["item"].as_str().filter(|k| atlas_api::can_leave(k)) else {
            continue;
        };
        let Some(reason) = entry["reason"].as_str() else {
            continue;
        };
        let status = match variables.of(key) {
            Some(Ok(now)) => {
                followed.push((now, entry, reason));
                None
            }
            Some(Err(status)) => Some(*status),
            None => has
                .lost(key, items.contains_key(key))
                .then_some(Status::Orphan),
        };
        if let Some(status) = status {
            let item = items.entry(key.into()).or_insert_with(|| ReadingItem {
                key: key.into(),
                label: atlas_api::words::gone_label(key),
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
    // After the stale ones: a variable can have its own reason and, under its name in the file,
    // the stale reason of another.
    for (now, entry, reason) in followed {
        let backed = atlas_choices::names::backed_parts("reading-open", entry).contains("reason");
        if let Some(item) = items.get_mut(now).filter(|_| backed) {
            item.left_open = Some(reason.into());
        }
    }
    variables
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
        let key = "variable:uVar1";
        let none = Has::default();
        // The C lost the key (an earlier edit of the batch changed it): no reason is written.
        assert!(present(&[], &none, key).is_err());
        // Control: a local the C has under another definition's name is not said to be gone.
        let local = "local:stack:-0x28";
        assert!(present(&[], &none, local).is_err());
        let has = Has {
            locals: BTreeSet::from([local.into()]),
            steps: Some(BTreeSet::from(["step:doc".into()])),
        };
        assert!(present(&[], &has, local).is_ok());
        // A step is looked for among the form's. Control: a form nothing can say loses none.
        assert!(present(&[], &has, "step:doc").is_ok());
        assert!(present(&[], &has, "step:param:3").is_err());
        assert!(present(&[], &none, "step:param:3").is_ok());
        // An item that only shows an orphan is not the function's; a moved reason's key is.
        for (stale, there) in [
            (None, true),
            (Some(Status::Unverified), true),
            (Some(Status::Moved), true),
            (Some(Status::Orphan), false),
        ] {
            assert_eq!(present(&[item(stale)], &none, key).is_ok(), there);
        }
        // What stands under the key: nothing, the variable's own reason, one never verified, and
        // the controls, a stale one and one of another variable whose own name is not free.
        let entry = |key: &str, first_use: Option<&str>| {
            let mut entry = json!({"function":"0x10","item":key,"reason":"Old reason"});
            if let Some(at) = first_use {
                entry["fingerprint"] = json!({"type":"int","first_use":at});
            }
            entry
        };
        let current = [("variable:uVar1", 0x20), ("variable:uVar2", 0x30)].map(|(key, at)| {
            let print = Fingerprint {
                ty: Some("int".into()),
                first_use: Some(at),
            };
            (key.to_string(), Current { open: true, print })
        });
        let current = BTreeMap::from(current);
        for (entries, allowed) in [
            (vec![], true),
            (vec![entry(key, Some("0x20"))], true),
            (vec![entry(key, None)], true),
            (vec![entry(key, Some("0x99"))], false),
            (vec![entry(key, Some("0x30"))], false),
        ] {
            let of = Variables::paired(&entries, 0x10, &current);
            assert_eq!(free(&of, key).is_ok(), allowed, "{entries:?}");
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
            &Has::default(),
            None,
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
            &Has::default(),
            None,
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
            &Has::default(),
            None,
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
            &Has::default(),
            None,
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
            &Has::default(),
            None,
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
            let has = Has {
                locals: locals(p),
                steps: None,
            };
            apply(&mut items, &[entry], 0x10, &fingerprints(p), &has, None);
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
    }

    /// What `reads` answers for `name`'s steps, where a read of them now would find `now`.
    fn steps_of(reads: &Reads, name: &str, now: &str) -> String {
        let function = FunctionId::base("synthetic", name);
        let read = || Ok(Some(BTreeSet::from([now.to_string()])));
        let steps = reads.get(&function, |h| &mut h.steps, read).unwrap();
        steps.unwrap().pop_first().unwrap()
    }

    /// A submission's reads end with it, whether it returns or panics. Control: they are held until
    /// then, so the second read within it is answered by the first.
    #[test]
    fn what_a_submission_holds_is_let_go_of_however_it_ends() {
        let function = FunctionId::base("synthetic", "fn_10");
        for panics in [false, true] {
            let reads = Reads::default();
            let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                reads.holding(&function, || {
                    assert_eq!(steps_of(&reads, "fn_10", "before"), "before");
                    assert_eq!(steps_of(&reads, "fn_10", "after"), "before");
                    if panics {
                        std::panic::resume_unwind(Box::new("a synthetic panic"));
                    }
                })
            }));
            assert_eq!(end.is_err(), panics);
            assert!(reads.0.borrow().is_none(), "panics: {panics}");
            assert_eq!(steps_of(&reads, "fn_10", "after"), "after");
        }
    }

    /// Only the function the reads are held of is answered by them, and another one's read does not
    /// take their place.
    #[test]
    fn what_is_held_is_of_one_function_only() {
        let reads = Reads::default();
        reads.holding(&FunctionId::base("synthetic", "fn_10"), || {
            assert_eq!(steps_of(&reads, "fn_10", "own"), "own");
            assert_eq!(steps_of(&reads, "fn_20", "other"), "other");
            assert_eq!(steps_of(&reads, "fn_10", "again"), "own");
        });
    }

    /// Globals and functions by the reading's items, steps by the form's. Controls: the same key
    /// where the function has what it names, settled or done, and a form nothing can say.
    #[test]
    fn every_kind_of_reason_is_an_orphan_only_once_what_it_names_is_gone() {
        let said = |key: &str, listed: bool, steps: Option<&[&str]>| {
            let mut items = BTreeMap::new();
            if listed {
                let item = ReadingItem {
                    key: key.into(),
                    label: "settled".into(),
                    needs: vec![],
                    left_open: Some("Old reason".into()),
                    stale: None,
                };
                items.insert(key.to_string(), item);
            }
            let has = Has {
                locals: BTreeSet::new(),
                steps: steps.map(|s| s.iter().map(|k| k.to_string()).collect()),
            };
            let entry = json!({"function":"0x10","item":key,"reason":"Old reason"});
            apply(&mut items, &[entry], 0x10, &BTreeMap::new(), &has, None);
            items.remove(key)
        };
        let orphan = |item: Option<ReadingItem>, label: &str| {
            let item = item.expect(label);
            assert_eq!(item.label, label);
            assert!(!item.settled() && item.left_open.is_none());
            let stale = item.stale.unwrap();
            assert_eq!(stale.status, Status::Orphan, "{label}");
            assert_eq!(stale.reason, "Old reason");
        };
        for (key, label) in [("global:0x40", "global 0x40"), ("function:0x40", "fn_40")] {
            orphan(said(key, false, Some(&[])), label);
            let item = said(key, true, Some(&[])).unwrap();
            assert!(item.stale.is_none() && item.left_open.is_some(), "{key}");
        }
        for (key, label) in [("step:param:5", "argument 6"), ("step:doc", "description")] {
            orphan(said(key, false, Some(&["step:param:4"])), label);
            assert_eq!(said(key, false, Some(&[key])), None, "a step is no item");
            assert_eq!(said(key, false, None), None, "{key}: no form was read");
        }
        // A part of a choice is no item once it has a source, so nothing is said of it.
        assert_eq!(said("taken:function:doc", false, Some(&[])), None);
    }
}
