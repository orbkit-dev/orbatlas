//! A new family (board `Family`, ATL-55.9): the panel that replaces the dialog that made a family
//! of names (ATL-15's MakeSet), drawn where the evidence was. For an argument it is filled with what
//! can be known of it: the headers that define names for the values callers pass (the best first),
//! the families that exist, what each names of those values, a value no name covers said so;
//! or names of the person's own, each row a value and its name. How the values mix (one at a time,
//! or flags that combine) is chosen in it. One edit: `ConstantMake` for a family of FreeBSD's,
//! `ConstantBind` for a family that exists, `ConstantOwn` for names of one's own, or
//! `ConstantValue` for each value of one's own of a family already bound.
//!
//! ATL-85: the same panel is a type of one's own made from a function's step (the return type
//! step's, an argument's A type of its own…), bound to that return or argument: its base proposed
//! from the measured width, and one edit that makes the set and sets the step's type. Every row
//! of one's own has its own source and an optional note (the person's, never a source); each is
//! held to atlas-choices' rules as it is typed ([`Atlas::value_rows`]) and refused at its row and
//! field, and nothing is written while a refusal stands. Under each row the panel proposes its
//! evidence: the line selected in the code (the library's, or a caller corpus's with its corpus)
//! and the function's call sites. ATL-86: for a return, the values measured (each constant a way
//! out of its code leaves, each one a caller compares the result with, [`OwnType::values`]) are
//! rows of their own ([`FamilyPanel::propose`]), each place a value is seen proposed under its row
//! as a ready source; the ways out that leave no constant are said. A proposed row is the
//! person's to name or drop: what a value means is never read from the measurement.

use egui::{Id, Ui};

use atlas_api::{
    ArgumentDetails, Atlas, BindTarget, CallSites, Command, Edit, Family, FamilyYield, FormFor,
    FunctionId, OwnFor, OwnType, PassedValue, Refusal, RowRefusal, RowsAsk, RowsChecked, SetKind,
    SetProposal, Source, SourceLine, ValueRow,
};

use crate::atoms::Mark;
use crate::blocks::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
use crate::components::{source_words, Ask, SourceChoice};
use crate::theme::{Destination, SourceKind};
use crate::words::Opened;
use crate::LineAt;

/// The panel's titles (board `Family`).
/// What the panel says while FreeBSD's family is read: Use it waits for it, since the edit
/// carries its first #define as the source.
pub const READING: &str = "reading the family…";
pub const FROM_FREEBSD: &str = "A family from FreeBSD";
pub const YOUR_OWN: &str = "Your own names";
/// ATL-85: the title of a type of one's own made from a function's step.
pub const OWN_TYPE: &str = "A type of its own";
/// Its buttons.
pub const USE_IT: &str = "Use this family";
pub const ANOTHER: &str = "+ another value";
/// How the values mix (board `Family`: "Values that combine: flags").
pub const ONE_AT_A_TIME: &str = "one at a time";
/// The base field's label (decision-24).
pub const BASE: &str = "its type (a fixed-width integer)";
pub const FLAGS: &str = "flags that combine";
/// ATL-85: the notes' labels: the person's, never a source.
pub const FAMILY_NOTE: &str = "your note on it";
pub const VALUE_NOTE: &str = "your note";
/// The label of a row's source line, and of what the panel proposes under it.
pub const ITS_SOURCE: &str = "its source";
pub const PROPOSED: &str = "evidence proposed";
/// A proposal: the line selected in the code cited.
pub const CITE_LINE: &str = "Cite the line selected in the code";
pub const ANOTHER_SOURCE: &str = "another source…";
/// ATL-86: a row taken away, a proposed one or one typed.
pub const DROP: &str = "drop this value";
/// What a measured value proposed under a row says of its place.
pub const SEEN_HERE: &str = "measured: the value is seen here";
/// The tag of a row whose value the measurement proposes.
pub const MEASURED_TAG: &str = "value measured";
/// What the panel says of the values proposed (ATL-86).
pub const MEASURED_ROWS: &str =
    "Measured: the values the code returns and its callers compare the \
                                 result with, each a row to name or drop. What a value means is \
                                 your reading, not the measurement's.";
/// Why Apply waits.
pub const FIX_ROWS: &str = "fix what is refused in the rows first";
pub const CHECKING: &str = "checking the rows…";
pub const NEEDS_VALUE: &str = "needs a value, its name and a source";
pub const NEEDS_NAME: &str = "needs the family's name";

/// The panel's title for a value of one's own changed in place, and for the family renamed.
pub const EDIT_VALUE: &str = "A value of your own";
pub const RENAME: &str = "The family's name";
/// The family card's button that opens the panel to rename it.
pub const RENAME_IT: &str = "Rename the family…";
/// The name field's label, the family renamed.
pub const NEW_NAME: &str = "its name";
/// Why Apply waits, the family renamed.
pub const NEEDS_NEW_NAME: &str = "type its new name";

/// What the panel changes of a family that exists, in place: a value of one's own (the value it
/// was), or the family's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Editing {
    Value(i64),
    Name,
}

/// Where the names come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Freebsd,
    Own,
    /// A family that exists, by its name.
    Existing(String),
}

/// One row of names of one's own as typed: its value, its name, the person's note, the source
/// kept for it, and its source panel while it is open.
pub struct Row {
    pub value: String,
    pub name: String,
    pub note: String,
    pub source: Option<Source>,
    /// The name as it was taken from a constant of the system's files, and that constant: kept
    /// with the value while the name stays.
    taken: Option<(String, Source)>,
    choice: Option<SourceChoice>,
}

impl Row {
    fn new(value: String) -> Row {
        Row {
            value,
            name: String::new(),
            note: String::new(),
            source: None,
            taken: None,
            choice: None,
        }
    }

    fn empty(&self) -> bool {
        self.value.trim().is_empty() && self.name.trim().is_empty()
    }

    fn typed(&self) -> ValueRow {
        ValueRow {
            value: self.value.clone(),
            name: self.name.clone(),
            source: self.source.clone(),
            name_source: self
                .taken
                .as_ref()
                .filter(|(name, _)| name == self.name.trim())
                .map(|(_, source)| source.clone()),
            note: Some(self.note.trim().to_string()).filter(|n| !n.is_empty()),
        }
    }
}

/// ATL-86's hook: a value the measurement proposes for a type of one's own (what the code is seen
/// to return, or callers to pass), as the C writes it, and where it is seen, each a source a row
/// of it may take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedValue {
    pub value: String,
    pub seen: Vec<SourceLine>,
}

pub struct FamilyPanel {
    pub library: String,
    pub argument: Option<(FunctionId, usize)>,
    /// ATL-85: the function's step the family is a type of one's own of, where it is one.
    pub of: Option<OwnFor>,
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
    /// ATL-85: the person's note on the family.
    note: String,
    /// The person's own rows.
    rows: Vec<Row>,
    /// ATL-86: the values the measurement proposes, with where each is seen.
    proposed: Vec<ProposedValue>,
    /// ATL-86: the ways out that leave no constant, said in the panel.
    unsettled: Option<String>,
    /// ATL-85: the source the step's type is offered to rest on (its measured width).
    offered: Option<SourceLine>,
    /// The source of what the family is bound to: the binding of an argument's, or the step's
    /// type (ATL-85).
    source: Option<SourceChoice>,
    refusal: Option<(Option<String>, String)>,
    /// What its names apply to where they apply to the argument alone.
    target: Option<BindTarget>,
    /// Use it enabled before FreeBSD's family answered (only a control of the tests sets it).
    pub early: bool,
    /// What it changes of the family bound, in place, where it changes something.
    pub editing: Option<Editing>,
    /// The family renamed: every place typed or bound as it, in words, which follow the name.
    follows: Vec<String>,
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
/// proposes, else 32 bits, unsigned for flags and where the base proposed is.
pub fn default_base(kind: SetKind, proposed: Option<&str>) -> String {
    let bits = proposed
        .and_then(|b| b.trim_start_matches('u').strip_prefix("int"))
        .and_then(|b| b.strip_suffix("_t"))
        .unwrap_or("32");
    let unsigned = kind == SetKind::Flags || proposed.is_some_and(|b| b.starts_with('u'));
    format!("{}int{bits}_t", if unsigned { "u" } else { "" })
}

/// A number as the C prints it: decimal, or hex after `0x` (a number shown, never a row typed:
/// a row's value is read by atlas-choices, [`Atlas::value_rows`]).
pub fn parse_value(text: &str) -> Option<i64> {
    let t = text.trim();
    match (t.strip_prefix("0x"), t.strip_prefix("-0x")) {
        (Some(h), _) => i64::from_str_radix(h, 16).ok(),
        (None, Some(h)) => i64::from_str_radix(&format!("-{h}"), 16).ok(),
        (None, None) => t.parse().ok(),
    }
}

/// The keys of row `k`'s parts.
fn keys(k: usize) -> [String; 7] {
    let n = k + 1;
    [
        format!("Value {n}"),
        format!("value {n}"),
        format!("name {n}"),
        format!("note {n}"),
        format!("source {n}"),
        format!("evidence {n}"),
        format!("drop {n}"),
    ]
}

/// The row and the field a refusal of the edit names: `rows[2].source`. Where a name comes from is
/// said at the name.
fn row_field(field: &str) -> Option<(usize, String)> {
    let rest = field.strip_prefix("rows[")?;
    let (row, field) = rest.split_once("].")?;
    let field = if field == "name_source" {
        "name"
    } else {
        field
    };
    Some((row.parse().ok()?, field.to_string()))
}

/// The function's call sites a row proposes as its source, the first of each source (the rest are
/// its source panel's), each as a call site cites it (in its corpus where it lies in one), with
/// its words.
fn sites_proposed(sites: &CallSites) -> Vec<(String, Source)> {
    sites
        .cited(1)
        .into_iter()
        .map(|(s, source)| {
            let caller = s
                .caller
                .as_ref()
                .map_or_else(|| s.image.clone(), |(c, _)| c.clone());
            let image = match &source {
                Source::CallSite { corpus, image, .. } => {
                    atlas_api::in_corpus(corpus.as_deref(), image)
                }
                _ => s.image.clone(),
            };
            (
                format!("call site in {caller}, {image} {:#x}", s.at),
                source,
            )
        })
        .collect()
}

impl FamilyPanel {
    fn blank(library: &str) -> FamilyPanel {
        FamilyPanel {
            library: library.to_string(),
            argument: None,
            of: None,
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
            note: String::new(),
            rows: vec![Row::new(String::new())],
            proposed: Vec::new(),
            unsettled: None,
            offered: None,
            source: None,
            refusal: None,
            target: None,
            early: false,
            editing: None,
            follows: Vec::new(),
        }
    }

    /// A value of one's own of the family `s` changed in place: the panel bound to the family,
    /// its one row filled with the value, its name, the person's note and the source it records.
    /// A value a FreeBSD header defines is that header's: no panel (`None`).
    pub fn edit_value(s: &atlas_api::ConstantSet, v: &atlas_api::ConstantValue) -> Option<Self> {
        if !matches!(v.origin.as_str(), "yours" | "model") {
            return None;
        }
        let mut p = FamilyPanel::blank(&s.library);
        p.bind_to(s);
        p.base = s.base.clone().unwrap_or_else(|| default_base(s.kind, None));
        p.about = format!("{} of the family {}", v.name, s.name);
        p.rows = vec![Row {
            value: v.words.clone(),
            name: v.name.clone(),
            note: v.note.clone().unwrap_or_default(),
            source: v.sources.first().cloned(),
            taken: v.name_source.clone().map(|s| (v.name.clone(), s)),
            choice: None,
        }];
        p.editing = Some(Editing::Value(v.value));
        Some(p)
    }

    /// The family `s` renamed: its name a field, every place typed or bound as it said, which
    /// follow. A family whose name a pinned FreeBSD header declares is that header's: no panel.
    pub fn rename(s: &atlas_api::ConstantSet) -> Option<Self> {
        if s.freebsd_type {
            return None;
        }
        let mut p = FamilyPanel::blank(&s.library);
        p.bind_to(s);
        p.base = s.base.clone().unwrap_or_default();
        p.editing = Some(Editing::Name);
        p.follows = super::constants::applies_to(s);
        Some(p)
    }

    /// For an argument, filled from its details: the best FreeBSD family where one is proposed
    /// (`own` asks names of one's own instead), `value` the first row of one's own where given.
    pub fn for_argument(d: &ArgumentDetails, own: bool, value: Option<i64>) -> FamilyPanel {
        let (function, position) = &d.row.argument;
        let from = d.make.from.as_ref();
        let base = default_base(d.make.kind, d.make.base.as_deref());
        let gaps: Vec<String> = match d.row.set {
            Some(_) => d.gaps.clone(),
            None => {
                let words = d.passed.iter().map(|p| p.words_for(&base).to_string());
                words.collect()
            }
        };
        let first = value
            .map(|v| {
                let passed = d.passed.iter().find(|p| p.value == v);
                let read = passed.filter(|p| !p.by_base.is_empty());
                read.map_or_else(|| v.to_string(), |p| p.words_for(&base).to_string())
            })
            .or_else(|| gaps.first().cloned())
            .unwrap_or_default();
        FamilyPanel {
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
            base,
            base_proposed: d.make.base.clone(),
            tree: from.map_or_else(|| "11".into(), |f| f.tree.clone()),
            header: from.map(|f| f.header.clone()).unwrap_or_default(),
            prefix: from.map(|f| f.prefix.clone()).unwrap_or_default(),
            rows: vec![Row::new(first)],
            target: Some(super::constants::own_target(d)),
            ..FamilyPanel::blank(&function.library)
        }
    }

    /// For no argument: a family named by the person, its values theirs.
    pub fn new_in(library: &str) -> FamilyPanel {
        FamilyPanel::blank(library)
    }

    /// ATL-85: a type of one's own of a function's step (`own`, what the step's form is filled
    /// with), `function` the function's name as the card says it: names of one's own, its base
    /// the measured width's.
    pub fn for_step(own: &OwnType, function: &str) -> FamilyPanel {
        let about = match &own.of {
            OwnFor::Returns { .. } => format!("what {function} returns"),
            OwnFor::Param { index, .. } => {
                format!("{function}, {}", crate::words::argument(*index))
            }
            OwnFor::Field { .. } => format!("a field of a structure of {function}"),
        };
        let mut panel = FamilyPanel {
            of: Some(own.of.clone()),
            about,
            base: default_base(SetKind::Enum, own.base.as_deref()),
            base_proposed: own.base.clone(),
            offered: own.source.clone(),
            unsettled: crate::words::unsettled_ways(&own.unsettled),
            ..FamilyPanel::blank(&own.of.function().library)
        };
        // ATL-86: the values measured, each a row, each place it is seen a ready source.
        panel.propose(
            own.values
                .iter()
                .map(|v| ProposedValue {
                    value: v.value.to_string(),
                    seen: v
                        .seen
                        .iter()
                        .map(|(w, pick)| SourceLine {
                            label: crate::words::value_seen_at(w),
                            pick: pick.clone(),
                        })
                        .collect(),
                })
                .collect(),
        );
        panel
    }

    /// Names of one's own for the family `s`, which applies where it applies now.
    pub fn bind_to(&mut self, s: &atlas_api::ConstantSet) {
        self.bound = Some(s.name.clone());
        self.name = s.name.clone();
        self.kind = s.kind;
        self.about = format!("the family {}", s.name);
        self.mode = Mode::Own;
    }

    /// ATL-86: the values the measurement proposes, each a row of its own where none is typed for
    /// it yet, with where it is seen proposed under it as its source.
    pub fn propose(&mut self, values: Vec<ProposedValue>) {
        for p in &values {
            if !self.rows.iter().any(|r| r.value.trim() == p.value.trim()) {
                match self.rows.iter_mut().find(|r| r.empty()) {
                    Some(r) => r.value.clone_from(&p.value),
                    None => self.rows.push(Row::new(p.value.clone())),
                }
            }
        }
        self.proposed = values;
    }

    /// Its base from now on; a row of a value callers pass is that value as the new base reads it.
    fn set_base(&mut self, base: String) {
        for row in &mut self.rows {
            let shown = |p: &&PassedValue| p.words_for(&self.base) == row.value.trim();
            if let Some(p) = self.passed.iter().find(shown) {
                row.value = p.words_for(&base).to_string();
            }
        }
        self.base = base;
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

    /// The form a row's value's source is asked in: a type of one's own's of its function, else a
    /// value of the family (made or not yet).
    fn row_form(&self) -> FormFor {
        match (&self.of, &self.bound) {
            (Some(of), _) => FormFor::OwnValue {
                function: of.function().clone(),
            },
            (None, Some(set)) => FormFor::ConstantValue {
                library: self.library.clone(),
                set: set.clone(),
            },
            (None, None) => FormFor::ConstantValue {
                library: self.library.clone(),
                set: self.name.trim().to_string(),
            },
        }
    }

    /// The form the source of what the family is bound to is asked in, where it takes one: the
    /// step's type's (ATL-85), or the binding of the argument's family made.
    fn bound_form(&self) -> Option<FormFor> {
        match (&self.of, &self.bound, &self.target) {
            (Some(of), _, _) => Some(FormFor::Part {
                function: of.function().clone(),
                part: of.part(),
            }),
            (None, None, Some(_)) => Some(FormFor::Binding {
                library: self.library.clone(),
                set: self.name.trim().to_string(),
            }),
            _ => None,
        }
    }

    /// The rows as typed, asked for their refusals.
    fn rows_ask(&self) -> RowsAsk {
        let was = match self.editing {
            Some(Editing::Value(v)) => Some(v),
            _ => None,
        };
        RowsAsk {
            library: self.library.clone(),
            base: self.base.trim().to_string(),
            rows: self.rows.iter().map(Row::typed).collect(),
            // A value edited in place is held to the family's other values too.
            set: was.and(self.bound.clone()),
            was,
        }
    }

    /// The source panel of a row, where one is open, drawn in the panel's place; whether it was.
    fn row_panel(&mut self, ui: &mut Ui, atlas: &dyn Atlas, line: Option<&LineAt>) -> bool {
        let Some(k) = self.rows.iter().position(|r| r.choice.is_some()) else {
            return false;
        };
        let row = &mut self.rows[k];
        let ask = Ask {
            subject: Some(format!("value {}", k + 1)),
            said: Some(format!("{} {}", row.name.trim(), row.value.trim()))
                .filter(|s| !s.trim().is_empty()),
        };
        let Some(c) = &mut row.choice else {
            return false;
        };
        match c.panel_ui(ui, atlas, &ask, None, line) {
            crate::components::PanelShown::Open => return true,
            crate::components::PanelShown::Used => {
                row.source = c.source().ok().map(|(s, _)| s);
                row.choice = None;
            }
            crate::components::PanelShown::Cancelled | crate::components::PanelShown::Closed => {
                row.choice = None;
            }
        }
        self.refusal = None;
        false
    }

    /// The panel drawn; what it did.
    pub fn ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas, line: Option<&LineAt>) -> Done {
        // ATL-55.14: the source panel in the panel's place while it is open.
        if let Some(c) = &mut self.source {
            let ask = Ask {
                subject: None,
                said: Some(self.name.trim().to_string()).filter(|n| !n.is_empty()),
            };
            if c.panel_ui(ui, &*atlas, &ask, None, line).drawn() {
                return Done::Open;
            }
        }
        // ATL-85: a row's source panel, in the panel's place too.
        if self.row_panel(ui, &*atlas, line) {
            return Done::Open;
        }
        if self.editing == Some(Editing::Name) {
            return self.rename_ui(ui, atlas);
        }
        let rev = atlas.revision();
        let callers = if self.passed.is_empty() {
            String::new()
        } else {
            let words: Vec<String> = self
                .passed
                .iter()
                .map(|p| p.words_for(&self.base).to_string())
                .collect();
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
        } else if self.of.is_some() {
            format!(
                "For {}: a type of its own, a typedef of its base, each row a #define with its own \
                 source. The type rests on the source at the bottom.",
                self.about
            )
        } else if matches!(self.editing, Some(Editing::Value(_))) {
            format!(
                "{}: its value, its name, your note and its source, changed in one edit.",
                self.about
            )
        } else if self.bound.is_some() {
            format!(
                "For {}. Each row becomes a name of {}.",
                self.about,
                self.bound.clone().unwrap_or_default()
            )
        } else if self.about.is_empty() {
            "Each row becomes a #define.".to_string()
        } else {
            format!("For {}. Each row becomes a #define.", self.about)
        };
        // ATL-85: the rows held to atlas-choices' rules as they are typed; a row the edit was
        // refused at, too. Not recorded (atlas-fake) is no refusal: the edit says it.
        let typing = !freebsd && self.rows.iter().any(|r| !r.empty());
        let checked: Option<Result<RowsChecked, Refusal>> =
            typing.then(|| atlas.value_rows(rev, &self.rows_ask()));
        let checking = matches!(checked, Some(Err(Refusal::Loading)));
        let mut refusals: Vec<RowRefusal> = match &checked {
            Some(Ok(c)) => c.refusals.clone(),
            _ => Vec::new(),
        };
        if let Some((Some(f), why)) = &self.refusal {
            if let Some((row, field)) = row_field(f) {
                if !refusals.iter().any(|r| r.row == row && r.field == field) {
                    refusals.push(RowRefusal {
                        row,
                        field,
                        why: why.clone(),
                    });
                }
            }
        }
        let refusal_of = |row: usize, field: &str| -> Option<String> {
            refusals
                .iter()
                .find(|r| r.row == row && r.field == field)
                .map(|r| crate::words::plain(&r.why))
        };
        // The rows of one's own: each its value and its name, the header's lines of those that
        // say something and stand.
        let preview_lines: Vec<String> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(k, r)| {
                !r.value.trim().is_empty()
                    && !r.name.trim().is_empty()
                    && refusal_of(*k, "value").is_none()
                    && refusal_of(*k, "name").is_none()
            })
            .map(|(_, r)| format!("+ #define {} {}", r.name.trim(), r.value.trim()))
            .collect();
        // decision-24: a family made of one's own names is a type, a typedef of its base.
        let typedef = format!("+ typedef {} {};", self.base.trim(), self.name.trim());
        let row_keys: Vec<[String; 7]> = (0..self.rows.len()).map(keys).collect();
        // What each row's evidence proposes: the line selected, the measured values' sightings,
        // the function's call sites.
        let sites: Vec<(String, Source)> = match &self.of {
            Some(of) if !freebsd => atlas
                .call_sites(rev, of.function())
                .ok()
                .map(|s| sites_proposed(&s))
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let line_words = match line {
            // The image a reading of it cites (a caller corpus's with its corpus), as the source
            // form cites it.
            Some(
                l @ LineAt {
                    address: Some(a), ..
                },
            ) => format!(
                "{}, {a:#x}",
                crate::components::source::CitedImage::of(l).map_or_else(
                    || l.function.library.clone(),
                    |c| atlas_api::in_corpus(c.corpus.as_deref(), &c.image)
                )
            ),
            Some(_) => crate::words::NO_INSTRUCTION.to_string(),
            None => "select a line of the code first".to_string(),
        };
        let row_proposals: Vec<Vec<(String, String, Option<Source>)>> = self
            .rows
            .iter()
            .map(|r| {
                let mut out: Vec<(String, String, Option<Source>)> = Vec::new();
                out.push((CITE_LINE.to_string(), line_words.clone(), None));
                for p in self
                    .proposed
                    .iter()
                    .filter(|p| p.value.trim() == r.value.trim())
                {
                    for s in &p.seen {
                        out.push((
                            crate::words::plain(&s.label),
                            SEEN_HERE.into(),
                            Some(s.pick.clone()),
                        ));
                    }
                }
                for (words, s) in &sites {
                    out.push((words.clone(), "a call site of it".into(), Some(s.clone())));
                }
                out
            })
            .collect();
        let row_sources: Vec<(Option<SourceKind>, String)> = self
            .rows
            .iter()
            .map(|r| match &r.source {
                Some(s) => (
                    Some(crate::components::source_kind_of(s)),
                    crate::words::source_said(s),
                ),
                None => (None, String::new()),
            })
            .collect();
        let row_refusals: Vec<[Option<String>; 3]> = (0..self.rows.len())
            .map(|k| {
                [
                    refusal_of(k, "value"),
                    refusal_of(k, "name"),
                    refusal_of(k, "source"),
                ]
            })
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
        let own_new = self.bound.is_none() && !freebsd;
        // A value edited in place is of the family bound: its name is not asked again.
        if (self.argument.is_none() && self.editing.is_none()) || own_new {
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
            if own_new {
                parts.push(PanelPart::Field(PanelField::new(
                    "family note",
                    FAMILY_NOTE,
                    &self.note,
                )));
            }
            // ATL-86: what the measurement proposes said, and the ways out it leaves unsettled.
            if !self.proposed.is_empty() {
                parts.push(PanelPart::Text(MEASURED_ROWS));
            }
            if let Some(u) = &self.unsettled {
                parts.push(PanelPart::Text(u));
            }
            let droppable = self.rows.len() > 1;
            for (k, row) in self.rows.iter().enumerate() {
                let [title, vk, nk, notek, sk, ek, dk] = &row_keys[k];
                let [rv, rn, rs] = &row_refusals[k];
                fn refused(r: &Option<String>) -> Option<crate::atoms::Refusal<'_>> {
                    r.as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] })
                }
                let measured = self
                    .proposed
                    .iter()
                    .any(|p| p.value.trim() == row.value.trim());
                parts.push(PanelPart::Group {
                    title,
                    tag: measured.then_some(MEASURED_TAG),
                    text: "",
                    fields: vec![
                        PanelField::new(vk, "value", &row.value)
                            .width(96.0)
                            .accessible(vk)
                            .refusal(refused(rv)),
                        PanelField::new(nk, "name", &row.name)
                            .accessible(nk)
                            .refusal(refused(rn)),
                        PanelField::new(notek, VALUE_NOTE, &row.note).accessible(notek),
                    ],
                    marked: rv.is_some() || rn.is_some() || rs.is_some(),
                });
                let (kind, words) = &row_sources[k];
                parts.push(PanelPart::Source {
                    key: sk,
                    label: ITS_SOURCE,
                    row: SourceRow {
                        kind: *kind,
                        text: words,
                        required: true,
                        open: false,
                    },
                    refusal: rs.as_deref(),
                });
                if row.source.is_none() {
                    parts.push(PanelPart::Options {
                        key: ek,
                        title: PROPOSED,
                        options: row_proposals[k]
                            .iter()
                            .map(|(a, b, _)| (a.as_str(), b.as_str()))
                            .collect(),
                        chosen: None,
                        more: Some(ANOTHER_SOURCE),
                    });
                }
                // A value edited in place is the one row: nothing to drop or add.
                if (droppable || !row.empty()) && self.editing.is_none() {
                    parts.push(PanelPart::Link {
                        key: dk,
                        text: DROP,
                    });
                }
            }
            if self.editing.is_none() {
                parts.push(PanelPart::Link {
                    key: "another",
                    text: ANOTHER,
                });
            }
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
        if self.bound.is_none() {
            parts.push(PanelPart::Picks {
                key: "kind",
                options: vec![ONE_AT_A_TIME, FLAGS],
                chosen: Some(match self.kind {
                    SetKind::Enum => 0,
                    SetKind::Flags => 1,
                }),
                more: None,
            });
        }
        // decision-24: the base of a family made of one's own names, after how its values mix.
        if own_new {
            parts.push(PanelPart::Group {
                title: BASE,
                tag: None,
                text: "",
                fields: vec![PanelField::new("base", "base", &self.base).accessible(BASE)],
                marked: false,
            });
        }
        let general = match &self.refusal {
            Some((None, why)) => Some(crate::words::plain(why)),
            Some((Some(f), why)) if f == "source" || f == "base" || f == "note" => {
                Some(crate::words::plain(why))
            }
            _ => None,
        };
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        // Who says so: FreeBSD's first #define, a family's that exists, or the source of what
        // the family of one's own is bound to.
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
        let bound_form = (!freebsd).then(|| self.bound_form()).flatten();
        let offered = self.offered.clone().filter(|_| self.of.is_some());
        match &bound_form {
            Some(of) => {
                self.source
                    .get_or_insert_with(|| SourceChoice::new(of.clone(), offered.clone()))
                    .about(of.clone(), offered);
            }
            None if !freebsd => self.source = None,
            None => {}
        }
        let (kind, words, open) = match (freebsd, &self.source) {
            (false, Some(c)) => source_words(c),
            (false, None) => (None, String::new(), false),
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
        let source_row = (freebsd || self.source.is_some()).then_some(SourceRow {
            kind,
            text: &words,
            required: !freebsd,
            open,
        });
        let title = match (freebsd, &self.of) {
            (true, _) => FROM_FREEBSD,
            (false, Some(_)) => OWN_TYPE,
            (false, None) if self.editing.is_some() => EDIT_VALUE,
            (false, None) => YOUR_OWN,
        };
        let apply = match (&self.mode, self.bound.is_some()) {
            (Mode::Existing(s), _) => format!("Use {s}"),
            (Mode::Freebsd, _) => USE_IT.to_string(),
            (Mode::Own, _) => "Apply".to_string(),
        };
        let bound_needs_values =
            self.argument.is_some() || self.of.is_some() || self.bound.is_some();
        let why_not = match &self.mode {
            Mode::Freebsd if matches!(yielded, Some(Err(Refusal::Loading))) && !self.early => {
                Some(READING)
            }
            Mode::Freebsd if family_source.is_none() && !self.early => {
                Some("needs a header that names a value")
            }
            Mode::Own if own_new && self.of.is_some() && self.name.trim().is_empty() => {
                Some(NEEDS_NAME)
            }
            Mode::Own if checking => Some(CHECKING),
            Mode::Own if !refusals.is_empty() => Some(FIX_ROWS),
            Mode::Own if preview_lines.is_empty() && bound_needs_values => Some(NEEDS_VALUE),
            _ => None,
        };
        let id = Id::new(("family-panel", &self.library, &self.argument, &self.of));
        let badge = match (freebsd, &self.of) {
            (true, _) => "names from FreeBSD's header",
            (false, Some(_)) => "a type of the header",
            (false, None) => "go to the header",
        };
        let action = EditPanel::new(id, title, Destination::Header)
            .badge(badge)
            .about(Some(&about))
            .parts(parts)
            .source(source_row)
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
                            let base = default_base(self.kind, self.base_proposed.as_deref());
                            self.set_base(base);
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
                    other => {
                        // ATL-85: a row's evidence proposed, taken as its source.
                        if let Some(k) = row_keys.iter().position(|keys| keys[5] == other) {
                            match row_proposals[k].get(i) {
                                Some((_, _, Some(s))) => self.rows[k].source = Some(s.clone()),
                                Some((_, _, None)) => {
                                    if let Some(line) = line {
                                        let mut c = SourceChoice::new(self.row_form(), None);
                                        match c.cite(&*atlas, line) {
                                            Ok(_) => self.rows[k].choice = Some(c),
                                            Err(why) => {
                                                self.refusal =
                                                    Some((Some(format!("rows[{k}].source")), why));
                                                return Done::Open;
                                            }
                                        }
                                    }
                                }
                                None => {}
                            }
                        }
                    }
                }
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::Edited(k, text)) => {
                match k.as_str() {
                    "family" => self.name = text,
                    "family note" => self.note = text,
                    "header" => self.header = text,
                    "prefix" => self.prefix = text,
                    "base" => {
                        self.set_base(text);
                        self.base_typed = true;
                    }
                    other => {
                        if let Some(k) = row_keys.iter().position(|keys| keys[1] == other) {
                            self.rows[k].value = text;
                        } else if let Some(k) = row_keys.iter().position(|keys| keys[2] == other) {
                            self.rows[k].name = text;
                        } else if let Some(k) = row_keys.iter().position(|keys| keys[3] == other) {
                            self.rows[k].note = text;
                        }
                    }
                }
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::Link(k)) if k == "another" => {
                self.rows.push(Row::new(String::new()));
                Done::Open
            }
            // ATL-86: a row dropped, proposed or typed; the panel keeps one row to type in.
            Some(PanelAction::Link(k)) if row_keys.iter().any(|keys| keys[6] == k) => {
                if let Some(k) = row_keys.iter().position(|keys| keys[6] == k) {
                    self.rows.remove(k);
                    if self.rows.is_empty() {
                        self.rows.push(Row::new(String::new()));
                    }
                }
                self.refusal = None;
                Done::Open
            }
            // ATL-85: a row's source given or changed, or another than those proposed: its own
            // source panel.
            Some(PanelAction::Link(k)) | Some(PanelAction::More(k)) => {
                if let Some(k) = row_keys
                    .iter()
                    .position(|keys| keys[4] == k || keys[5] == k)
                {
                    let mut c = SourceChoice::new(self.row_form(), None);
                    c.open(if self.rows[k].source.is_some() {
                        Opened::Change
                    } else {
                        Opened::Required
                    });
                    self.rows[k].choice = Some(c);
                }
                Done::Open
            }
            Some(PanelAction::ChangeSource) => {
                if let Some(c) = &mut self.source {
                    c.toggle();
                }
                Done::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => {
                let values = match &checked {
                    Some(Ok(c)) => c.values.clone(),
                    _ => Vec::new(),
                };
                self.apply(atlas, family_source, &values)
            }
            Some(PanelAction::Cancel) => Done::Closed,
            _ => Done::Open,
        }
    }

    /// The family renamed (decision-24: a set is a type): its new name, every place typed or
    /// bound as it that follows, the header's typedef before and after; Apply renames it in one
    /// edit, refused under the field as check refuses a set's name.
    fn rename_ui(&mut self, ui: &mut Ui, atlas: &mut dyn Atlas) -> Done {
        let Some(set) = self.bound.clone() else {
            return Done::Closed;
        };
        let to = self.name.trim().to_string();
        let refusal = self.refused_at("to");
        let general = match &self.refusal {
            Some((f, why)) if f.as_deref() != Some("to") => Some(crate::words::plain(why)),
            _ => None,
        };
        let about = format!(
            "{set} is a type, a typedef of its base. Renamed, every place typed or bound as it \
             follows, in one edit."
        );
        let follows = if self.follows.is_empty() {
            "Nothing is typed or bound as it yet.".to_string()
        } else {
            format!("Follows: {}.", self.follows.join("; "))
        };
        let base = self.base.trim().to_string();
        let lines = [
            format!("typedef {base} {set};"),
            format!("typedef {base} {to};"),
        ];
        let mut parts = vec![
            PanelPart::Field(
                PanelField::new("family", NEW_NAME, &self.name).refusal(
                    refusal
                        .as_deref()
                        .map(|text| crate::atoms::Refusal { text, fixes: &[] }),
                ),
            ),
            PanelPart::Text(&follows),
        ];
        if !to.is_empty() && to != set {
            parts.push(PanelPart::Diff {
                title: "the header gets",
                lines: vec![(Mark::Removed, &lines[0]), (Mark::Added, &lines[1])],
            });
        }
        if let Some(g) = &general {
            parts.push(PanelPart::Refused(g));
        }
        let why_not = (to.is_empty() || to == set).then_some(NEEDS_NEW_NAME);
        let id = Id::new(("family-panel-rename", &self.library, &set));
        let action = EditPanel::new(id, RENAME, Destination::Header)
            .badge("a type of the header")
            .about(Some(&about))
            .parts(parts)
            .apply("Rename it", why_not)
            .show(ui);
        match action {
            Some(PanelAction::Edited(k, text)) if k == "family" => {
                self.name = text;
                self.refusal = None;
                Done::Open
            }
            Some(PanelAction::Apply) if why_not.is_none() => {
                let e = Edit::ConstantRename {
                    library: self.library.clone(),
                    set,
                    to: to.clone(),
                };
                if self.send(atlas, e) {
                    return Done::Made(to);
                }
                Done::Open
            }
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

    /// The source of what the family is bound to, where it takes one: the step's type's, or the
    /// binding's; refused where it is not given.
    fn bound_source(&mut self) -> Result<Option<Source>, ()> {
        let Some(c) = &self.source else {
            return Ok(None);
        };
        match c.source() {
            Ok((s, _)) => Ok(Some(s)),
            Err(r) => {
                self.refuse(r);
                Err(())
            }
        }
    }

    /// The edit the panel makes: a family made from FreeBSD's header, one that exists applied,
    /// or the person's own values (a family made of them, or each a name of the family bound).
    /// `values` are the rows' values as atlas-choices read them ([`Atlas::value_rows`]).
    fn apply(
        &mut self,
        atlas: &mut dyn Atlas,
        family_source: Option<Source>,
        values: &[Option<i64>],
    ) -> Done {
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
            Mode::Own => match self.bound.clone() {
                // Each row a name of the family bound, with its own source and note.
                Some(set) => {
                    for (k, row) in self.rows.iter().enumerate() {
                        if row.empty() {
                            continue;
                        }
                        let (Some(Some(value)), Some(source)) = (values.get(k), &row.source) else {
                            self.refusal = Some((
                                Some(format!("rows[{k}].source")),
                                "no source is given for this value".into(),
                            ));
                            return Done::Open;
                        };
                        let e = Edit::ConstantValue {
                            library: self.library.clone(),
                            set: set.clone(),
                            value: *value,
                            name: row.name.trim().to_string(),
                            source: source.clone(),
                            name_source: row.typed().name_source,
                            note: row.typed().note,
                            // A value edited in place: the value it was, in the same edit.
                            was: match self.editing {
                                Some(Editing::Value(v)) => Some(v),
                                _ => None,
                            },
                        };
                        let against = atlas.revision();
                        if let Err(r) = atlas.command(Command { against, edit: e }) {
                            self.refuse(match r {
                                // Said at the row's field the edit names, else at its value.
                                Refusal::Refused { field, why } => Refusal::Refused {
                                    field: Some(format!(
                                        "rows[{k}].{}",
                                        field
                                            .filter(|f| {
                                                ["value", "name", "source", "name_source"]
                                                    .contains(&f.as_str())
                                            })
                                            .unwrap_or_else(|| "value".into())
                                    )),
                                    why,
                                },
                                other => other,
                            });
                            return Done::Open;
                        }
                    }
                    Done::Made(set)
                }
                // A family of one's own made whole, one edit: bound to the argument, or the
                // step's type (ATL-85).
                None => {
                    let Ok(source) = self.bound_source() else {
                        return Done::Open;
                    };
                    let set = self.name.trim().to_string();
                    let e = Edit::ConstantOwn {
                        library: self.library.clone(),
                        set: set.clone(),
                        kind: self.kind,
                        base: self.base.trim().to_string(),
                        note: Some(self.note.trim().to_string()).filter(|n| !n.is_empty()),
                        rows: self.rows.iter().map(Row::typed).collect(),
                        of: self.of.clone(),
                        bind: if self.of.is_some() { None } else { target },
                        source,
                    };
                    if self.send(atlas, e) {
                        return Done::Made(set);
                    }
                    Done::Open
                }
            },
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
        assert_eq!(parse_value("-0x7fffde00"), Some(-0x7fff_de00));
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

    /// ATL-85: a refusal of the edit names its row and field. The controls: a field of no row,
    /// and a row with no field.
    #[test]
    fn a_refusal_names_its_row_and_field() {
        assert_eq!(row_field("rows[2].source"), Some((2, "source".into())));
        assert_eq!(row_field("rows[0].value"), Some((0, "value".into())));
        assert_eq!(row_field("rows[1].name_source"), Some((1, "name".into())));
        assert_eq!(row_field("source"), None);
        assert_eq!(row_field("rows[x].name"), None);
        assert_eq!(row_field("rows[1]"), None);
    }

    /// atl-107.88: a base proposed without a sign stays so, and a row of a value callers pass is the
    /// number that the base takes, whichever base is picked. The control: a row typed stays.
    #[test]
    fn a_row_of_a_passed_value_follows_the_base() {
        let base = |kind, proposed| default_base(kind, Some(proposed));
        assert_eq!(base(SetKind::Enum, "uint32_t"), "uint32_t");
        assert_eq!(base(SetKind::Enum, "int64_t"), "int64_t");
        assert_eq!(base(SetKind::Flags, "int32_t"), "uint32_t");
        let mut panel = FamilyPanel::blank("libSceTiny");
        panel.passed = vec![PassedValue {
            value: -0x7fff_de00,
            words: "-0x7fffde00".into(),
            sites: 1,
            name: None,
            by_base: vec![("uint32_t".into(), "0x80002200".into())],
        }];
        panel.rows = vec![Row::new("-0x7fffde00".into()), Row::new("16".into())];
        for (base, shown) in [("uint32_t", "0x80002200"), ("int32_t", "-0x7fffde00")] {
            panel.set_base(base.into());
            assert_eq!(panel.rows[0].value, shown, "{base}");
            assert_eq!(panel.rows[1].value, "16");
        }
    }

    /// atl-107.93: a name taken from a constant of the system's files keeps its source while it
    /// stays. The control: another name has none.
    #[test]
    fn a_taken_name_keeps_its_source_until_it_changes() {
        let source = Source::SonyConstant {
            image: "system/common/lib/Sce.Tiny.dll.sprx".into(),
            platform: "ps4".into(),
            firmware: "11.00".into(),
            of: "Sce.Tiny.Users".into(),
            field: "UserIdSystem".into(),
            value: "0xFF".into(),
            integer: "int32_t".into(),
            model: None,
        };
        let name = "SCE_TINY_USER_ID_SYSTEM";
        let mut row = Row::new("255".into());
        row.name = format!(" {name} ");
        row.taken = Some((name.into(), source.clone()));
        assert_eq!(row.typed().name_source, Some(source));
        row.name = "SCE_TINY_USER_ID_ALL".into();
        assert_eq!(row.typed().name_source, None);
    }
}
