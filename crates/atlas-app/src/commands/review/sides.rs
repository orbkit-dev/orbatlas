// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The two sides of a review, each opened as a project and kept open between the functions asked
//! of them (atl-107.65). Opening a side reads every library's names before the first function is
//! answered; the next function costs its own.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use atlas_api::{
    Atlas, DiffKind, DiffLine, ReviewChange, ReviewDetail, ReviewFunctionId, ReviewSide,
};

use super::{choices, lines, open_side, OTHER};
use crate::api::App;
use crate::launch::Inputs;

/// What the sides of a review are opened from: the same for every thread that opens them.
pub(crate) struct Laid {
    /// The project's inputs on the platform the review is of.
    pub inputs: Inputs,
    pub base_dir: PathBuf,
    pub head_dir: PathBuf,
    pub base_library: String,
    pub head_library: String,
    /// The libraries it changes.
    pub changed: BTreeSet<String>,
    /// ATL-72: the PS5 libraries whose files changed, where the review is of PS4 too.
    pub other: BTreeSet<String>,
    /// The C read on each side, a function's once whichever thread reads it.
    base_c: crate::code::SharedC,
    head_c: crate::code::SharedC,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Base,
    Head,
}

/// The version a pair of sides is opened on.
#[derive(Clone, PartialEq, Eq)]
enum On {
    /// The platform the review is of, at its reference.
    Review,
    /// PS5, where the review is of PS4 and PS5's files change.
    Other,
    /// A function's own.
    Version { platform: String, firmware: String },
}

impl On {
    fn of(id: &ReviewFunctionId) -> On {
        On::Version {
            platform: id.platform.clone(),
            firmware: id.firmware.clone(),
        }
    }
}

impl Laid {
    pub fn new(
        inputs: Inputs,
        (base_dir, base_library): (PathBuf, String),
        (head_dir, head_library): (PathBuf, String),
        changed: BTreeSet<String>,
        other: BTreeSet<String>,
    ) -> Laid {
        Laid {
            inputs,
            base_dir,
            head_dir,
            base_library,
            head_library,
            changed,
            other,
            base_c: Default::default(),
            head_c: Default::default(),
        }
    }

    pub fn base(&self) -> Result<App, String> {
        self.open(&On::Review, Which::Base, &self.base_library)
    }

    pub fn head(&self) -> Result<App, String> {
        self.open(&On::Review, Which::Head, &self.head_library)
    }

    /// The base on PS5, where PS5's files changed; it may measure nothing there.
    pub fn other_base(&self) -> Result<App, String> {
        self.open(&On::Other, Which::Base, &self.other_library(Which::Base)?)
    }

    pub fn other_head(&self) -> Result<App, String> {
        self.open(&On::Other, Which::Head, &self.other_library(Which::Head)?)
    }

    fn other_library(&self, which: Which) -> Result<String, String> {
        let (dir, shown) = self.side(which);
        let measured = atlas_generate::generate::measured_libraries(&dir.join("measured/ps5"));
        self.other
            .iter()
            .find(|l| measured.contains(*l))
            .cloned()
            .or_else(|| measured.into_iter().next())
            .ok_or_else(|| format!("the {shown} side measures no library on PS5"))
    }

    fn side(&self, which: Which) -> (&Path, &'static str) {
        match which {
            Which::Base => (&self.base_dir, "base"),
            Which::Head => (&self.head_dir, "head"),
        }
    }

    fn open(&self, on: &On, which: Which, library: &str) -> Result<App, String> {
        let (dir, shown) = self.side(which);
        let mut inputs = self.inputs.clone();
        inputs.shared_c = Some(match which {
            Which::Base => self.base_c.clone(),
            Which::Head => self.head_c.clone(),
        });
        match on {
            On::Review => {}
            On::Other => inputs.platform = Some(OTHER.to_string()),
            On::Version { platform, firmware } => {
                inputs.platform = Some(platform.clone());
                inputs.firmware = (!firmware.is_empty()).then(|| firmware.clone());
            }
        }
        open_side(&inputs, dir, library, shown)
    }
}

/// A detail that shows nothing, and why.
pub(super) fn only(change: usize, why: String) -> ReviewDetail {
    ReviewDetail {
        change,
        header: Vec::new(),
        manual: Vec::new(),
        c: Vec::new(),
        c_rows: Vec::new(),
        before_name: None,
        before_c: Vec::new(),
        choices: Vec::new(),
        open_items: Vec::new(),
        after_c: Vec::new(),
        after_image: None,
        renamed: Vec::new(),
        c_unread: Vec::new(),
        notes: vec![why],
    }
}

/// How many versions a thread keeps the sides open on: opening another lets go of the one asked
/// least recently.
pub(super) const VERSIONS: usize = 2;

/// The sides one thread has open, each on the versions asked last.
pub(crate) struct Open {
    laid: Arc<Laid>,
    /// The base and the head on a version, the one asked last at the end.
    pairs: Vec<(On, [Option<App>; 2])>,
    /// How many sides were opened.
    #[cfg(test)]
    opened: usize,
}

impl Open {
    pub fn new(laid: Arc<Laid>) -> Open {
        Open {
            laid,
            pairs: Vec::new(),
            #[cfg(test)]
            opened: 0,
        }
    }

    #[cfg(test)]
    pub fn opened(&self) -> usize {
        self.opened
    }

    #[cfg(test)]
    pub fn versions(&self) -> usize {
        self.pairs.len()
    }

    /// A side on `on` with `library` shown, opened where it was not.
    fn side(&mut self, on: &On, which: Which, library: &str) -> Result<&App, String> {
        let kept = self.pairs.iter().position(|(o, _)| o == on);
        let pair = match kept {
            Some(i) => self.pairs.remove(i),
            None => {
                if self.pairs.len() == VERSIONS {
                    self.pairs.remove(0);
                }
                (on.clone(), [None, None])
            }
        };
        self.pairs.push(pair);
        let (_, pair) = self.pairs.last_mut().expect("pushed");
        let slot = &mut pair[which as usize];
        match slot {
            Some(side) => side
                .show(library)
                .map_err(|e| format!("the {} side: {e}", self.laid.side(which).1))?,
            None => {
                *slot = Some(self.laid.open(on, which, library)?);
                #[cfg(test)]
                {
                    self.opened += 1;
                }
            }
        }
        Ok(slot.as_ref().expect("opened"))
    }

    fn pair(&mut self, on: &On, base: &str, head: &str) -> Result<(&App, &App), String> {
        self.side(on, Which::Base, base)?;
        self.side(on, Which::Head, head)?;
        match self.pairs.last() {
            Some((_, [Some(base), Some(head)])) => Ok((base, head)),
            _ => Err("the sides are not open".into()),
        }
    }

    /// The head on a function's own version, its library shown.
    pub fn head_of(&mut self, id: &ReviewFunctionId) -> Result<&App, String> {
        self.side(&On::of(id), Which::Head, &id.function.library)
    }

    /// The sides opened for `id` before it is asked, with what every function of them needs.
    pub fn warm(&mut self, id: &ReviewFunctionId) {
        let library = &id.function.library;
        if let Ok((base, head)) = self.pair(&On::of(id), library, library) {
            for side in [base, head] {
                side.with_preview(|p, g| p.manuals(g, library).map(|_| ()))
                    .ok();
            }
        }
    }

    /// Every call site of a function of the review, on the function's own platform and firmware
    /// whatever the project is opened on, its callers named as the pull request names them
    /// (atl-107.64).
    pub fn call_sites(
        &mut self,
        id: &ReviewFunctionId,
    ) -> Result<atlas_api::CallSites, atlas_api::Refusal> {
        let top = format!("{}/", self.laid.head_dir.display());
        let side = self
            .head_of(id)
            .map_err(|why| atlas_api::Refusal::NotFound { why })?;
        let mut sites = side.call_sites(side.revision(), &id.function)?;
        for problem in &mut sites.problems {
            *problem = problem.replace(&top, "");
        }
        Ok(sites)
    }

    /// A function of the review opened, its C not aligned with the base's: its library's headers
    /// and its manual page compared, and its C on each side. `changes` are those it is of.
    pub fn function(
        &mut self,
        function: &atlas_api::ReviewFunction,
        changes: &[ReviewChange],
    ) -> ReviewDetail {
        let id = &function.id;
        // Named as the head names it, whether or not the review has come to its name yet.
        let named = self
            .pair(&On::of(id), &id.function.library, &id.function.library)
            .ok()
            .and_then(|(_, head)| head.review_function_name(&id.function).ok().flatten());
        let change = ReviewChange {
            id: function.changes.first().copied().unwrap_or(0),
            library: id.function.library.clone(),
            file: String::new(),
            kind: atlas_api::ChangeKind::Function,
            subject: named.unwrap_or_else(|| function.name.clone()),
            state: atlas_api::ChangeState::Changed,
            function: Some(id.function.clone()),
            owner: Some(id.clone()),
            fields: vec![],
            choices: changes
                .iter()
                .flat_map(|c| {
                    let of = choice_function(c, id);
                    c.choices.iter().cloned().map(move |mut choice| {
                        choice.function.clone_from(&of);
                        choice
                    })
                })
                .collect(),
            sources: vec![],
        };
        self.detail(&change)
    }

    /// A detail's C aligned with the base's.
    pub fn aligned(&self, mut detail: ReviewDetail) -> ReviewDetail {
        // Not known on a side, it is compared with nothing.
        if !detail.c_unread.is_empty() {
            return detail;
        }
        let top = format!("{}/", self.laid.head_dir.display());
        let text = detail
            .after_c
            .iter()
            .map(|line| {
                line.tokens
                    .iter()
                    .map(|t| t.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
            .replace(&top, "");
        let after: Vec<_> = text.lines().map(str::to_string).collect();
        let (rows, fallback) = lines::c_alignment(&detail.before_c, &after);
        detail.c = lines::c_diff(&rows);
        detail.c_rows = rows;
        if fallback {
            detail.notes.push(lines::C_ALIGNMENT_FALLBACK.into());
        }
        detail
    }

    /// A change opened, its C not aligned with the base's.
    pub fn detail(&mut self, change: &ReviewChange) -> ReviewDetail {
        let only = |why: &str| only(change.id, why.to_string());
        // ATL-72: a set of functions has no header of its own.
        if change.kind == atlas_api::ChangeKind::Set {
            return only("a set of functions is of no one library: no header of its own");
        }
        let of = Arc::clone(&self.laid);
        let on_other = change
            .library
            .split_once('/')
            .is_some_and(|(p, _)| p == OTHER);
        let opened = match &change.owner {
            Some(id) => self.pair(&On::of(id), &id.function.library, &id.function.library),
            // ATL-72: a change of PS5's files is shown from the sides opened on PS5.
            None if on_other && of.inputs.platform() != OTHER => {
                let libraries = (!of.other.is_empty())
                    .then(|| {
                        Some((
                            of.other_library(Which::Base).ok()?,
                            of.other_library(Which::Head).ok()?,
                        ))
                    })
                    .flatten();
                match libraries.map(|(base, head)| self.pair(&On::Other, &base, &head)) {
                    Some(Ok(sides)) => Ok(sides),
                    _ => return only("HEAD measures nothing on PS5: there is no before to show"),
                }
            }
            None => self.pair(&On::Review, &of.base_library, &of.head_library),
        };
        let (base, head) = match opened {
            Ok(sides) => sides,
            Err(why) => return only(&why),
        };
        let mut notes = Vec::new();
        let library = change.library.rsplit('/').next().unwrap_or(&change.library);
        let headers = |side: &App| {
            side.with_preview(|p, g| {
                let tree = atlas_generate::platform::Target::of_dir(&g.paths.measured);
                p.headers(g, library).map(|h| (tree, h))
            })
            .map_err(|r| r.to_string())
            .and_then(|h| h)
        };
        // A file's change shows its library's header whole where it differs, not a word of it.
        let word = if change.kind == atlas_api::ChangeKind::File {
            String::new()
        } else {
            change
                .subject
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .to_string()
        };
        let mut header = Vec::new();
        match (headers(base), headers(head)) {
            (Ok((_, b)), Ok((tree, h))) => {
                let mut names: Vec<&String> = b.keys().collect();
                for n in h.keys() {
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
                for n in names {
                    let (x, y) = (
                        b.get(n).map_or("", String::as_str),
                        h.get(n).map_or("", String::as_str),
                    );
                    let d = lines::mentioning(lines::diff(x, y, 3), &word);
                    if !d.is_empty() {
                        header.push(DiffLine {
                            kind: DiffKind::Skipped,
                            text: format!("include/{}", tree.header(n)),
                        });
                        header.extend(d);
                    }
                }
                if header.is_empty() {
                    notes.push(format!("{library}'s headers are the same on both sides"));
                }
            }
            (b, h) => {
                for (side, r) in [("base", b), ("pull request", h)] {
                    if let Err(e) = r {
                        notes.push(format!("the {side}'s headers: {e}"));
                    }
                }
            }
        }
        let mut manual = Vec::new();
        let mut before_name = None;
        let mut before_c = Vec::new();
        let mut after_c = Vec::new();
        let mut after_image = None;
        let mut after_subjects = Vec::new();
        let mut before_code = Vec::new();
        let mut before_subjects = Vec::new();
        let mut open_items = Vec::new();
        let mut c_unread = Vec::new();
        if let Some(f) = &change.function {
            before_name = base
                .review_function_name(f)
                .ok()
                .map(|name| name.unwrap_or_else(|| f.function.clone()));
            let page = |side: &App| -> Option<String> {
                side.with_preview(|p, g| p.manuals(g, library))
                    .ok()?
                    .ok()?
                    .into_iter()
                    .find(|m| m.nid == f.function)
                    .map(|m| m.text)
            };
            match (page(base), page(head)) {
                (None, None) => {
                    notes.push("no manual page is generated for it on either side".into())
                }
                (b, h) => {
                    manual = lines::diff(b.as_deref().unwrap_or(""), h.as_deref().unwrap_or(""), 3);
                    if manual.is_empty() {
                        notes.push("its manual page is the same on both sides".into());
                    }
                }
            }
            let shown = |dir: &Path, l: Vec<String>| -> Vec<String> {
                let d = format!("{}/", dir.display());
                l.into_iter().map(|x| x.replace(&d, "")).collect()
            };
            let mut c_side = |side: &App, dir: &Path, name: &str| match c_of(side, f) {
                Ok(c) => {
                    let text = shown(
                        dir,
                        c.lines
                            .iter()
                            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect())
                            .collect(),
                    );
                    if name == "pull request" {
                        match side.review_choice_subjects(&c) {
                            Ok(subjects) => after_subjects = subjects,
                            Err(why) => notes.push(format!("the pull request's C subjects: {why}")),
                        }
                        after_c = c.lines;
                        after_image = c.image;
                    } else {
                        match side.review_base_subjects(&c) {
                            Ok(subjects) => before_subjects = subjects,
                            Err(why) => notes.push(format!("the base's C subjects: {why}")),
                        }
                        before_code = c.lines;
                    }
                    Some(text.join("\n"))
                }
                Err(e) => {
                    if atlas_decomp::decomp::failed(&e) {
                        c_unread.push(match name {
                            "base" => ReviewSide::Before,
                            _ => ReviewSide::After,
                        });
                    }
                    notes.push(format!("the {name}'s C: {e}"));
                    None
                }
            };
            let before = c_side(base, &of.base_dir, "base");
            let after = c_side(head, &of.head_dir, "pull request");
            match head.review_open_items(f) {
                Ok(items) => open_items = items,
                Err(why) => notes.push(format!("the pull request's open items: {why}")),
            }
            if !c_unread.is_empty() {
                // Asked again, it is read again.
                base.forget_c_failures();
                head.forget_c_failures();
            }
            if before == after && before.is_some() {
                notes.push("its C is the same on both sides".into());
            }
            before_c = before
                .as_deref()
                .unwrap_or("")
                .lines()
                .map(str::to_string)
                .collect();
        } else {
            notes.push(format!(
                "a {} is of no one function: its header is shown",
                change.kind.words()
            ));
        }
        // What could not be shown names a side's file from the side's top.
        let tops = [&of.base_dir, &of.head_dir];
        let notes = notes
            .into_iter()
            .map(|n| {
                tops.iter()
                    .fold(n, |n, d| n.replace(&format!("{}/", d.display()), ""))
            })
            .collect();
        let mut choices = change.choices.clone();
        let renamed = choices::locate(
            &mut choices,
            after_image.as_deref(),
            &after_c,
            &after_subjects,
        );
        choices::guess(&mut choices, &before_code, &before_subjects);
        ReviewDetail {
            change: change.id,
            header,
            manual,
            c: Vec::new(),
            c_rows: Vec::new(),
            before_name,
            before_c,
            choices,
            open_items,
            after_c,
            after_image,
            renamed,
            c_unread,
            notes,
        }
    }
}

/// The C of `f` on a side, as lines of text; why not, where it has none.
fn c_of(side: &App, f: &atlas_api::FunctionId) -> Result<atlas_api::FunctionC, String> {
    let c = side.function_c(side.revision(), f).map_err(|r| match r {
        atlas_api::Refusal::NotFound { why } => format!(
            "not found in {}: {why}",
            f.image.as_deref().unwrap_or("its base image")
        ),
        other => other.to_string(),
    })?;
    Ok(c)
}

/// The function a change's choices are of, in the detail of `id`: its one owner, or where an
/// entry serves several firmwares (so names no one owner) the function it is of, on `id`'s.
pub(super) fn choice_function(
    change: &ReviewChange,
    id: &atlas_api::ReviewFunctionId,
) -> Option<atlas_api::ReviewFunctionId> {
    if change.owner.is_some() {
        return change.owner.clone();
    }
    let f = change.function.as_ref()?;
    if f.library == id.function.library && f.function == id.function.function {
        return Some(id.clone());
    }
    Some(atlas_api::ReviewFunctionId {
        function: f.clone(),
        ..id.clone()
    })
}
