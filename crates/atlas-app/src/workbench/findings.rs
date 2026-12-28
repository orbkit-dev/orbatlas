// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The workbench: findings (ps4-abi doc-5 §3.4).

use super::*;
use atlas_format::measured::FunctionRecord as _;

impl Workbench {
    /// Function `nid`'s findings.
    pub fn findings(&self, nid: &str) -> Vec<Finding> {
        crate::findings::of(&self.session, nid)
    }

    /// Function `nid`'s cross-references.
    pub fn sites(&mut self, nid: &str) -> Result<Sites, String> {
        let xrefs = self.xrefs.as_mut().ok_or(
            "no module cache was looked in: cross-references are listed where the store's \
             modules are",
        )?;
        xrefs.sites(&self.session, nid)
    }

    /// ATL-84: function `nid`'s call sites as the code view's Call sites lists them.
    pub fn call_sites(
        &mut self,
        nid: &str,
        function: &atlas_api::FunctionId,
    ) -> Result<atlas_api::CallSites, String> {
        let measured = self.function_measured(function)?;
        let base = crate::code::record_image(self.session.shown_measured()?, &Value::Null);
        if crate::code::record_image(&measured, &Value::Null) != base || nid.starts_with("fn_") {
            let shown = self.shown_function(function)?;
            let start = self.shown_address(&shown)?;
            return self.code.as_ref().ok_or(Self::NO_CODE)?.image_call_sites(
                &self.session,
                shown.measured(&self.session)?,
                function,
                start,
            );
        }
        let xrefs = self.xrefs.as_mut().ok_or(
            "no module cache was looked in: call sites are listed where the store's modules are",
        )?;
        xrefs.call_sites(&self.session, nid, function)
    }

    /// What SEE ALSO proposes for `nid`, and why ([`Session::see_also_why`]), with the callers of
    /// the cross-references where an index is built; without them where none can be (ATL-63).
    pub fn see_also_why(&mut self, nid: &str) -> Vec<atlas_api::SeeAlsoProposal> {
        let shared = self
            .xrefs
            .as_mut()
            .and_then(|x| x.shared_callers(&self.session, nid).ok());
        self.session
            .see_also_why(nid, shared.as_deref().map(Vec::as_slice))
    }

    /// What the parameters show of function `nid`: its entry's head, then one row per parameter
    /// declared or measured, each with its measurement and its suggestions (ps4-abi doc-5 §3.4).
    pub fn parameters(&self, nid: &str) -> (Head, Vec<Param>) {
        let entry = self.session.function_entry_of(nid);
        let members = entry.as_ref().map(|e| e.params()).unwrap_or_default();
        let record = self.session.measured()["functions"][nid].function();
        let floor = atlas_choices::names::floor_of(&record, "arity").unwrap_or(0) as usize;
        let trees = self.session.freebsd_trees();
        let arguments = self.session.arguments_of(nid);
        let rows = arguments
            .into_iter()
            .enumerate()
            .map(|(i, argument)| {
                let declared = members.get(i).cloned();
                let (sources, unsourced) = declared.as_ref().map(sources).unwrap_or_default();
                let cited = declared
                    .as_ref()
                    .map(|d| crate::cite::cited_sources(d.sources(), trees))
                    .unwrap_or_default();
                Param {
                    position: i,
                    argument,
                    sourced: sourced(&cited),
                    cited,
                    declared,
                    sources,
                    unsourced,
                    measure: match argument {
                        Some(a) => self.session.param_measure(nid, a),
                        None => "no integer argument: nothing here is measured of it".into(),
                    },
                    measured: argument
                        .map(|a| self.session.param_measured(nid, a))
                        .unwrap_or_default(),
                    seen: argument.is_some_and(|a| a < floor),
                    suggestions: argument
                        .map(|a| self.session.suggestions(nid, a))
                        .unwrap_or_default(),
                    untakeable: self.session.params_missing(nid, i).err().map(|r| r.0),
                    derived: argument
                        .into_iter()
                        .flat_map(|a| {
                            self.session.derived_context(nid, a).into_iter().chain(
                                self.session
                                    .ioctl_context(nid, a)
                                    .into_iter()
                                    .map(|d| format!("ioctl field: {d}")),
                            )
                        })
                        .collect(),
                }
            })
            .collect();
        (
            head(
                entry.as_ref(),
                self.session.measured()["functions"].get(nid),
                trees,
                &atlas_choices::names::structure_sizes(
                    self.session.names(),
                    self.session.measured(),
                ),
            ),
            rows,
        )
    }

    /// The function's status after its declaration: the library, the NID, the address, whether it is
    /// named, what kind of wrapper it is, and what copying from FreeBSD would do (ps4-abi doc-5 §3.2).
    pub fn status(&self, nid: &str) -> Vec<String> {
        // The function's row of the list, read without its marks (ATL-38).
        let Some(record) = self.session.measured()["functions"].get(nid) else {
            return vec![nid.to_string()];
        };
        let named = if self
            .session
            .function_entry(nid)
            .is_some_and(|i| self.session.names()["functions"][i]["function"].is_string())
        {
            "✓ named"
        } else if self.session.known_name(nid).is_some() {
            "· known name only"
        } else {
            "unnamed"
        };
        let nid = nid.to_string();
        let mut parts = vec![
            self.session.library().to_string(),
            nid.clone(),
            record["address"].as_str().unwrap_or("").to_string(),
            named.to_string(),
        ];
        for (label, text) in self.session.function_findings(&nid) {
            match label {
                "wrapper" | "syscall" => parts.push(text),
                "F" => parts.push(format!("F {text}")),
                _ => {}
            }
        }
        parts
    }

    /// The block the header will carry for function `nid`, or why it carries none; and, where the
    /// names contradict the measurement, that no header is generated until they do not.
    pub fn header_block(&self, nid: &str) -> Vec<String> {
        self.header_block_of(nid, self.session.header_block(nid))
    }

    /// As [`Self::header_block`], with `block` the block generated for `nid`, or why there is none:
    /// the preview's, from the inputs the header is generated from (ATL-56.1).
    pub fn header_block_of(&self, nid: &str, block: Result<Vec<String>, String>) -> Vec<String> {
        let mut out = self.blocked();
        // ps4-abi decision-24: without FreeBSD's descriptions this block may lack the header's /** */ block.
        if let Some(why) = self.session.docs_missing() {
            out.push(format!(
                "⚠ {why}: a /** */ block the header carries from FreeBSD's pages is not shown here."
            ));
            out.push(String::new());
        }
        match block {
            Ok(lines) => out.extend(lines),
            Err(why) => out.push(format!("○ the header carries no block for {nid}: {why}")),
        }
        out
    }

    /// The block the header will carry for the structure bound to `key`, every `_Static_assert` with
    /// it, or why it carries none (ps4-abi doc-5 §7.3).
    pub fn structure_block(&self, key: &str) -> Vec<String> {
        let mut out = self.blocked();
        match self.session.structure_block(key) {
            Ok(lines) => out.extend(lines),
            Err(why) => out.push(format!("○ the header carries no block for {key}: {why}")),
        }
        out
    }

    pub(crate) fn blocked(&self) -> Vec<String> {
        let faults = self.faults().len();
        if faults == 0 {
            return Vec::new();
        }
        vec![
            format!(
                "⚠ {faults} contradiction(s): `atlas-cli generate` writes no header until they are \
                 resolved. This is the block it would carry."
            ),
            String::new(),
        ]
    }

    /// The page `ps4-abi manuals` would write for `nid` from the session's names, unsaved edits
    /// included (ps4-abi decision-33, ABI-134), rendered `width` columns wide by the pinned mandoc; where
    /// that mandoc is missing, the page's mdoc as written, saying so; where no page is written, why.
    /// An mdoc page as the pinned mandoc renders it, `width` columns wide: the one renderer of the
    /// manual preview and FreeBSD's pages.
    pub fn render_mdoc(&self, page: &str, width: usize) -> Result<Vec<String>, String> {
        atlas_generate::manuals::render(&self.mandoc_path()?, page, width)
    }

    fn mandoc_path(&self) -> Result<std::path::PathBuf, String> {
        Ok(match &self.mandoc {
            Some(m) => m.clone(),
            None => self.session.tools().settings()?.mandoc.clone(),
        })
    }

    /// Paragraphs' mdoc, each as the pinned mandoc writes it to Markdown (the manual view's own
    /// [`crate::api::project::markdown_of`]), in one run of mandoc: each paragraph its own section
    /// of one page, cut apart again at those sections' headings, the page's footer left out.
    pub fn paragraphs_markdown(&self, bodies: &[Vec<String>]) -> Vec<Result<Vec<String>, String>> {
        if bodies.is_empty() {
            return Vec::new();
        }
        let mut page = format!(
            ".Dd {}\n.Dt P 3\n.Os {}\n",
            atlas_generate::manuals::DATE,
            atlas_generate::manuals::OS
        );
        for (k, b) in bodies.iter().enumerate() {
            page.push_str(&format!(".Sh P{k}\n"));
            for l in b {
                page.push_str(l);
                page.push('\n');
            }
        }
        let markdown = self
            .mandoc_path()
            .and_then(|m| crate::api::project::markdown_of(&m, &page));
        let text = match markdown {
            Ok(t) => t,
            Err(why) => return vec![Err(why); bodies.len()],
        };
        let mut lines: Vec<&str> = text.lines().collect();
        // The footer: the page's last line.
        while lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        lines.pop();
        let starts: Vec<Option<usize>> = (0..bodies.len())
            .map(|k| {
                let h = format!("# P{k}");
                lines.iter().position(|l| l.trim_end() == h)
            })
            .collect();
        (0..bodies.len())
            .map(|k| {
                let start = starts[k].ok_or_else(|| format!("mandoc wrote no paragraph {k}"))?;
                let end = starts[k + 1..]
                    .iter()
                    .flatten()
                    .next()
                    .copied()
                    .unwrap_or(lines.len());
                let mut out: Vec<String> = lines[start + 1..end]
                    .iter()
                    .map(|l| l.to_string())
                    .collect();
                while out.first().is_some_and(|l| l.trim().is_empty()) {
                    out.remove(0);
                }
                while out.last().is_some_and(|l| l.trim().is_empty()) {
                    out.pop();
                }
                Ok(out)
            })
            .collect()
    }

    /// FreeBSD's pages for `nid` ([`abi_session::Session::freebsd_manuals`]), each with its render by
    /// [`Self::render_mdoc`], so a front end shows the page as `man` does and not its source.
    pub fn freebsd_pages(&self, nid: &str, width: usize) -> Vec<FreeBsdPage> {
        self.session
            .freebsd_manuals(nid)
            .into_iter()
            .map(|manual| {
                let rendered = match &manual.source {
                    Ok(source) => self.render_mdoc(source, width),
                    Err(why) => Err(why.clone()),
                };
                FreeBsdPage { manual, rendered }
            })
            .collect()
    }

    pub fn manual_page(&self, nid: &str, width: usize) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(why) = self.session.docs_missing() {
            out.push(format!(
                "⚠ {why}: SEE ALSO lacks the FreeBSD page the manual names."
            ));
            out.push(String::new());
        }
        let page = match self.session.manual_page(nid) {
            Ok(page) => page,
            Err(why) => {
                out.push(format!(
                    "○ atlas-cli manuals writes no page for {nid}: {why}"
                ));
                return out;
            }
        };
        match self.render_mdoc(&page, width) {
            Ok(lines) => out.extend(lines),
            Err(why) => {
                out.push(format!("⚠ {why}: the page as written, in mdoc"));
                out.push(String::new());
                out.extend(page.lines().map(str::to_string));
            }
        }
        out
    }
}
