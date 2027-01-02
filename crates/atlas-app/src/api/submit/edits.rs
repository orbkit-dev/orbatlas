//! A batch's edits applied to the trial. A local's edit is resolved against the C the batch's
//! other edits give, wherever the batch holds it. Of the edits of one choice ([`choice::same`])
//! the last one listed holds, however long the ones before it wait, and a structure is renamed or
//! deleted only after the types listed before that which name it.
use super::choice::Renames;
use super::*;

/// One edit of the batch and where it is in it.
pub(super) struct Leaf<'a> {
    pub(super) path: Vec<usize>,
    pub(super) edit: &'a Edit,
    /// The structures it renames or deletes, as far as is known: see [`choice::renames`].
    renames: Renames,
    /// Of a structure it makes, the ranges the batch's instances lay it over (atl-107.48).
    over: Vec<(u64, u64)>,
}

/// The ranges the instances of `leaves` lay the structure `edit` makes over; none for another edit.
fn laid_over(edit: &Edit, leaves: &[Leaf]) -> Vec<(u64, u64)> {
    let Edit::ImageStructure { name, size, .. } = edit else {
        return Vec::new();
    };
    leaves
        .iter()
        .filter_map(|leaf| match leaf.edit {
            Edit::GlobalInstance {
                at,
                structure,
                count,
                name: instance,
                ..
            } if !instance.trim().is_empty()
                && atlas_choices::annotations::type_name(structure) == name.trim() =>
            {
                Some((*at, at.saturating_add(size.saturating_mul(*count))))
            }
            _ => None,
        })
        .collect()
}

/// When an edit is first tried, unless an earlier one of its choice still waits.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    /// A reason is given to what is open, and keeps its meaning once another edit settles that. One
    /// for what only another edit gives the function waits for it.
    Reason,
    /// A prototype, a type or a global can give the C another local: these come before locals.
    Other,
    /// One value of a merged variable: a name for the variable itself leaves nothing merged.
    Value,
    /// The other choices of locals, each of which can give the C the next one's key.
    Local,
    /// A variable's key means what the resulting C says it means, as its preview shows it, so
    /// those reasons come after every other edit.
    VariableReason,
}

fn stage(edit: &Edit) -> Stage {
    match edit {
        Edit::ReadingOpen { item, .. } if item.starts_with("variable:") => Stage::VariableReason,
        Edit::ReadingOpen { .. } => Stage::Reason,
        Edit::Value { .. } => Stage::Value,
        Edit::SplitLocal { .. } | Edit::Local(_) => Stage::Local,
        _ => Stage::Other,
    }
}

/// The order the edits are first tried in. The choices of locals go by the storage they name: the C
/// declares locals in an order that follows the one they were chosen in, so without this two orders
/// of one batch show, and are checked against, two C's that differ in the order of declarations.
fn in_tried_order(edits: &mut [Leaf]) {
    let values: Vec<_> = edits
        .iter()
        .filter_map(|leaf| match leaf.edit {
            Edit::Value { storage, .. } => Some(storage),
            _ => None,
        })
        .collect();
    edits.sort_by_key(|leaf| {
        let stage = match leaf.edit {
            // A split of a value the batch names too: the name may have to wait for the split, and
            // both have to come before the variable's own name.
            Edit::SplitLocal { parts, .. }
                if parts.iter().any(|p| values.contains(&&p.storage)) =>
            {
                Stage::Value
            }
            edit => stage(edit),
        };
        let storages: Vec<&atlas_api::Storage> = match leaf.edit {
            Edit::Value { storage, .. } => vec![storage],
            Edit::Local(local) => vec![&local.local.storage],
            Edit::SplitLocal { parts, .. } => parts.iter().map(|p| &p.storage).collect(),
            _ => Vec::new(),
        };
        (stage, storages)
    });
}

/// What applying the edits of a batch said, in the batch's order.
#[derive(Default)]
pub(super) struct Said {
    pub(super) messages: Vec<String>,
    pub(super) issues: Vec<SubmitIssue>,
    /// Targets the final C does not refer to: they help repair a refused batch and decide nothing.
    pub(super) hints: Vec<SubmitIssue>,
    /// What to say of each reason the batch saved if the function, with all its edits, has lost
    /// what the reason's key names.
    pub(super) reasons: std::collections::BTreeMap<String, SubmitIssue>,
    /// What the function's variable reasons are of, as the batch leaves them.
    pub(super) variables: Option<super::super::reading_follow::Variables>,
}

/// The later edit an edit was given up for: its path, and whether it changes the same choice.
type Before = Option<(Vec<usize>, bool)>;

/// One try of an edit: what it said, or its refusal and the sources to show with it. A refused
/// one leaves the trial as it was.
type Tried = Result<Vec<String>, (Refusal, Vec<Source>)>;

/// An edit that never applied, its last refusal with the sources to show, and the later edit.
type Refused<'a> = (Leaf<'a>, Refusal, Vec<Source>, Before);

impl Leaf<'_> {
    /// Whether it is listed before `other` and `other` has to wait for it ([`choice::holds`]).
    fn holds(&self, other: &Leaf) -> bool {
        self.path < other.path
            && choice::holds((self.edit, &self.renames), (other.edit, &other.renames))
    }
}

/// An edit not applied yet, and its last refusal once it was tried.
type Waiting<'a> = (Leaf<'a>, Option<(Refusal, Vec<Source>)>);

/// Whether an edit listed before the one at `i` still waits, and that one with it.
fn held(waiting: &[Waiting], i: usize) -> bool {
    waiting.iter().any(|(first, _)| first.holds(&waiting[i].0))
}

impl App {
    pub(super) fn submit_edits(
        &self,
        function: &FunctionId,
        model: &str,
        batch: &Edit,
    ) -> Result<Said, Refusal> {
        self.reason_reads
            .holding(function, || self.apply_edits(function, model, batch))
    }

    fn apply_edits(
        &self,
        function: &FunctionId,
        model: &str,
        batch: &Edit,
    ) -> Result<Said, Refusal> {
        let mut said = Said::default();
        let mut found = Vec::new();
        leaves(batch, &mut Vec::new(), &mut found, &mut said.issues);
        let over: Vec<_> = found.iter().map(|l| laid_over(l.edit, &found)).collect();
        for (leaf, over) in found.iter_mut().zip(over) {
            leaf.over = over;
        }
        let laid: std::collections::BTreeSet<String> = found
            .iter()
            .filter(|leaf| !leaf.over.is_empty())
            .filter_map(|leaf| match leaf.edit {
                Edit::ImageStructure { name, .. } => Some(name.trim().to_string()),
                _ => None,
            })
            .collect();
        let (mut edits, mut last) = (Vec::new(), Vec::new());
        let given: Vec<_> = found
            .iter()
            .filter_map(|leaf| match leaf.edit {
                Edit::ReadingOpen {
                    item,
                    reason: Some(_),
                    ..
                } => Some((leaf.path.clone(), leaf.edit, item)),
                _ => None,
            })
            .collect();
        for leaf in found {
            let mut refused = not_allowed(&leaf, function, model)?;
            if let Edit::ConstantOwn { set, .. } | Edit::ConstantMake { set, .. } = leaf.edit {
                let taken = self.submit_set_name(function, set)?;
                let issue = |why| edit_issue(&leaf.path, leaf.edit, why, None);
                refused.extend(taken.into_iter().map(issue));
            }
            if !refused.is_empty() {
                said.issues.extend(refused);
            } else if stage(leaf.edit) == Stage::VariableReason {
                last.push(leaf);
            } else {
                edits.push(leaf);
            }
        }
        in_tried_order(&mut edits);
        let mut messages = Vec::new();
        let mut targets = Vec::new();
        for (group, reasons) in [(edits, false), (last, true)] {
            if reasons {
                // The other edits are made, so this is the C the variables' keys are of.
                self.write_followed(function)?;
            }
            let refused = self.apply_waiting(function, group, &mut messages, &mut targets)?;
            let alone = refused.len() == 1 && said.issues.is_empty();
            for (leaf, mut why, sources, before) in refused {
                if let (Stage::Value | Stage::Local, Refusal::NotFound { why }) =
                    (stage(leaf.edit), &mut why)
                {
                    why.push_str(&match before {
                        // The later one may be what gives the C the key.
                        Some((path, true)) => {
                            format!(", before the edit at {path:?}, which changes the same choice")
                        }
                        Some((path, false)) => format!(
                            ", before the edit at {path:?}, which has to come after it for a \
                             structure its type names"
                        ),
                        None if alone => ", with the batch's other edits made".into(),
                        None => ", with the batch's other edits made but the refused ones".into(),
                    });
                }
                said.refuse(&leaf, why, sources);
                targets.push(leaf);
            }
        }
        // Diagnostic only: acceptance is decided by the final difference, never by these. A
        // structure the batch makes and lays needs no reference, nor does a change of it.
        let theirs = |leaf: &&Leaf| match leaf.edit {
            Edit::Restructure { structure, .. } => !laid.contains(structure),
            _ => leaf.over.is_empty(),
        };
        for leaf in targets.iter().filter(theirs) {
            if let Err(refusal) = self.submit_target(function, leaf.edit) {
                said.hints
                    .push(edit_issue(&leaf.path, leaf.edit, refusal, None));
            }
        }
        said.variables = self.known_variables(function);
        messages.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, edit, item) in given {
            if messages.iter().any(|(applied, _)| *applied == path) {
                let issue = edit_issue(&path, edit, reading_open::gone(), None);
                said.reasons.insert(item.clone(), issue);
            }
        }
        said.messages = messages.into_iter().flat_map(|(_, m)| m).collect();
        for issues in [&mut said.issues, &mut said.hints] {
            issues.sort_by(|a, b| place(a).cmp(place(b)));
        }
        Ok(said)
    }

    /// Apply `waiting` in its order and give back what stays refused. A refused edit waits and is
    /// tried again on the C the others give, until a whole pass applies none; an edit waits too
    /// while one listed before it that holds it back does ([`choice::holds`]). A waiting reason is
    /// tried again after each edit, so it is given to what one opens before the next settles it. A
    /// try reads the C the edits applied so far give, which the next edit reads too, so a second
    /// one is no second decompilation.
    fn apply_waiting<'a>(
        &self,
        function: &FunctionId,
        waiting: Vec<Leaf<'a>>,
        messages: &mut Vec<(Vec<usize>, Vec<String>)>,
        targets: &mut Vec<Leaf<'a>>,
    ) -> Result<Vec<Refused<'a>>, Refusal> {
        let mut waiting: Vec<Waiting> = waiting.into_iter().map(|leaf| (leaf, None)).collect();
        let mut out = Vec::new();
        loop {
            let mut applied = false;
            let mut i = 0;
            // Where to go on once the reasons an edit may have given their items are tried again,
            // before a later edit settles those.
            let mut after = None;
            while i < waiting.len() {
                if after.is_some() && stage(waiting[i].0.edit) != Stage::Reason {
                    i = after.take().expect("just seen");
                    continue;
                }
                if held(&waiting, i) {
                    i += 1;
                    continue;
                }
                let edit = waiting[i].0.edit;
                // What an edit renames may be known only once it is made, and an edit that gives
                // a type of the old name may still wait.
                let typed = waiting.iter().any(|(first, _)| {
                    first.path < waiting[i].0.path && choice::gives_a_type(first.edit)
                });
                let there = typed
                    .then(|| -> Result<_, Refusal> {
                        let point =
                            self.on(&function.library, |wb| Ok(wb.session.trial_point()))?;
                        Ok((point, self.submit_structures(function)?))
                    })
                    .transpose()?;
                let (done, target) = self.try_edit(function, edit, &waiting[i].0.over)?;
                if let (Ok(_), Some((point, structures))) = (&done, there) {
                    let after = self.submit_structures(function)?;
                    waiting[i].0.renames = Renames {
                        gone: structures.difference(&after).cloned().collect(),
                        made: after.difference(&structures).cloned().collect(),
                    };
                    if held(&waiting, i) {
                        self.on(&function.library, |wb| {
                            wb.session.back_to(point).map_err(refused)
                        })?;
                        i += 1;
                        continue;
                    }
                }
                match done {
                    Ok(message) => {
                        let (leaf, _) = waiting.remove(i);
                        messages.push((leaf.path.clone(), message));
                        let first = waiting.first().map(|(leaf, _)| stage(leaf.edit));
                        if stage(leaf.edit) == Stage::Reason {
                            after = after.map(|at: usize| at - 1);
                        } else if first == Some(Stage::Reason) {
                            after = Some(i);
                            i = 0;
                        }
                        if !target {
                            targets.push(leaf);
                        }
                        applied = true;
                    }
                    Err(why) => {
                        waiting[i].1 = Some(why);
                        i += 1;
                    }
                }
            }
            if applied {
                continue;
            }
            // Nothing applies any more, so the batch is refused. An edit others wait for is given
            // up, never to be applied after them, and they are tried for what they say.
            let later = (0..waiting.len()).find(|i| {
                let leaf = &waiting[*i].0;
                !held(&waiting, *i) && waiting.iter().any(|(later, _)| leaf.holds(later))
            });
            let Some(i) = later else {
                break;
            };
            let (leaf, why) = waiting.remove(i);
            let (why, sources) = why.expect("a refused edit");
            let later = waiting
                .iter()
                .find(|(later, _)| leaf.holds(later))
                .map(|(later, _)| (later.path.clone(), choice::same(leaf.edit, later.edit)));
            out.push((leaf, why, sources, later));
        }
        out.extend(waiting.into_iter().map(|(leaf, why)| {
            let (why, sources) = why.expect("an edit no other holds back was tried");
            (leaf, why, sources, None)
        }));
        Ok(out)
    }

    /// Try `edit` on the trial as it stands, and whether its target was there before it.
    fn try_edit(
        &self,
        function: &FunctionId,
        edit: &Edit,
        over: &[(u64, u64)],
    ) -> Result<(Tried, bool), Refusal> {
        let kept = self.on(&function.library, |wb| {
            Ok(constants::with_what_is_kept(edit, wb.session.names()))
        })?;
        let edit = kept.as_ref().unwrap_or(edit);
        // A type this submission makes is referred to once it is assigned, later in the batch.
        let target = !matches!(edit, Edit::ImageStructure { .. })
            && self.submit_target(function, edit).is_ok();
        let requests = match self.requests_in(edit, Some(function)) {
            Ok(requests) if !requests.is_empty() => requests,
            Ok(_) => {
                let why = refused("a submission cannot save, discard, undo or redo");
                return Ok((Err((why, Vec::new())), target));
            }
            Err(why) if matches!(edit, Edit::ConstantOwn { .. }) => {
                let sources = cited(edit, &why)?;
                return Ok((Err((why, sources)), target));
            }
            Err(why) => return Ok((Err((why, Vec::new())), target)),
        };
        let point = self.on(&function.library, |wb| Ok(wb.session.trial_point()))?;
        let sets = || {
            self.on(&function.library, |wb| {
                Ok(wb.session.names().get("constants").cloned())
            })
        };
        let had = match edit {
            Edit::ConstantValue { .. } => Some(sets()?),
            _ => None,
        };
        let mut messages = Vec::new();
        for request in &requests {
            let lay = |over: Vec<(u64, u64)>| {
                self.on(&function.library, |wb| {
                    wb.structure_over = over;
                    Ok(())
                })
            };
            if !over.is_empty() {
                lay(over.to_vec())?;
            }
            let applied = self.run(request);
            if !over.is_empty() {
                lay(Vec::new())?;
            }
            self.reads.borrow_mut().take();
            match applied {
                Ok(message) => messages.push(message),
                Err(why) => {
                    self.on(&function.library, |wb| {
                        wb.session.back_to(point).map_err(refused)
                    })?;
                    return Ok((Err((why.clone(), cited(edit, &why)?)), target));
                }
            }
        }
        if let (Edit::ConstantValue { set, name, .. }, Some(had)) = (edit, had) {
            if sets()? == had {
                let why = refused(format!(
                    "{name} of the set {set} is there already with this number and this source: \
                     the edit changes nothing. Leave it out"
                ));
                return Ok((Err((why, Vec::new())), target));
            }
        }
        Ok((Ok(messages), target))
    }
}

impl Said {
    fn refuse(&mut self, leaf: &Leaf, why: Refusal, sources: Vec<Source>) {
        if sources.is_empty() {
            self.issues
                .push(edit_issue(&leaf.path, leaf.edit, why, None));
            return;
        }
        for source in sources {
            self.issues
                .push(edit_issue(&leaf.path, leaf.edit, why.clone(), Some(source)));
        }
    }
}

/// The sources to show with why `edit` was refused. A set made whole has one for each value, and
/// its refusal is one: of a row, shown with that row's source, or of none of them.
fn cited(edit: &Edit, why: &Refusal) -> Result<Vec<Source>, Refusal> {
    let Edit::ConstantOwn { rows, .. } = edit else {
        return sources(edit);
    };
    let field = match why {
        Refusal::Refused { field, .. } => field.as_deref().unwrap_or(""),
        _ => "",
    };
    let row = field
        .strip_prefix("rows[")
        .and_then(|rest| rest.split_once(']')?.0.parse::<usize>().ok());
    let source = row.and_then(|row| {
        let row = rows.get(row)?;
        if field.ends_with(".name_source") {
            row.name_source.clone()
        } else {
            row.source.clone()
        }
    });
    Ok(source.into_iter().collect())
}

/// Whether `edit` takes the name of a value from `source`.
fn names_by(edit: &Edit, source: &Source) -> bool {
    match edit {
        Edit::ConstantValue { name_source, .. } => name_source.as_ref() == Some(source),
        Edit::ConstantOwn { rows, .. } => {
            let mut taken = rows.iter().filter_map(|r| r.name_source.as_ref());
            taken.any(|s| s == source)
        }
        _ => false,
    }
}

fn place(issue: &SubmitIssue) -> &[usize] {
    match &issue.item {
        SubmitItem::Edit { path, .. } => path,
        _ => &[],
    }
}

pub(super) fn leaves<'a>(
    edit: &'a Edit,
    path: &mut Vec<usize>,
    out: &mut Vec<Leaf<'a>>,
    issues: &mut Vec<SubmitIssue>,
) {
    let Edit::Batch { edits } = edit else {
        out.push(Leaf {
            path: path.clone(),
            edit,
            renames: choice::renames(edit),
            over: Vec::new(),
        });
        return;
    };
    if edits.is_empty() {
        issues.push(edit_issue(path, edit, refused("an edit of nothing"), None));
    }
    for (index, edit) in edits.iter().enumerate() {
        path.push(index);
        leaves(edit, path, out, issues);
        path.pop();
    }
}

/// Why a model may not submit the edit at all, whatever the C.
fn not_allowed(
    leaf: &Leaf,
    function: &FunctionId,
    model: &str,
) -> Result<Vec<SubmitIssue>, Refusal> {
    let issue = |why: &str, source| edit_issue(&leaf.path, leaf.edit, refused(why), source);
    // Keep this typed: a model can edit this function's public choices and the annotations
    // visible from its C. Cross-platform copies can carry ready indirectly and are refused.
    if matches!(
        leaf.edit,
        Edit::Ready { .. } | Edit::StructureReady { .. } | Edit::TakeThere { .. }
    ) {
        return Ok(vec![issue("a model never sets ready", None)]);
    }
    let set = constants::refusals(leaf.edit, function);
    if !set.is_empty() {
        let issue = |why| edit_issue(&leaf.path, leaf.edit, why, None);
        return Ok(set.into_iter().map(issue).collect());
    }
    if !submission_matches(leaf.edit, function) {
        return Ok(vec![issue(
            "one submission changes only its function's choices",
            None,
        )]);
    }
    Ok(sources(leaf.edit)?
        .into_iter()
        // `check` holds a run to a field's type, and to what is known of it there.
        .filter(|source| {
            // decision-25 amended 2026-12-31: the edit holds the name to the store's table.
            let error = matches!(leaf.edit, Edit::ErrorName { source: s, .. } if s == source);
            // A field of names/ and a value of a set are held to the run, so only the field's type
            // and the value's number may cite one.
            let held = match leaf.edit {
                Edit::Field { part, .. } => *part == Part::Type,
                Edit::ConstantValue { .. } => true,
                Edit::ConstantOwn { rows, .. } => {
                    rows.iter().any(|row| row.source.as_ref() == Some(source))
                }
                _ => false,
            };
            !match source {
                Source::ModelReading { model: id, .. } => id == model,
                Source::ModelRun { model: id, .. } => held && id == model,
                Source::SonyName { model: id, .. } => error && id.as_deref() == Some(model),
                // decision-25 amended 2027-01-01: as an error's name, for the name of a value.
                Source::SonyConstant { model: id, .. } => {
                    names_by(leaf.edit, source) && id.as_deref() == Some(model)
                }
                _ => false,
            }
        })
        .map(|source| {
            issue(
                "a model's choice needs ModelReading with the submitted model's id (or ModelRun, \
                 for the type of a structure's field in names/ or the number of a constant; or SonyName with `model`, for the name of \
                 an error code; or SonyConstant with `model`, as the `name_source` of a value of a \
                 set)",
                Some(source),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_api::{CustomizeLocal, LocalId, Storage};

    /// Two orders of one batch are tried in one order. The control is the pair that writes one
    /// storage, which keeps the batch's order.
    #[test]
    fn the_choices_of_locals_are_tried_in_one_order_whatever_the_batch_s() {
        let function = FunctionId::base("libSceTiny", "fn_600");
        let source = Source::ModelReading {
            model: "synthetic/model".into(),
            image: "libSceTiny.sprx".into(),
            at: "0x600".into(),
            insn: "ret".into(),
        };
        let storage = |at: &str| Storage::Register {
            register: "RAX".into(),
            at: at.into(),
        };
        let local = |at: &str, name: &str| {
            Edit::Local(CustomizeLocal {
                local: LocalId {
                    function: function.clone(),
                    storage: storage(at),
                },
                name: name.into(),
                ty: "int32_t".into(),
                array: None,
                source: source.clone(),
            })
        };
        let returns = Edit::Returns {
            function: function.clone(),
            ty: "int32_t".into(),
            source: source.clone(),
            also: Vec::new(),
        };
        let value = Edit::Value {
            function: function.clone(),
            storage: storage("0x640"),
            name: "value".into(),
            source: source.clone(),
        };
        let tried = |edits: &[Edit]| -> Vec<Edit> {
            let mut leaves: Vec<_> = edits
                .iter()
                .enumerate()
                .map(|(i, edit)| Leaf {
                    path: vec![i],
                    edit,
                    renames: choice::renames(edit),
                    over: Vec::new(),
                })
                .collect();
            in_tried_order(&mut leaves);
            leaves.into_iter().map(|leaf| leaf.edit.clone()).collect()
        };
        let one = [
            returns,
            value,
            local("0x610", "first"),
            local("0x620", "second"),
        ];
        assert_eq!(tried(&one), one);
        let mut turned = one.to_vec();
        turned.reverse();
        assert_eq!(tried(&turned), one);
        let pair = [local("0x610", "b"), local("0x610", "a")];
        assert_eq!(tried(&pair), pair);
        // A split goes by its storages as the others do, and with a value it shares one with.
        let split = |at: &str| Edit::SplitLocal {
            function: function.clone(),
            parts: vec![atlas_api::SplitPart {
                storage: storage(at),
                range: None,
                name: "part".into(),
                ty: None,
            }],
            source: source.clone(),
        };
        let one = [
            split("0x640"),
            one[1].clone(),
            local("0x610", "first"),
            split("0x615"),
            local("0x620", "second"),
            split("0x630"),
        ];
        assert_eq!(tried(&one), one);
        let turned = [5, 4, 3, 2, 0, 1].map(|i| one[i].clone());
        assert_eq!(tried(&turned), one);
    }
}
