//! ATL-2.6: the constant sets of a recording, what of them has no recorded answer, and an applied
//! edit's effect on them: a value named or not, a kind, a base, a family, a binding, a set made or
//! removed. What a family yields is not read again: a set given a family keeps the values it had.

use atlas_api::{
    BindTarget, Binding, ConstantRow, ConstantSet, ConstantValue, Edit, Family, NamedValue,
    SetKind, Source, StepList,
};

use crate::Fake;

impl Fake {
    /// Every set listed without its view.
    pub(crate) fn constant_gaps(&self) -> Vec<String> {
        let r = &self.recording;
        let mut gaps = Vec::new();
        for list in &r.constants {
            for g in list.groups.iter().filter(|g| g.id != "proposed") {
                for row in &g.rows {
                    let has = r
                        .constant_sets
                        .iter()
                        .any(|s| s.library == list.library && s.name == row.name);
                    if !has {
                        gaps.push(format!("no view of the set {}", row.name));
                    }
                }
            }
        }
        // ATL-15: every argument listed has its details, and each family they propose what it
        // yields for the argument, as the dialog that makes a set previews it.
        for list in &r.constants {
            for row in &list.arguments {
                let Some(d) = r
                    .constant_arguments
                    .iter()
                    .find(|d| d.row.argument == row.argument)
                else {
                    gaps.push(format!(
                        "no details of {} arg {}",
                        row.function, row.argument.1
                    ));
                    continue;
                };
                for f in d.families.iter().filter(|f| f.none.is_none()) {
                    let has = r.families.iter().any(|((l, g, a), _)| {
                        *l == list.library && *g == f.family && a.as_ref() == Some(&row.argument)
                    });
                    if !has {
                        gaps.push(format!(
                            "no yield of {}{}* for {} arg {}",
                            f.family.header, f.family.prefix, row.function, row.argument.1
                        ));
                    }
                }
            }
        }
        gaps
    }

    /// A set made whole (ATL-15): listed, its view with the values its family is recorded to yield
    /// and the person's, bound, and each argument the binding reaches showing it.
    #[allow(clippy::too_many_arguments)]
    fn make(
        &mut self,
        library: &str,
        set: &str,
        kind: SetKind,
        base: &Option<String>,
        from: &Option<Family>,
        values: &[NamedValue],
        bind: &Option<BindTarget>,
        source: &Option<Source>,
    ) {
        let r = &mut self.recording;
        if r.constant_sets
            .iter()
            .any(|s| s.library == library && s.name == set)
        {
            return;
        }
        let mut members: Vec<ConstantValue> = Vec::new();
        let mut include = None;
        if let Some(f) = from {
            if let Some((_, y)) = r
                .families
                .iter()
                .find(|((l, g, _), _)| l == library && g == f)
            {
                include.clone_from(&y.include);
                for (value, name, line) in &y.members {
                    members.push(ConstantValue {
                        value: *value,
                        words: value.to_string(),
                        name: name.clone(),
                        origin: "freebsd".into(),
                        from: format!("FreeBSD {} {}:{line}", f.tree, f.header),
                        sites: 0,
                        passed_to: vec![],
                        name_source: None,
                        note: None,
                        sources: vec![],
                    });
                }
            }
        }
        for v in values {
            members.retain(|m| m.value != v.value);
            members.push(ConstantValue {
                value: v.value,
                words: v.value.to_string(),
                name: v.name.clone(),
                origin: "yours".into(),
                from: format!(
                    "a person's: value: {}",
                    source.as_ref().map(Source::words).unwrap_or_default()
                ),
                sites: 0,
                passed_to: vec![],
                name_source: None,
                note: None,
                sources: source.iter().cloned().collect(),
            });
        }
        members.sort_by_key(|v| v.value);
        let bindings: Vec<Binding> = bind
            .iter()
            .map(|t| Binding {
                target: t.clone(),
                label: format!("{t:?}"),
                sources: source.iter().cloned().collect(),
            })
            .collect();
        let badge = match (
            members.iter().any(|m| m.origin == "freebsd"),
            members.iter().any(|m| m.origin == "yours"),
        ) {
            (true, true) => "FreeBSD + yours",
            (true, false) => "FreeBSD",
            (false, true) => "yours",
            (false, false) => "no values",
        };
        let group = match bind {
            None => "unbound",
            Some(BindTarget::Type { .. }) => "type",
            Some(_) => "param",
        };
        for list in r.constants.iter_mut().filter(|l| l.library == library) {
            if let Some(g) = list.groups.iter_mut().find(|g| g.id == group) {
                g.rows.push(ConstantRow {
                    name: set.into(),
                    sub: bind
                        .as_ref()
                        .map_or_else(|| "bound to nothing yet".into(), |t| format!("{t:?}")),
                    badge: badge.into(),
                    values: members.len() as u32,
                    argument: None,
                });
            }
            for row in &mut list.arguments {
                if row.set.is_none() && reaches(bind, row) {
                    row.set = Some(set.into());
                    row.via = Some(via(bind));
                    row.proposal = None;
                }
            }
        }
        for d in &mut r.constant_arguments {
            if d.row.set.is_none() && reaches(bind, &d.row) {
                d.row.set = Some(set.into());
                d.row.via = Some(via(bind));
                d.row.proposal = None;
                d.gaps = d
                    .passed
                    .iter()
                    .filter(|p| !members.iter().any(|m| m.value == p.value))
                    .map(|p| p.words.clone())
                    .collect();
                for p in &mut d.passed {
                    p.name = members
                        .iter()
                        .find(|m| m.value == p.value)
                        .map(|m| m.name.clone());
                }
            }
        }
        r.constant_sets.push(ConstantSet {
            library: library.into(),
            name: set.into(),
            kind,
            from: from.clone(),
            unread: None,
            // As atlas-choices' words say it: its family, else the values a person named.
            source: from
                .as_ref()
                .map(|f| format!("FreeBSD {} {} {}*", f.tree, f.header, f.prefix))
                .unwrap_or_else(|| match values.len() {
                    0 => String::new(),
                    n => format!("{n} value(s) a person named"),
                }),
            bindings,
            header: header_lines(set, base.as_deref(), include.as_deref(), &members),
            values: members,
            base: base.clone(),
            freebsd_type: false,
            note: None,
            gaps: vec![],
            used_by: vec![],
            preview: vec![],
            include,
            steps: StepList {
                name: set.into(),
                group: "untouched".into(),
                done: 0,
                total: 0,
                current: None,
                steps: vec![],
                sources: vec![],
            },
        });
    }

    fn set_mut(&mut self, library: &str, set: &str) -> Option<&mut ConstantSet> {
        self.recording
            .constant_sets
            .iter_mut()
            .find(|s| s.library == library && s.name == set)
    }

    pub(crate) fn apply_constant(&mut self, edit: &Edit) {
        match edit {
            Edit::ConstantValue {
                library,
                set,
                value,
                name,
                source,
                name_source,
                note,
                was,
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.gaps.retain(|g| g.value != *value);
                    // A value of the person's edited in place: the value it was named no more.
                    s.values
                        .retain(|v| v.value != *value && Some(v.value) != *was);
                    s.values.push(ConstantValue {
                        value: *value,
                        words: value.to_string(),
                        name: name.clone(),
                        origin: "yours".into(),
                        from: format!("a person's: value: {}", source.words()),
                        sites: 0,
                        passed_to: vec![],
                        note: note.clone(),
                        sources: vec![source.clone()],
                        name_source: name_source.clone(),
                    });
                    s.values.sort_by_key(|v| v.value);
                    s.header =
                        header_lines(&s.name, s.base.as_deref(), s.include.as_deref(), &s.values);
                }
            }
            Edit::ConstantRemoveValue {
                library,
                set,
                value,
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.values
                        .retain(|v| !(v.value == *value && v.origin == "yours"));
                    s.header =
                        header_lines(&s.name, s.base.as_deref(), s.include.as_deref(), &s.values);
                }
            }
            Edit::ConstantKind { library, set, kind } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.kind = *kind;
                }
            }
            // decision-24: its base changed, its typedef with it.
            Edit::ConstantBase {
                library, set, base, ..
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.base = Some(base.clone());
                    s.header =
                        header_lines(&s.name, s.base.as_deref(), s.include.as_deref(), &s.values);
                }
            }
            Edit::ConstantFrom { library, set, from } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.from.clone_from(from);
                }
            }
            Edit::ConstantBind {
                library,
                set,
                target,
                source,
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    if !s.bindings.iter().any(|b| b.target == *target) {
                        s.bindings.push(Binding {
                            target: target.clone(),
                            label: format!("{target:?}"),
                            sources: vec![source.clone()],
                        });
                    }
                }
            }
            Edit::ConstantUnbind {
                library,
                set,
                target,
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.bindings.retain(|b| b.target != *target);
                }
            }
            Edit::ConstantNew {
                library,
                set,
                kind,
                base,
            } => {
                let r = &mut self.recording;
                if r.constant_sets
                    .iter()
                    .any(|s| s.library == *library && s.name == *set)
                {
                    return;
                }
                r.constant_sets.push(ConstantSet {
                    library: library.clone(),
                    name: set.clone(),
                    kind: *kind,
                    from: None,
                    unread: None,
                    source: String::new(),
                    bindings: vec![],
                    values: vec![],
                    gaps: vec![],
                    used_by: vec![],
                    preview: vec![],
                    header: header_lines(set, base.as_deref(), None, &[]),
                    include: None,
                    base: base.clone(),
                    freebsd_type: false,
                    note: None,
                    steps: StepList {
                        name: set.clone(),
                        group: "untouched".into(),
                        done: 0,
                        total: 0,
                        current: None,
                        steps: vec![],
                        sources: vec![],
                    },
                });
                for list in r.constants.iter_mut().filter(|l| l.library == *library) {
                    if let Some(g) = list.groups.iter_mut().find(|g| g.id == "unbound") {
                        g.rows.push(ConstantRow {
                            name: set.clone(),
                            sub: "bound to nothing yet".into(),
                            badge: "no values".into(),
                            values: 0,
                            argument: None,
                        });
                    }
                }
            }
            Edit::ConstantMake {
                library,
                set,
                kind,
                base,
                from,
                values,
                bind,
                source,
            } => self.make(library, set, *kind, base, from, values, bind, source),
            // ATL-85: a set of one's own made from its rows: each value with its own source and
            // note, the family's note.
            Edit::ConstantOwn {
                library,
                set,
                kind,
                base,
                note,
                rows,
                of,
                bind,
                source,
            } => {
                let typed: Vec<(NamedValue, &atlas_api::ValueRow)> = rows
                    .iter()
                    .filter_map(|r| {
                        let value = typed_value(&r.value)?;
                        let name = r.name.trim().to_string();
                        Some((NamedValue { value, name }, r))
                    })
                    .collect();
                let values: Vec<NamedValue> = typed.iter().map(|(v, _)| v.clone()).collect();
                self.make(
                    library,
                    set,
                    *kind,
                    &Some(base.clone()),
                    &None,
                    &values,
                    bind,
                    source,
                );
                // decision-24: the step's type is the set, a place typed as it.
                let typed_at = of.as_ref().map(|of| {
                    let function = self
                        .recording
                        .functions
                        .iter()
                        .find(|(f, _)| f == of.function())
                        .map_or_else(|| of.function().function.clone(), |(_, n)| n.clone());
                    match of {
                        atlas_api::OwnFor::Returns { .. } => atlas_api::UsedBy {
                            label: format!("what {function} returns"),
                            via: "typed".into(),
                            argument: None,
                        },
                        atlas_api::OwnFor::Param { function: f, index } => atlas_api::UsedBy {
                            label: format!("{function} · arg {index}"),
                            via: "typed".into(),
                            argument: Some((f.clone(), *index)),
                        },
                        atlas_api::OwnFor::Field { layout, index, .. } => atlas_api::UsedBy {
                            label: format!("{layout} · field {index}"),
                            via: "typed".into(),
                            argument: None,
                        },
                    }
                });
                if let Some(s) = self.set_mut(library, set) {
                    s.note.clone_from(note);
                    s.used_by.extend(typed_at);
                    for v in &mut s.values {
                        if let Some((_, r)) = typed.iter().find(|(n, _)| n.value == v.value) {
                            v.from = format!(
                                "a person's: value: {}",
                                r.source.as_ref().map(Source::words).unwrap_or_default()
                            );
                            v.note.clone_from(&r.note);
                            v.sources = r.source.iter().cloned().collect();
                            v.name_source.clone_from(&r.name_source);
                        }
                    }
                }
            }
            // A set renamed: wherever the recording names it, its typedef with it.
            Edit::ConstantRename { library, set, to } => {
                let r = &mut self.recording;
                for s in r
                    .constant_sets
                    .iter_mut()
                    .filter(|s| s.library == *library && s.name == *set)
                {
                    s.name.clone_from(to);
                    s.steps.name.clone_from(to);
                    for b in &mut s.bindings {
                        if b.target == (BindTarget::Type { ty: set.clone() }) {
                            b.target = BindTarget::Type { ty: to.clone() };
                        }
                    }
                    s.header = header_lines(to, s.base.as_deref(), s.include.as_deref(), &s.values);
                }
                for list in r.constants.iter_mut().filter(|l| l.library == *library) {
                    for g in &mut list.groups {
                        for row in g.rows.iter_mut().filter(|row| row.name == *set) {
                            row.name.clone_from(to);
                        }
                    }
                    for row in &mut list.arguments {
                        if row.set.as_ref() == Some(set) {
                            row.set = Some(to.clone());
                        }
                    }
                }
                for d in &mut r.constant_arguments {
                    if d.row.set.as_ref() == Some(set) {
                        d.row.set = Some(to.clone());
                    }
                }
            }
            Edit::ConstantRemove { library, set } => {
                let r = &mut self.recording;
                r.constant_sets
                    .retain(|s| !(s.library == *library && s.name == *set));
                for list in r.constants.iter_mut().filter(|l| l.library == *library) {
                    for g in &mut list.groups {
                        g.rows.retain(|row| row.name != *set || g.id == "proposed");
                    }
                    for row in &mut list.arguments {
                        if row.set.as_ref() == Some(set) {
                            row.set = None;
                            row.via = None;
                        }
                    }
                }
                for d in &mut r.constant_arguments {
                    if d.row.set.as_ref() == Some(set) {
                        d.row.set = None;
                        d.row.via = None;
                        d.gaps.clear();
                        for p in &mut d.passed {
                            p.name = None;
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether a binding to `bind` reaches the argument of `row`: its own, or its type's.
fn reaches(bind: &Option<BindTarget>, row: &atlas_api::ArgumentRow) -> bool {
    match bind {
        Some(BindTarget::Type { ty }) => row.ty.as_deref() == Some(ty.as_str()),
        Some(BindTarget::Param { function, param }) => {
            (function, *param) == (&row.argument.0, row.argument.1)
        }
        Some(BindTarget::LibcParam { function, param }) => {
            *function == row.function && row.param.as_deref() == Some(param.as_str())
        }
        _ => false,
    }
}

fn via(bind: &Option<BindTarget>) -> String {
    match bind {
        Some(BindTarget::Type { .. }) => "type".into(),
        _ => "own".into(),
    }
}

/// A set's lines of its header as the fake mirrors them: its typedef where its base is given
/// (decision-24), its family's `#include`, then a `#define` per value of the person's, without the
/// generator's comments (decision-19).
fn header_lines(
    set: &str,
    base: Option<&str>,
    include: Option<&str>,
    values: &[ConstantValue],
) -> Vec<String> {
    let mut out: Vec<String> = base
        .map(|b| format!("typedef {b} {set};"))
        .into_iter()
        .chain(include.map(|i| format!("#include {i}")))
        .collect();
    out.extend(
        values
            .iter()
            .filter(|v| v.origin == "yours")
            .map(|v| format!("#define {} {}", v.name, v.value)),
    );
    out
}

/// A row's value as the fake mirrors atlas-choices' reading of it (ATL-85): decimal, or hex after
/// `0x`, either negative after `-`. The rows the fake applies are those atlas-app answered for, so
/// it reads only what atlas-app read.
fn typed_value(text: &str) -> Option<i64> {
    let t = text.trim();
    let (digits, negative) = match t.strip_prefix('-') {
        Some(rest) => (rest, true),
        None => (t, false),
    };
    let magnitude = match digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
    {
        Some(hex) => i64::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<i64>().ok()?,
    };
    Some(if negative { -magnitude } else { magnitude })
}
