// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! `include/libc-report.md`: every export without the `sce` prefix, held to FreeBSD's prototype for
//! it (ps4-abi ABI-51, decision-17). The headers declare only Sony's own API, so a name libc declares is
//! checked here instead: whether each pinned tree's manual page agrees with what was measured, and
//! every fact it contradicts. orbsdk reads it; nothing here declares or links anything.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value;

use atlas_format::measured::{self as model, FunctionRecord};

use atlas_external::freebsd_compare::disagreements;
use atlas_external::freebsd_man::Prototype;

/// One pinned FreeBSD tree's prototypes, by function name, and how the report names the tree.
pub struct Tree {
    pub label: String,
    pub pages: BTreeMap<String, Vec<Prototype>>,
}

/// Every pinned tree, scanned, in pins.toml's order. ⚠ A tree not fetched is an error, never a tree
/// left out: a report missing a tree would read as that tree having no page.
pub fn pinned_trees(trees: &[atlas_external::Tree]) -> Result<Vec<Tree>, String> {
    let mut out = Vec::new();
    for tree in trees {
        let dir = tree.checkout()?;
        out.push(Tree {
            label: tree.label(),
            pages: atlas_external::freebsd_man::scan(dir)?,
        });
    }
    Ok(out)
}

/// The report `ps4-abi libc-report` writes now, over every library in `measured`, with ps4libdoc's
/// names from `external` and the `pinned` trees and LLVM.
pub fn current(measured: &Path, external: &Path, pinned: &crate::Pinned) -> Result<String, String> {
    let trees = pinned_trees(&pinned.trees)?;
    let versions = crate::libc_versions::Versions::load(&pinned.trees, &pinned.bin)?;
    let libraries = crate::generate::measured_libraries(measured);
    report(measured, external, &libraries, &trees, versions.as_ref())
}

fn prototype_text(p: &Prototype) -> String {
    let mut params: Vec<String> = p
        .params
        .iter()
        .map(|q| match &q.name {
            Some(n) if q.ty.contains('[') && !q.ty.contains('(') => {
                let (base, bound) = q.ty.split_at(q.ty.find('[').unwrap_or(0));
                format!("{} {n}{bound}", base.trim_end())
            }
            Some(n) if q.ty.ends_with('*') => format!("{}{n}", q.ty),
            Some(n) => format!("{} {n}", q.ty),
            None => q.ty.clone(),
        })
        .collect();
    if p.variadic {
        params.push("...".into());
    }
    format!(
        "{} {}({})",
        p.returns.as_deref().unwrap_or("?"),
        p.name,
        params.join(", ")
    )
}

/// What was measured of a function that a prototype could contradict, as one line.
fn measured_text(record: &Value) -> String {
    let record = record.function();
    let shown = |n: Option<u64>| n.map_or_else(|| "-".to_string(), |n| n.to_string());
    let mut parts = Vec::new();
    let arity = record.arity.as_ref();
    parts.push(format!(
        "integer floor {}, ceiling {}",
        shown(arity.and_then(|a| a.floor.as_ref()).map(|f| f.value)),
        shown(arity.and_then(|a| a.ceiling.as_ref()).map(|c| c.value))
    ));
    let floats = record.float_arity.as_ref().and_then(|a| a.ceiling.as_ref());
    if let Some(c) = floats {
        parts.push(format!("float ceiling {}", c.value));
    }
    match record.variadic.as_ref().map(|v| v.value) {
        Some(true) => parts.push("variadic".into()),
        Some(false) => parts.push("not variadic".into()),
        None => {}
    }
    let classes = [&record.classes, &record.caller_classes]
        .into_iter()
        .flatten()
        .flatten()
        .filter(|c| matches!(c.class.as_str(), "pointer" | "int"))
        .count();
    parts.push(format!("{classes} parameter class(es) shown by a use"));
    parts.join("; ")
}

// One tree's pages, the page an export takes, and the rule that makes an export libc's
// (ps4-abi decision-17) or Sony's own (ps4-abi decision-19): atlas-choices', which the names check holds a names
// entry to by the same rule.
use atlas_choices::libc::{libc_page, page_in, Pages};

/// What one tree's page says of one export: agrees, disagrees, or there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    NoPage,
    Agrees,
    Disagrees,
}

impl Verdict {
    pub fn word(self) -> &'static str {
        match self {
            Verdict::NoPage => "no page",
            Verdict::Agrees => "agrees",
            Verdict::Disagrees => "disagrees",
        }
    }
}

/// One export under one tree: this report's computation, which progress and the site show too.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TreeVerdict {
    /// The tree's label, `FreeBSD 11 @ <commit>`.
    pub tree: String,
    pub verdict: Verdict,
    /// The page's prototype as it writes it, where there is a page.
    pub prototype: Option<String>,
    /// `<page>:<line>`, where there is a page.
    pub page: Option<String>,
    /// The page is the one for the name without its leading underscores.
    pub plain: bool,
    /// Each fact the page contradicts; empty unless it disagrees.
    pub wrong: Vec<String>,
    /// What agreeing leaves a person to know ([`atlas_external::freebsd_compare::remarks`], ps4-abi ABI-147).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remarks: Vec<String>,
    /// The page's type of each integer argument, by position, where there is a page: what a
    /// measured layout of that argument is held to (ps4-abi ABI-146).
    #[serde(skip)]
    pub param_types: Option<Vec<Option<String>>>,
}

/// What every tree of `trees` (label, prototypes), in pins.toml's order, says of the export `name`
/// measured as `record` (its record in `measured/`, overlaid with its corpora).
pub fn verdicts<'t>(
    trees: impl IntoIterator<Item = (&'t str, &'t Pages)>,
    name: &str,
    record: &Value,
) -> Vec<TreeVerdict> {
    trees
        .into_iter()
        .map(|(label, pages)| match page_in(pages, name) {
            None => TreeVerdict {
                tree: label.to_string(),
                verdict: Verdict::NoPage,
                prototype: None,
                page: None,
                plain: false,
                wrong: Vec::new(),
                remarks: Vec::new(),
                param_types: None,
            },
            Some((p, plain)) => {
                let wrong = disagreements(p, record);
                let remarks = atlas_external::freebsd_compare::remarks(p, record);
                TreeVerdict {
                    tree: label.to_string(),
                    verdict: if wrong.is_empty() {
                        Verdict::Agrees
                    } else {
                        Verdict::Disagrees
                    },
                    prototype: Some(prototype_text(p)),
                    page: Some(format!("{}:{}", p.page, p.line)),
                    plain,
                    wrong,
                    remarks,
                    param_types: Some(
                        (0..p.params.len())
                            .map(|i| {
                                atlas_external::freebsd_compare::integer_index(
                                    p.params.iter().map(|q| q.ty.as_str()),
                                    i,
                                )
                                .map(|j| p.params[j].ty.clone())
                            })
                            .collect(),
                    ),
                }
            }
        })
        .collect()
}

/// One parameter of libc's declaration, as the page writes it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LibcParam {
    /// The type with the name taken out: `pthread_once_t *`, `void (*)(void)`.
    #[serde(rename = "type")]
    pub ty: String,
    pub name: Option<String>,
    /// The parameter as C declares it: `void (*init_routine)(void)`.
    pub text: String,
}

/// libc's declaration of an export linked by libc (ps4-abi decision-17), from the first tree whose page
/// agrees with what was measured (ps4-abi ABI-159). Never written into a header: libc declares it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LibcDeclaration {
    /// The export's own name, which the prototype declares.
    pub name: String,
    /// The tree's label, `FreeBSD 11 @ <commit>`.
    pub tree: String,
    /// `<page>:<line>`.
    pub page: String,
    /// The page is the one for the name without its leading underscores.
    pub plain: bool,
    /// The page's return type; `None` where its SYNOPSIS gives none.
    pub returns: Option<String>,
    pub params: Vec<LibcParam>,
    pub variadic: bool,
    /// The prototype as C declares it, under the export's name.
    pub prototype: String,
}

/// What libc-report says of an export linked by libc, as one declaration: the agreeing page's, or
/// the first page that disagrees, and then nothing is declared.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum LibcDeclared {
    Agrees(LibcDeclaration),
    Disagrees {
        tree: String,
        page: String,
        prototype: String,
        /// Each fact the page contradicts.
        wrong: Vec<String>,
    },
}

impl LibcDeclared {
    /// The declaration, where the page agrees.
    pub fn agreed(&self) -> Option<&LibcDeclaration> {
        match self {
            LibcDeclared::Agrees(d) => Some(d),
            LibcDeclared::Disagrees { .. } => None,
        }
    }
}

/// `ty name` as C declares it: the name inside a function pointer's `(*)`, before an array's
/// bound, against a pointer's star.
pub fn c_param(ty: &str, name: Option<&str>) -> String {
    let Some(n) = name else {
        return ty.to_string();
    };
    if let Some(at) = ty.find("(*)") {
        return format!("{}(*{n}){}", &ty[..at], &ty[at + 3..]);
    }
    if ty.contains('[') {
        let (base, bound) = ty.split_at(ty.find('[').unwrap_or(0));
        return format!("{} {n}{bound}", base.trim_end());
    }
    if ty.ends_with('*') {
        format!("{ty}{n}")
    } else {
        format!("{ty} {n}")
    }
}

/// libc's declaration of the export `name` measured as `record`, from libc-report's own verdicts
/// over `trees` in pins.toml's order ([`verdicts`]): the first agreeing tree's page where no tree
/// disagrees, else the first disagreeing tree's contradictions. `None` for an export no pinned tree
/// makes libc's ([`libc_page`]). The one reading serve, the steps and the decompiler's prototypes
/// share (ps4-abi ABI-159).
pub fn libc_declaration<'t>(
    trees: impl IntoIterator<Item = (&'t str, &'t Pages)>,
    name: &str,
    record: &Value,
) -> Option<LibcDeclared> {
    let trees: Vec<(&str, &Pages)> = trees.into_iter().collect();
    libc_page(trees.iter().map(|(_, p)| *p), name)?;
    let verdicts = verdicts(trees.iter().copied(), name, record);
    if let Some(v) = verdicts.iter().find(|v| v.verdict == Verdict::Disagrees) {
        return Some(LibcDeclared::Disagrees {
            tree: v.tree.clone(),
            page: v.page.clone().unwrap_or_default(),
            prototype: v.prototype.clone().unwrap_or_default(),
            wrong: v.wrong.clone(),
        });
    }
    let (i, v) = verdicts
        .iter()
        .enumerate()
        .find(|(_, v)| v.verdict == Verdict::Agrees)?;
    declaration_in(&v.tree, trees[i].1, name).map(LibcDeclared::Agrees)
}

/// The libraries whose exports are libc's own, which orbsdk builds from FreeBSD over libkernel and
/// ps4-abi measures none of (ps4-abi decision-37).
pub const LIBC_LIBRARIES: &[&str] = &["libSceLibcInternal", "libc"];

/// The page's declaration of `name` for a function nothing measures, so nothing checks it (an
/// import from [`LIBC_LIBRARIES`], ps4-abi ABI-162): the first tree in pins.toml's order whose pages have
/// it. `None` for a name no pinned tree makes libc's ([`libc_page`]).
pub fn libc_unchecked<'t>(
    trees: impl IntoIterator<Item = (&'t str, &'t Pages)>,
    name: &str,
) -> Option<LibcDeclaration> {
    let trees: Vec<(&str, &Pages)> = trees.into_iter().collect();
    let (i, _) = libc_page(trees.iter().map(|(_, p)| *p), name)?;
    declaration_in(trees[i].0, trees[i].1, name)
}

/// The declaration `pages` of the tree labelled `tree` give `name`.
fn declaration_in(tree: &str, pages: &Pages, name: &str) -> Option<LibcDeclaration> {
    let (p, plain) = page_in(pages, name)?;
    let params: Vec<LibcParam> = p
        .params
        .iter()
        .map(|q| LibcParam {
            ty: q.ty.clone(),
            name: q.name.clone(),
            text: c_param(&q.ty, q.name.as_deref()),
        })
        .collect();
    let mut list: Vec<String> = params.iter().map(|q| q.text.clone()).collect();
    if p.variadic {
        list.push("...".into());
    }
    if list.is_empty() {
        list.push("void".into());
    }
    Some(LibcDeclaration {
        name: name.to_string(),
        tree: tree.to_string(),
        page: format!("{}:{}", p.page, p.line),
        plain,
        prototype: match &p.returns {
            Some(r) => format!("{}({})", c_param(r, Some(name)), list.join(", ")),
            None => format!("{name}({})", list.join(", ")),
        },
        returns: p.returns.clone(),
        params,
        variadic: p.variadic,
    })
}

/// `FreeBSD 11 @ x agrees; FreeBSD 9 @ y no page`: [`verdicts`] in one line.
pub fn verdicts_line(verdicts: &[TreeVerdict]) -> String {
    verdicts
        .iter()
        .map(|v| format!("{} {}", v.tree, v.verdict.word()))
        .collect::<Vec<_>>()
        .join("; ")
}

/// The anchor of the report's entry for `name` of `library`: `libkernel-_open`.
pub fn anchor(library: &str, name: &str) -> String {
    format!("{library}-{name}")
}

/// One export in the report.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Export {
    pub name: String,
    pub nid: String,
    /// What was measured that a prototype could contradict, as one line.
    pub measured: String,
    pub trees: Vec<TreeVerdict>,
    /// For a libc export (one a pinned tree has a page for, [`libc_page`]): where it differs from
    /// FreeBSD 11 (ps4-abi ABI-146). `None` for Sony's own.
    pub against: Option<crate::libc_versions::Against>,
}

/// One library's exports without the sce prefix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Section {
    pub library: String,
    /// The sentence under the library's heading: how many, and where they were measured.
    pub lede: String,
    pub exports: Vec<Export>,
}

/// The whole report as data: [`report`] writes it as Markdown, the site as a page.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Report {
    pub trees: Vec<String>,
    pub sections: Vec<Section>,
}

impl Report {
    /// `(total, agree, disagree, no page)`: an export disagrees where one tree's page does, agrees
    /// where one agrees and none disagrees.
    pub fn totals(&self) -> (usize, usize, usize, usize) {
        let (mut total, mut agree, mut disagree, mut no_page) = (0, 0, 0, 0);
        for e in self.sections.iter().flat_map(|s| &s.exports) {
            total += 1;
            let any = |v: Verdict| e.trees.iter().any(|t| t.verdict == v);
            if any(Verdict::Disagrees) {
                disagree += 1;
            } else if any(Verdict::Agrees) {
                agree += 1;
            } else {
                no_page += 1;
            }
        }
        (total, agree, disagree, no_page)
    }

    /// The paragraphs above the libraries, the line of totals last.
    pub fn preamble(&self) -> Vec<String> {
        let (total, agree, disagree, no_page) = self.totals();
        vec![
            "The headers in `include/orbis/` declare only Sony's own API, the names with the `sce` \
             prefix (decision-17). Every other export is declared by libc. This report holds each of \
             them to FreeBSD's manual page for it, in every tree `pins.toml` pins: whether the page's \
             prototype agrees with what was measured, and each fact it contradicts."
                .into(),
            "⚠ \"Agrees\" means no measured fact contradicts the page. A fact nothing measured \
             contradicts nothing, so an export with little measured agrees easily. The return type is \
             not compared: nothing here measures what it means."
                .into(),
            format!("Trees: {}.", self.trees.join(", ")),
            format!(
                "{total} exports: {agree} agree with every tree that has a page, {disagree} disagree \
                 with at least one, {no_page} have no page in any tree."
            ),
        ]
    }
}

/// One tree's line of an export, after the tree's label, as the report writes it.
pub fn tree_text(v: &TreeVerdict) -> String {
    let by = if v.plain {
        ", by its name without leading underscores"
    } else {
        ""
    };
    let at = format!(
        "`{}` ({}{by})",
        v.prototype.as_deref().unwrap_or(""),
        v.page.as_deref().unwrap_or("")
    );
    match v.verdict {
        Verdict::NoPage => "no manual page".into(),
        Verdict::Agrees => format!("{at} agrees with every fact measured"),
        Verdict::Disagrees => format!("{at} DISAGREES:"),
    }
}

/// The report for `libraries`, as data: from `measured_dir` (with each library's caller corpora laid
/// over it, as the generator does), `external` for the export names, and `trees` (label,
/// prototypes) in pins.toml's order.
pub fn compute(
    measured_dir: &Path,
    external: &Path,
    libraries: &[String],
    trees: &[(&str, &Pages)],
    versions: Option<&crate::libc_versions::Versions>,
) -> Result<Report, String> {
    if versions.is_some_and(|v| v.trees.len() != trees.len()) {
        return Err(format!(
            "{} trees of pages and {} pinned: they are one list, pins.toml's",
            trees.len(),
            versions.map_or(0, |v| v.trees.len())
        ));
    }
    let mut sections = Vec::new();
    for library in libraries {
        let file = measured_dir.join(format!("{library}.json"));
        let text =
            std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let measured: Value =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let corpora = crate::inputs::read_corpora(measured_dir, library)?;
        let measured = atlas_choices::measured::corpus_overlay(&measured, &corpora);
        let known = atlas_external::ps4libdoc::known_names_of(library, &measured, external)?;
        let mut rows: Vec<(&str, &str, &Value)> = measured["functions"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(nid, r)| Some((known.get(nid)?.name.as_str(), nid.as_str(), r)))
            .filter(|(name, _, _)| !atlas_choices::names::is_sony_api(name))
            // ps4-abi ABI-154: an export only a system image has does not resolve for libc's programs.
            .filter(|(_, nid, _)| crate::roots::system_image(&measured, nid).is_none())
            .collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        let image = model::read::<model::Image>(&measured["image"]).unwrap_or_default();
        let lede = format!(
            "{} exports without the sce prefix, measured in `measured/{library}.json` ({} from {}, \
             firmware {}).",
            rows.len(),
            image.name.as_deref().unwrap_or("?"),
            image.source_path.as_deref().unwrap_or("?"),
            image.firmware.as_deref().unwrap_or("?"),
        );
        let exports = rows
            .into_iter()
            .map(|(name, nid, record)| {
                let verdicts = verdicts(trees.iter().copied(), name, record);
                let libc = libc_page(trees.iter().map(|(_, p)| *p), name).is_some();
                Export {
                    name: name.to_string(),
                    nid: nid.to_string(),
                    measured: measured_text(record),
                    against: versions.filter(|_| libc).map(|versions| {
                        crate::libc_versions::against(
                            versions,
                            &verdicts,
                            name,
                            nid,
                            record,
                            &measured["structures"],
                        )
                    }),
                    trees: verdicts,
                }
            })
            .collect();
        sections.push(Section {
            library: library.clone(),
            lede,
            exports,
        });
    }
    Ok(Report {
        trees: trees.iter().map(|(l, _)| l.to_string()).collect(),
        sections,
    })
}

/// An export's comparison with FreeBSD 11 as lines, each with its depth (0 an item, 1 under it):
/// the verdict, then each fact but the prototype (which the tree lines state), with every other
/// tree beside it where that tree decides otherwise.
pub fn against_lines(a: &crate::libc_versions::Against) -> Vec<(usize, String)> {
    let mut out = vec![(
        0,
        format!(
            "against {}: {}; constants: not measured",
            a.reference,
            a.line()
        ),
    )];
    for f in a.facts.iter().skip(1) {
        out.push((
            1,
            format!(
                "{}: {} {}: {}",
                f.what,
                f.reference.word(),
                a.reference,
                f.reference.why()
            ),
        ));
        for (label, d) in &f.others {
            if d.word() != f.reference.word() {
                out.push((1, format!("{}: {} {label}: {}", f.what, d.word(), d.why())));
            }
        }
    }
    out
}

impl Report {
    /// Every libc export with its comparison with FreeBSD 11, and its library.
    pub fn against(&self) -> impl Iterator<Item = (&str, &Export, &crate::libc_versions::Against)> {
        self.sections.iter().flat_map(|s| {
            s.exports
                .iter()
                .filter_map(move |e| Some((s.library.as_str(), e, e.against.as_ref()?)))
        })
    }

    /// The summary orbsdk patches its sysroot and libc from (ps4-abi ABI-146): its lede, then one line per
    /// fact of an export that differs from FreeBSD 11, as far as the measurement decides.
    pub fn differences(&self) -> Differences {
        use crate::libc_versions::Overall;
        let count = |o: Overall| self.against().filter(|(_, _, a)| a.overall == o).count();
        let reference = self
            .against()
            .map(|(_, _, a)| a.reference.clone())
            .next()
            .unwrap_or_else(|| "FreeBSD 11".into());
        let lede = format!(
            "Every libc export (one a pinned tree has a page for) held to {reference}, the libc \
             orbsdk builds: its prototype, the syscall number of a proven thin wrapper against \
             `sys/kern/syscalls.master`, and the layout of each structure measured through an \
             argument against the tree's own definition (decision-20). {} exports: {} as {reference}, \
             {} differ, {} not decidable. Constants (`O_*`, `MAP_*`, errno values, ioctl numbers) \
             are not measured, so nothing here says whether they agree, and a fact nothing \
             measured agrees with anything.",
            self.against().count(),
            count(Overall::AsReference),
            count(Overall::Differs),
            count(Overall::Undecidable),
        );
        let mut out = Differences {
            lede,
            places: Vec::new(),
            prototypes: Vec::new(),
        };
        for (library, e, a) in self.against() {
            for f in a.differing() {
                let beside: Vec<String> = f
                    .others
                    .iter()
                    .map(|(l, d)| {
                        let word = match d {
                            crate::libc_versions::Decided::Same(_) => "matches",
                            crate::libc_versions::Decided::Differs(_) => "differs too",
                            crate::libc_versions::Decided::Undecided(_) => "not decidable",
                        };
                        format!("{l}: {word}")
                    })
                    .collect();
                let line = format!(
                    "`{}` ({library}), {}: {}; {}",
                    e.name,
                    f.what,
                    f.reference.why(),
                    beside.join("; ")
                );
                if f.what == crate::libc_versions::PROTOTYPE {
                    out.prototypes.push(line);
                } else {
                    out.places.push(line);
                }
            }
        }
        out
    }
}

/// [`Report::differences`]: its lede, every syscall number and structure layout that differs from
/// FreeBSD 11 (what orbsdk patches its sysroot and libc from), and every prototype the comparison
/// says differs, apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Differences {
    pub lede: String,
    pub places: Vec<String>,
    pub prototypes: Vec<String>,
}

/// What [`Differences::places`] says where it is empty.
pub const NO_PLACE: &str = "No syscall number or structure layout the measurement decides differs.";

/// The sentence above [`Differences::prototypes`].
pub const PROTOTYPES: &str =
    "The prototypes the comparison says differ from FreeBSD 11. ⚠ The nine \
     ABI-147 settled on firmware 11.00 were each the comparison's or the probe's (a variadic page \
     over a syscall stub, a typedef or a union it did not resolve, pipe's second return register), \
     not Sony's, and were fixed there.";

/// `lines` as a Markdown list, or `none` where there are none.
fn list(lines: &[String], none: &str) -> Vec<String> {
    if lines.is_empty() {
        return vec![none.to_string()];
    }
    lines.iter().map(|l| format!("- {l}")).collect()
}

/// The heading of [`Report::differences`].
pub const DIFFERENCES: &str = "Where the libc exports differ from FreeBSD 11";

/// The report for `libraries` as `include/libc-report.md` holds it: [`compute`] over the pinned
/// `trees` and `versions`, written as Markdown.
pub fn report(
    measured_dir: &Path,
    external: &Path,
    libraries: &[String],
    trees: &[Tree],
    versions: Option<&crate::libc_versions::Versions>,
) -> Result<String, String> {
    let refs: Vec<(&str, &Pages)> = trees.iter().map(|t| (t.label.as_str(), &t.pages)).collect();
    let r = compute(measured_dir, external, libraries, &refs, versions)?;
    Ok(markdown(&r))
}

/// `r` written as `include/libc-report.md` holds it.
pub fn markdown(r: &Report) -> String {
    let mut out = vec![
        "# libc's names against the measurement".to_string(),
        String::new(),
        "GENERATED by `atlas-cli libc-report`. Do not edit.".into(),
        String::new(),
    ];
    for p in r.preamble() {
        out.push(p);
        out.push(String::new());
    }
    let d = r.differences();
    out.push(format!("## {DIFFERENCES}"));
    out.push(String::new());
    out.push(d.lede);
    out.push(String::new());
    out.extend(list(&d.places, NO_PLACE));
    out.push(String::new());
    out.push(PROTOTYPES.into());
    out.push(String::new());
    out.extend(list(&d.prototypes, "None."));
    out.push(String::new());
    for s in &r.sections {
        out.push(format!("## {}", s.library));
        out.push(String::new());
        out.push(s.lede.clone());
        out.push(String::new());
        for e in &s.exports {
            out.push(format!("### `{}`", e.name));
            out.push(String::new());
            out.push(format!("- NID `{}`; measured: {}", e.nid, e.measured));
            for v in &e.trees {
                out.push(format!("- {}: {}", v.tree, tree_text(v)));
                out.extend(v.wrong.iter().map(|w| format!("  - {w}")));
                out.extend(v.remarks.iter().map(|r| format!("  - note: {r}")));
            }
            for (depth, line) in e.against.iter().flat_map(against_lines) {
                out.push(format!("{}- {line}", "  ".repeat(depth)));
            }
            out.push(String::new());
        }
    }
    crate::ascii::plain(&out.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use atlas_external::freebsd_man::parse_page;

    fn tree(page: &str) -> Tree {
        let mut pages: BTreeMap<String, Vec<Prototype>> = BTreeMap::new();
        for p in parse_page(page, "lib/libc/sys/x.2") {
            pages.entry(p.name.clone()).or_default().push(p);
        }
        Tree {
            label: "FreeBSD test".into(),
            pages,
        }
    }

    #[test]
    fn a_name_without_its_own_page_is_matched_without_its_underscores() {
        let t = tree(".Sh SYNOPSIS\n.Ft int\n.Fn close \"int fd\"\n");
        assert!(matches!(page_in(&t.pages, "close"), Some((_, false))));
        assert!(matches!(page_in(&t.pages, "_close"), Some((_, true))));
        // The control: a name with no page under either spelling has none.
        assert!(page_in(&t.pages, "_open").is_none());
    }

    #[test]
    fn a_prototype_reads_back_as_the_page_writes_it() {
        let t =
            tree(".Sh SYNOPSIS\n.Ft int\n.Fn open \"const char *path\" \"int flags\" \"...\"\n");
        let p = &t.pages["open"][0];
        assert_eq!(
            "int open(const char *path, int flags, ...)",
            prototype_text(p)
        );
    }
}
