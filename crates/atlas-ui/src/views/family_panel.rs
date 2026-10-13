//! A new family (board `Family`, ATL-55.9): the panel that replaces the dialog that made a family
//! of names (ATL-15's MakeSet), drawn where the evidence was. For an argument it is filled with what
//! can be known of it: the headers that define names for the values callers pass (the best first),
//! the families that exist, what each names of those values, a value no name covers said so;
//! or names of the person's own, each row a value and its name. How the values mix (one at a time,
//! or flags that combine) is chosen in it. One edit: `ConstantMake`, `ConstantBind` for a family
//! that exists, or `ConstantValue` for each value of one's own of a family already bound.

use egui::{Id, Ui};

use atlas_api::{
    ArgumentDetails, Atlas, BindTarget, Command, Edit, Family, FamilyYield, FormFor, FunctionId,
    NamedValue, PassedValue, Refusal, SetKind, SetProposal, Source,
};

use crate::atoms::Mark;
use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::components::{source_words, SourceChoice};
use crate::theme::{Destination, SourceKind};
use crate::LineAt;

/// The panel's titles (board `Family`).
/// What the panel says while FreeBSD's family is read: Use it waits for it, since the edit
/// carries its first #define as the source.
pub const READING: &str = "reading the family…";
pub const FROM_FREEBSD: &str = "A family from FreeBSD";
pub const YOUR_OWN: &str = "Your own names";
/// Its buttons.
pub const USE_IT: &str = "Use this family";
pub const ANOTHER: &str = "+ another value";
/// How the values mix (board `Family`: "Values that combine: flags").
pub const ONE_AT_A_TIME: &str = "one at a time";
/// The base field's label (decision-24).
pub const BASE: &str = "its type (a fixed-width integer)";
pub const FLAGS: &str = "flags that combine";

/// Where the names come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Freebsd,
    Own,
    /// A family that exists, by its name.
    Existing(String),
}

pub struct FamilyPanel {
    pub library: String,
    pub argument: Option<(FunctionId, usize)>,
    /// `clock_gettime, argument 1`.
    about: String,
    passed: Vec<PassedValue>,
    sets: Vec<SetProposal>,
    families: Vec<atlas_api::FamilyProposal>,
    /// The family bound to the argument now, where one is: own names are its values.
    bound: Option<String>,
    pub mode: Mode,
    name: String,
    kind: SetKind,
    /// The base of a family made (decision-24: a family is a type, a typedef of its base): what
    /// atlas-app proposes from the argument, else a 32-bit integer of its kind, until typed.
    base: String,
    /// What atlas-app proposes for it, where it proposes one.
    base_proposed: Option<String>,
    base_typed: bool,
    tree: String,
    header: String,
    prefix: String,
    /// The person's own rows: a value and its name.
    rows: Vec<(String, String)>,
    source: Option<SourceChoice>,
    refusal: Option<(Option<String>, String)>,
    /// What its names apply to where they apply to the argument alone.
    target: Option<BindTarget>,
    /// Use it enabled before FreeBSD's family answered (only a control of the tests sets it).
    pub early: bool,
}

/// What the panel did: closed, or a family made or bound, by its name.
pub enum Done {
    Open,
    Closed,
    Made(String),
}

fn words_of(values: &[String]) -> String {
    match values {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The base a family made is given until the person types one (decision-24): the width atlas-app
/// proposes, else 32 bits, signed for one at a time and unsigned for flags.
pub fn default_base(kind: SetKind, proposed: Option<&str>) -> String {
    let bits = proposed
        .and_then(|b| b.trim_start_matches('u').strip_prefix("int"))
        .and_then(|b| b.strip_suffix("_t"))
        .unwrap_or("32");
    match kind {
        SetKind::Enum => format!("int{bits}_t"),
        SetKind::Flags => format!("uint{bits}_t"),
    }
}

/// A value as typed: decimal, or hex after `0x`.
pub fn parse_value(text: &str) -> Option<i64> {
    let t = text.trim();
    match t.strip_prefix("0x") {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => t.parse().ok(),
    }
}

impl FamilyPanel {
    /// For an argument, filled from its details: the best FreeBSD family where one is proposed
    /// (`own` asks names of one's own instead), `value` the first row of one's own where given.
    pub fn for_argument(d: &ArgumentDetails, own: bool, value: Option<i64>) -> FamilyPanel {
        let (function, position) = &d.row.argument;
        let from = d.make.from.as_ref();
        let gaps: Vec<String> = if d.row.set.is_some() {
            d.gaps.clone()
        } else {
            d.passed.iter().map(|p| p.words.clone()).collect()
        };
        let first = value
            .map(|v| v.to_string())
            .or_else(|| gaps.first().cloned())
            .unwrap_or_default();
        FamilyPanel {
            library: function.library.clone(),
            argument: Some(d.row.argument.clone()),
            about: format!("{}, {}", d.row.function, crate::words::argument(*position)),
            passed: d.passed.clone(),
            sets: d.sets.clone(),
            families: d.families.clone(),
            bound: d.row.set.clone(),
            mode: if own || from.is_none() || d.row.set.is_some() {
                Mode::Own
            } else {
                Mode::Freebsd
            },
            name: d.make.name.clone(),
            kind: d.make.kind,
            base: default_base(d.make.kind, d.make.base.as_deref()),
            base_proposed: d.make.base.clone(),
            base_typed: false,
            tree: from.map_or_else(|| "11".into(), |f| f.tree.clone()),
            header: from.map(|f| f.header.clone()).unwrap_or_default(),
            prefix: from.map(|f| f.prefix.clone()).unwrap_or_default(),
            rows: vec![(first, String::new())],
            source: None,
            refusal: None,
            target: Some(super::constants::own_target(d)),
            early: false,
        }
    }

    /// For no argument: a family named by the person, its values theirs.
    pub fn new_in(library: &str) -> FamilyPanel {
        FamilyPanel {
            library: library.to_string(),
            argument: None,
            about: String::new(),
            passed: Vec::new(),
            sets: Vec::new(),
            families: Vec::new(),
            bound: None,
            mode: Mode::Own,
            name: String::new(),
            kind: SetKind::Enum,
            base: default_base(SetKind::Enum, None),
            base_proposed: None,
            base_typed: false,
            tree: "11".into(),
            header: String::new(),
            prefix: String::new(),
            rows: vec![(String::new(), String::new())],
            source: None,
            refusal: None,
            target: None,
            early: false,
        }
    }

    /// Names of one's own for the family `s`, which applies where it applies now.
    pub fn bind_to(&mut self, s: &atlas_api::ConstantSet) {
        self.bound = Some(s.name.clone());
        self.name = s.name.clone();
        self.kind = s.kind;
        self.about = format!("the family {}", s.name);
        self.mode = Mode::Own;
    }

    fn family(&self) -> Family {
        Family {
            tree: self.tree.trim().into(),
            header: self.header.trim().into(),
            prefix: self.prefix.trim().into(),
        }
    }

    /// What its names apply to: the argument it is for, as atlas-app offers it alone (where they
    /// apply is its own step).
    fn target(&self) -> Option<BindTarget> {
        self.target.clone()
    }

    fn refused_at(&self, field: &str) -> Option<String> {
        match &self.refusal {
            Some((Some(f), why)) if f == field => Some(crate::words::plain(why)),
            _ => None,
        }
    }

    /// The panel drawn; what it did.
    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, line: Option<&LineAt>) -> Done {
        // ATL-55.14: the source panel in the panel's place while it is open.
        if let Some(c) = &mut self.source {
            let ask = crate::components::Ask {
                subject: None,
                said: Some(self.name.trim().to_string()).filter(|n| !n.is_empty()),
            };
            if c.panel_ui(ui, &*atlas, &ask, None, line).drawn() {
                return Done::Open;
            }
        }
        let rev = atlas.revision();
        let callers = if self.passed.is_empty() {
            String::new()
        } else {
            let words: Vec<String> = self.passed.iter().map(|p| p.words.clone()).collect();
            format!(" Callers pass {}.", words_of(&words))
        };
        let mut parts: Vec<PanelPart> = Vec::new();
        let modes = vec!["From a FreeBSD header", "Names of my own"];
        let mode_at = match self.mode {
            Mode::Own => 1,
            _ => 0,
        };
        let freebsd = !matches!(self.mode, Mode::Own);
        // The headers and the families that exist, each with what it names of the values.
        let header_rows: Vec<(String, String)> = self
            .families
            .iter()
            .filter(|f| f.none.is_none())
            .map(|f| {
                (
                    format!("{} · {}*", f.family.header, f.family.prefix),
                    format!(
                        "{} names · {}",
                        f.defines,
                        match f.covers.len() {
                            0 => "covers none of the values".to_string(),
                            n => format!("covers {n} of the {} values", self.passed.len()),
                        }
                    ),
                )
            })
            .chain(self.sets.iter().filter(|s| s.covers > 0).map(|s| {
                (
                    format!("{} · a family that exists", s.set),
                    format!("names {} of the {} values", s.covers, self.passed.len()),
                )
            }))
            .collect();
        let families: Vec<&atlas_api::FamilyProposal> =
            self.families.iter().filter(|f| f.none.is_none()).collect();
        let covering: Vec<&SetProposal> = self.sets.iter().filter(|s| s.covers > 0).collect();
        let chosen = match &self.mode {
            Mode::Existing(s) => covering
                .iter()
                .position(|x| x.set == *s)
                .map(|k| k + families.len()),
            _ => families.iter().position(|f| f.family == self.family()),
        };
        let yielded: Option<Result<FamilyYield, Refusal>> = (freebsd
            && !matches!(self.mode, Mode::Existing(_))
            && !self.header.trim().is_empty()
            && !self.prefix.trim().is_empty())
        .then(|| atlas.constant_family(rev, &self.library, &self.family(), self.argument.as_ref()));
        let table: Vec<(String, String, bool)> = match &yielded {
            Some(Ok(y)) if y.none.is_none() => self
                .passed
                .iter()
                .map(|p| match y.members.iter().find(|(v, _, _)| *v == p.value) {
                    Some((_, name, _)) => (p.words.clone(), name.clone(), true),
                    None => (p.words.clone(), "no name in this header".into(), false),
                })
                .collect(),
            _ => Vec::new(),
        };
        let yield_note = match &yielded {
            Some(Ok(y)) => y.none.as_ref().map(|n| crate::words::plain(n)),
            Some(Err(Refusal::Loading)) => Some(READING.into()),
            Some(Err(r)) => Some(crate::words::refusal(r)),
            None => None,
        };
        let about = if freebsd {
            format!("For {}.{callers}", self.about)
        } else if self.bound.is_some() {
            format!(
                "For {}. Each row becomes a name of {}.",
                self.about,
                self.bound.clone().unwrap_or_default()
            )
        } else {
            format!("For {}. Each row becomes a #define.", self.about)
        };
        // The rows of one's own: each its value and its name.
        let preview_lines: Vec<String> = self
            .rows
            .iter()
            .filter(|(v, n)| parse_value(v).is_some() && !n.trim().is_empty())
            .map(|(v, n)| format!("+ #define {} {}", n.trim(), v.trim()))
            .collect();
        // decision-24: a family made of one's own names is a type, a typedef of its base.
        let typedef = format!("+ typedef {} {};", self.base.trim(), self.name.trim());
        let row_keys: Vec<(String, String)> = (0..self.rows.len())
            .map(|k| (format!("value {}", k + 1), format!("name {}", k + 1)))
            .collect();
        if self.argument.is_some() {
            parts.push(PanelPart::Picks {
                key: "mode",
                options: modes,
                chosen: Some(mode_at),
                more: None,
            });
        }
        let name_refusal = self.refused_at("name");
        if self.argument.is_none() || (self.bound.is_none() && !freebsd) {
            parts.push(PanelPart::Field(
                PanelField::new("family", "family", &self.name).refusal(
                    name_refusal
                        .as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ));
        }
        let prefix_refusal = self.refused_at("prefix");
        let values_refusal = self.refused_at("values");
        if freebsd {
            if !header_rows.is_empty() {
                parts.push(PanelPart::Options {
                    key: "headers",
                    title: "Headers that define names for these values",
                    options: header_rows
                        .iter()
                        .map(|(a, b)| (a.as_str(), b.as_str()))
                        .collect(),
                    chosen,
                    more: None,
                });
            }
            parts.push(PanelPart::Field(PanelField::new(
                "header",
                "or another header",
                &self.header,
            )));
            parts.push(PanelPart::Field(
                PanelField::new("prefix", "prefix", &self.prefix).refusal(
                    prefix_refusal
                        .as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ));
            if !table.is_empty() {
                parts.push(PanelPart::Table {
                    rows: table
                        .iter()
                        .map(|(a, b, c)| (a.as_str(), b.as_str(), *c))
                        .collect(),
                });
            }
            if let Some(n) = &yield_note {
                parts.push(PanelPart::Text(n));
            }
        } else {
            for (k, (value, name)) in self.rows.iter().enumerate() {
                let (vk, nk) = &row_keys[k];
                parts.push(PanelPart::Group {
                    title: "",
                    tag: None,
                    text: "",
                    fields: vec![
                        PanelField::new(vk, "value", value).width(96.0),
                        PanelField::new(nk, "name", name),
                    ],
                    marked: false,
                });
            }
            parts.push(PanelPart::Link {
                key: "another",
                text: ANOTHER,
            });
            if let Some(v) = &values_refusal {
                parts.push(PanelPart::Refused(v));
            }
            if !preview_lines.is_empty() && self.bound.is_none() {
                parts.push(PanelPart::Diff {
                    title: "the header gets",
                    lines: std::iter::once(&typedef)
                        .filter(|_| !self.name.trim().is_empty())
                        .chain(&preview_lines)
                        .map(|l| (Mark::Added, l.trim_start_matches("+ ")))
                        .collect(),
                });
            }
        }
        parts.push(PanelPart::Picks {
            key: "kind",
            options: vec![ONE_AT_A_TIME, FLAGS],
            chosen: Some(match self.kind {
                SetKind::Enum => 0,
                SetKind::Flags => 1,
            }),
            more: None,
        });
        // decision-24: the base of a family made of one's own names, after how its values mix.
        if !freebsd && self.bound.is_none() {
            parts.push(PanelPart::Field(PanelField::new("base", BASE, &self.base)));
        }
        let general = match &self.refusal {
            Some((None, why)) => Some(crate::words::plain(why)),
            _ => None,
        };
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        // Who says so: FreeBSD's first #define, or the person's own reading.
        let family_source = match &yielded {
            Some(Ok(y)) => y.source.clone(),
            _ => None,
        };
        let existing_source = match &self.mode {
            Mode::Existing(s) => covering
                .iter()
                .find(|x| x.set == *s)
                .and_then(|x| x.source.clone()),
            _ => None,
        };
        if !freebsd {
            let of = match &self.bound {
                Some(set) => FormFor::ConstantValue {
                    library: self.library.clone(),
                    set: set.clone(),
                },
                None => FormFor::Binding {
                    library: self.library.clone(),
                    set: self.name.trim().to_string(),
                },
            };
            let offered = self.bound.as_ref().and_then(|set| {
                atlas
                    .constant_set(rev, &self.library, set)
                    .ok()
                    .and_then(|s| s.steps.sources.first().cloned())
            });
            self.source
                .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()))
                .about(of, offered);
        }
        let (kind, words, open) = match (freebsd, &self.source) {
            (false, Some(c)) => source_words(c),
            _ => {
                let s = family_source.as_ref().or(existing_source.as_ref());
                (
                    s.map(crate::components::source_kind_of)
                        .or(Some(SourceKind::Freebsd)),
                    s.map(crate::words::source_said)
                        .unwrap_or_else(|| "its first #define, once it is read".into()),
                    false,
                )
            }
        };
        let source_row = SourceRow {
            kind,
            text: &words,
            required: !freebsd,
            open,
        };
        let title = if freebsd { FROM_FREEBSD } else { YOUR_OWN };
        let apply = match (&self.mode, self.bound.is_some()) {
            (Mode::Existing(s), _) => format!("Use {s}"),
            (Mode::Freebsd, _) => USE_IT.to_string(),
            (Mode::Own, _) => "Apply".to_string(),
        };
        let why_not = match &self.mode {
            Mode::Freebsd if matches!(yielded, Some(Err(Refusal::Loading))) && !self.early => {
                Some(READING)
            }
            Mode::Freebsd if family_source.is_none() && !self.early => {
                Some("needs a header that names a value")
            }
            Mode::Own if preview_lines.is_empty() && self.argument.is_some() => {
                Some("needs a value, its name and a source")
            }
            _ => None,
        };
        let id = Id::new(("family-panel", &self.library, &self.argument));
        let action = EditPanel::new(id, title, Destination::Header)
            .badge(if freebsd {
                "names from FreeBSD's header"
            } else {
                "go to the header"
            })
            .about(Some(&about))
            .parts(parts)
            .source(Some(source_row))
            .apply(&apply, why_not)
            .show(ui);
        match action {
            Some(PanelAction::Picked(k, i)) => {
                match k.as_str() {
                    "mode" => {
                        self.mode = if i == 1 { Mode::Own } else { Mode::Freebsd };
                    }
                    "kind" => {
                        self.kind = if i == 1 {
                            SetKind::Flags
                        } else {
                            SetKind::Enum
                        };
                        if !self.base_typed {
                            self.base = default_base(self.kind, self.base_proposed.as_deref());
                        }
                    }
                    "headers" => {
                        if let Some(f) = families.get(i) {
                            self.tree.clone_from(&f.family.tree);
                            self.header.clone_from(&f.family.header);
                            self.prefix.clone_from(&f.family.prefix);
                            self.mode = Mode::Freebsd;
                        } else if let Some(s) = covering.get(i - families.len()) {
                            self.mode = Mode::Existing(s.set.clone());
                        }
                    }
                    _ => {}
                }
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "family" => self.name = text,
                    "header" => self.header = text,
                    "prefix" => self.prefix = text,
                    "base" => {
                        self.base = text;
                        self.base_typed = true;
                    }
                    other => {
                        if let Some(k) = row_keys.iter().position(|(v, _)| v == other) {
                            self.rows[k].0 = text;
                        } else if let Some(k) = row_keys.iter().position(|(_, n)| n == other) {
                            self.rows[k].1 = text;
                        }
                    }
                }
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::Link(k)) if k == "another" => {
                self.rows.push((String::new(), String::new()));
                Done::Open
            }
            Some(PanelAction::ChangeSource) => {
                if let Some(c) = &mut self.source {
                    c.toggle();
                }
                Done::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => self.apply(atlas, family_source),
            Some(PanelAction::Cancel) => Done::Closed,
            _ => Done::Open,
        }
    }

    fn refuse(&mut self, r: Refusal) {
        self.refusal = Some(match r {
            Refusal::Refused { field, why } => (field, why),
            other => (None, crate::words::refusal(&other)),
        });
    }

    fn send(&mut self, atlas: &mut dyn Atlas, edit: Edit) -> bool {
        let against = atlas.revision();
        match atlas.command(Command { against, edit }) {
            Ok(_) => true,
            Err(r) => {
                self.refuse(r);
                false
            }
        }
    }

    /// The edit the panel makes: a family made from FreeBSD's header, one that exists applied,
    /// or the person's own values (a family made of them, or each a name of the family bound).
    fn apply(&mut self, atlas: &mut dyn Atlas, family_source: Option<Source>) -> Done {
        let target = self.target();
        match self.mode.clone() {
            Mode::Existing(set) => {
                let Some(source) = self
                    .sets
                    .iter()
                    .find(|s| s.set == set)
                    .and_then(|s| s.source.clone())
                else {
                    self.refusal = Some((
                        Some("source".into()),
                        format!("no source is offered for where {set}'s names apply"),
                    ));
                    return Done::Open;
                };
                let Some(target) = target else {
                    return Done::Open;
                };
                let e = Edit::ConstantBind {
                    library: self.library.clone(),
                    set: set.clone(),
                    target,
                    source,
                };
                if self.send(atlas, e) {
                    return Done::Made(set);
                }
                Done::Open
            }
            Mode::Freebsd => {
                let set = self.name.trim().to_string();
                let e = Edit::ConstantMake {
                    library: self.library.clone(),
                    set: set.clone(),
                    kind: self.kind,
                    base: Some(self.base.trim().to_string()),
                    from: Some(self.family()),
                    values: Vec::new(),
                    bind: target,
                    source: family_source,
                };
                if self.send(atlas, e) {
                    return Done::Made(set);
                }
                Done::Open
            }
            Mode::Own => {
                let mut values = Vec::new();
                for (v, n) in &self.rows {
                    if v.trim().is_empty() && n.trim().is_empty() {
                        continue;
                    }
                    match parse_value(v) {
                        Some(value) if !n.trim().is_empty() => values.push(NamedValue {
                            value,
                            name: n.trim().to_string(),
                        }),
                        _ => {
                            self.refusal = Some((
                                Some("values".into()),
                                format!("{v:?}: a value (16 or 0x10) and its name"),
                            ));
                            return Done::Open;
                        }
                    }
                }
                // A family named and nothing more says nothing that needs a source.
                let needed = !values.is_empty() || target.is_some() || self.bound.is_some();
                let source = match self.source.as_ref().map(|c| c.source()) {
                    _ if !needed => None,
                    Some(Ok((s, _))) => Some(s),
                    Some(Err(r)) => {
                        self.refuse(r);
                        return Done::Open;
                    }
                    None => {
                        self.refusal = Some((Some("source".into()), "no source is picked".into()));
                        return Done::Open;
                    }
                };
                match self.bound.clone() {
                    Some(set) => {
                        let Some(source) = source else {
                            return Done::Open;
                        };
                        for v in values {
                            let e = Edit::ConstantValue {
                                library: self.library.clone(),
                                set: set.clone(),
                                value: v.value,
                                name: v.name,
                                source: source.clone(),
                            };
                            if !self.send(atlas, e) {
                                return Done::Open;
                            }
                        }
                        Done::Made(set)
                    }
                    None => {
                        let set = self.name.trim().to_string();
                        let e = Edit::ConstantMake {
                            library: self.library.clone(),
                            set: set.clone(),
                            kind: self.kind,
                            base: Some(self.base.trim().to_string()),
                            from: None,
                            source,
                            values,
                            bind: target,
                        };
                        if self.send(atlas, e) {
                            return Done::Made(set);
                        }
                        Done::Open
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_in_decimal_or_hex() {
        assert_eq!(parse_value("16"), Some(16));
        assert_eq!(parse_value(" 0x10 "), Some(16));
        // Control: a word is no value.
        assert_eq!(parse_value("sixteen"), None);
    }

    /// Several values are said as a sentence says them. The control: one is itself.
    #[test]
    fn values_are_said_as_a_list() {
        let v = |s: &[&str]| words_of(&s.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!("0, 4, 12 and 19", v(&["0", "4", "12", "19"]));
        assert_eq!("19", v(&["19"]));
    }
}
