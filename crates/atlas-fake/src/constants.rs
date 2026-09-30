//! ATL-2.6: the constant sets of a recording, what of them has no recorded answer, and an applied
//! edit's effect on them: a value named or not, a kind, a family, a binding, a set made or
//! removed. What a family yields is not read again: a set given a family keeps the values it had.

use atlas_api::{Binding, ConstantRow, ConstantSet, ConstantValue, Edit, StepList};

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
        gaps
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
            } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.gaps.retain(|g| g.value != *value);
                    s.values.retain(|v| v.value != *value);
                    s.values.push(ConstantValue {
                        value: *value,
                        words: value.to_string(),
                        name: name.clone(),
                        origin: "yours".into(),
                        from: format!("a person's: value: {}", source.words()),
                        sites: 0,
                        passed_to: vec![],
                    });
                    s.values.sort_by_key(|v| v.value);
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
                }
            }
            Edit::ConstantKind { library, set, kind } => {
                if let Some(s) = self.set_mut(library, set) {
                    s.kind = *kind;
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
            Edit::ConstantNew { library, set, kind } => {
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
            Edit::ConstantRemove { library, set } => {
                let r = &mut self.recording;
                r.constant_sets
                    .retain(|s| !(s.library == *library && s.name == *set));
                for list in r.constants.iter_mut().filter(|l| l.library == *library) {
                    for g in &mut list.groups {
                        g.rows.retain(|row| row.name != *set || g.id == "proposed");
                    }
                }
            }
            _ => {}
        }
    }
}
