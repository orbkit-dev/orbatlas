// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The session: suggestions per argument (ps4-abi doc-5 §3.4, ABI-62).

use crate::*;
use atlas_external::known::List;

impl Session {
    /// Every name proposed for parameter `position` of `nid`, from every origin, one suggestion per
    /// name, ranked as docs/names-schema.md states: more kinds of origin first, then the best origin.
    /// Two names for one argument are both kept, each marked a conflict. The inputs are
    /// [`Self::freebsd_proposals`], [`Self::flow_proposals`]'s chains and [`Self::param_hints`].
    pub fn suggestions(&self, nid: &str, position: usize) -> Vec<Suggestion> {
        let trees = self.freebsd_trees();
        let mut out: Vec<Suggestion> = Vec::new();
        let mut add = |name: String, backing: Backing| match out.iter_mut().find(|s| s.name == name)
        {
            Some(s) => {
                if s.ty.is_none() {
                    s.ty.clone_from(&backing.ty);
                }
                s.backing.push(backing);
            }
            None => out.push(Suggestion {
                rank: 0,
                name,
                ty: backing.ty.clone(),
                backing: vec![backing],
                conflict: false,
            }),
        };
        for (label, proposal) in self.freebsd_proposals(nid) {
            let Ok((proto, described)) = proposal else {
                continue;
            };
            // ps4-abi ABI-98: argument `position` is an integer register; a page's float parameter takes
            // none, so the page's parameters are counted by class.
            let Some(p) = page_param(&proto.params, position) else {
                continue;
            };
            let Some(name) = p.name.clone() else { continue };
            let commit = label.rsplit(' ').next().unwrap_or("");
            let page_source = json!({"for": ["name", "type"], "kind": "freebsd", "commit": commit,
                                     "at": format!("{}:{}", proto.page, proto.line)});
            // names/ never spells `restrict` (atlas_shared::types::without_restrict): the page's
            // type is taken without it, and the note says so.
            let ty = atlas_shared::types::without_restrict(&p.ty);
            let described = match ty == p.ty {
                true => described,
                false => format!("{described}, its `restrict` left out (no C++ keyword; the pointer is passed the same)"),
            };
            add(
                name,
                Backing {
                    origin: Origin::FreeBsdPage,
                    what: label.clone(),
                    ty: Some(ty),
                    cited: crate::cite::cite(&page_source, trees),
                    source: page_source,
                    note: Some(described),
                },
            );
        }
        for p in self.flow_chains(nid, position) {
            let origin = Origin::of(p.origin);
            add(
                p.name.clone(),
                Backing {
                    origin,
                    what: origin.label().to_string(),
                    ty: p.ty.as_deref().map(atlas_shared::types::without_restrict),
                    cited: crate::cite::cite(&p.source(), trees),
                    source: p.source(),
                    note: None,
                },
            );
        }
        for (word, described) in self.param_hints(nid, position) {
            let Some(source) = self.hint_source(nid, position, &word) else {
                continue;
            };
            add(
                word,
                Backing {
                    origin: Origin::SonyString,
                    what: Origin::SonyString.label().to_string(),
                    ty: None,
                    cited: crate::cite::cite(&source, trees),
                    source,
                    note: Some(format!(
                        "name proposed from {described} (ABI-42), accepted by a person"
                    )),
                },
            );
        }
        // A page or a flow whose type is not the one taken backs the name alone.
        for s in &mut out {
            let ty = s.ty.clone();
            for b in &mut s.backing {
                if b.origin.is_flow() && b.ty.is_some() && b.ty != ty {
                    b.source["for"] = json!(["name"]);
                    b.ty = None;
                }
                if b.origin != Origin::FreeBsdPage {
                    continue;
                }
                let described = b.note.take().unwrap_or_default();
                let parts = if b.ty == ty {
                    "name and type"
                } else {
                    b.source["for"] = json!(["name"]);
                    "name"
                };
                b.note = Some(format!(
                    "{parts} proposed from {described}, accepted by a person"
                ));
            }
        }
        out.sort_by_key(|s| {
            (
                std::cmp::Reverse(s.origins().len()),
                s.origins().first().copied(),
            )
        });
        let conflict = out.len() > 1;
        for (i, s) in out.iter_mut().enumerate() {
            s.rank = i + 1;
            s.conflict = conflict;
        }
        out
    }

    /// [`Self::suggestions`] of the argument the parameter at place `i` is: none for a float.
    fn suggestions_at(&self, nid: &str, i: usize) -> Vec<Suggestion> {
        self.argument_at(nid, i)
            .map(|a| self.suggestions(nid, a))
            .unwrap_or_default()
    }

    /// Take suggestion `rank` (1-based, as shown and keyed) for the parameter at place `i` of the
    /// list, whose suggestions are those of the argument it is ([`Self::argument_at`]): its name, the type
    /// where an origin gives one, every origin's source, and their notes. Returns the name.
    pub fn take_suggestion(&mut self, nid: &str, i: usize, rank: usize) -> Result<String, Refusal> {
        let Some(s) = self
            .suggestions_at(nid, i)
            .into_iter()
            .find(|s| s.rank == rank)
        else {
            return refuse(format!("no suggestion {rank} for this parameter"));
        };
        self.take(nid, i, &s)?;
        Ok(s.name)
    }

    /// The suggestion `name` for parameter `i`, with only the origins `keep` accepts: what `f`, `h`
    /// and `p` take.
    pub(crate) fn take_from(
        &mut self,
        nid: &str,
        i: usize,
        name: &str,
        keep: impl Fn(Origin) -> bool,
    ) -> Result<(), Refusal> {
        let Some(mut s) = self
            .suggestions_at(nid, i)
            .into_iter()
            .find(|s| s.name == name)
        else {
            return refuse(format!("{name} is not suggested for this parameter"));
        };
        s.backing.retain(|b| keep(b.origin));
        if s.backing.is_empty() {
            return refuse(format!("no such origin suggests {name}"));
        }
        self.take(nid, i, &s)
    }

    /// Suggestion `s` taken into parameter `i`, the parameters before it added first where the
    /// names entry lacks them ([`Self::params_up_to`], ATL-37): one edit, taken back whole where a
    /// step of it is refused.
    pub(crate) fn take(&mut self, nid: &str, i: usize, s: &Suggestion) -> Result<(), Refusal> {
        let before = self.snapshot();
        let out = self
            .params_up_to(nid, i, None)
            .and_then(|()| self.take_into(nid, i, s));
        if out.is_err() {
            self.restore(before);
        }
        out
    }

    fn take_into(&mut self, nid: &str, i: usize, s: &Suggestion) -> Result<(), Refusal> {
        let typed = s.backing.iter().any(|b| {
            b.source["for"]
                .as_array()
                .is_some_and(|f| f.contains(&json!("type")))
        });
        self.set_param(nid, i, Part::Name, &s.name)?;
        if let (true, Some(ty)) = (typed, &s.ty) {
            // A type the check cannot size leaves the argument with no place in the list, the
            // list one integer argument short of the measurement: refused, with why, so the take
            // is not applied in silence and refused at the save.
            let sizes = names::structure_sizes(&self.lib.names, &self.lib.measured);
            if names::passing(ty, &sizes).is_none() {
                return refuse(format!(
                    "{} gives arg {i} the type {ty:?}, which this tool cannot size: taken, the \
                     argument would have no place in the list. Set its type by hand",
                    s.name
                ));
            }
            self.set_param(nid, i, Part::Type, ty)?;
        }
        let notes: Vec<String> = s.backing.iter().filter_map(|b| b.note.clone()).collect();
        let param = self
            .function_mut(nid)?
            .get_mut("params")
            .and_then(|p| p.get_mut(i))
            .and_then(Value::as_object_mut)
            .ok_or_else(|| Refusal("no such parameter".into()))?;
        // A type kept from before, spelled with `restrict` (an earlier take's, a page's), is
        // spelled as names/ spells it, its sources kept: the same type, passed the same.
        if let Some(ty) = param.get("type").and_then(Value::as_str) {
            let plain = atlas_shared::types::without_restrict(ty);
            if plain != ty {
                param.insert("type".into(), json!(plain));
            }
        }
        // set_param dropped the old name's and type's sources; every origin's is written beside
        // the others, not in place of them.
        if let Some(list) = param
            .entry("sources")
            .or_insert_with(|| json!([]))
            .as_array_mut()
        {
            for b in &s.backing {
                if !list.contains(&b.source) {
                    list.push(b.source.clone());
                }
            }
        }
        // Each origin's note is a clause of its own (ATL-53): joined as the return type's are,
        // by "; ", so one does not run into the next.
        if !notes.is_empty() {
            param.insert("note".into(), json!(notes.join("; ")));
        }
        self.lib.touch();
        Ok(())
    }

    /// The whole prototype FreeBSD gives the function at `nid`, where it agrees with the
    /// measurement: its return type and every parameter, each with its source (ps4-abi decision-15,
    /// ps4-abi decision-18). The prototype comes from:
    /// - `syscalls.master`, for a thin wrapper (ps4-abi ABI-5) whose name is the syscall's (`sceKernelMunmap`,
    ///   syscall 73 `munmap`), held to the measured stack arguments;
    /// - the page [`Self::freebsd_name`] finds: by its own name, the errno-wrapper template (ps4-abi ABI-43),
    ///   a forwarder (ps4-abi ABI-71) or Sony's export name (ps4-abi ABI-75).
    ///
    /// The return type, on every path (ps4-abi ABI-75): `int32_t`, backed by the measured conversion, where
    /// the measurement shows SCE's error conversion (an errno wrapper, or a forwarder of shape
    /// `errno-return`); everywhere else the prototype's own, and only where its width agrees with
    /// every measured return ([`atlas_external::freebsd_compare::return_disagreement`]).
    pub fn freebsd_whole(&self, nid: &str) -> Result<Whole, Refusal> {
        match self.freebsd_prototype(nid)? {
            (whole, None) => Ok(whole),
            (_, Some(why)) => refuse(why),
        }
    }

    /// [`Self::freebsd_whole`]'s prototype, with why its return type disagrees with the
    /// measurement where it does: the parameters stand without the return.
    pub(crate) fn freebsd_prototype(&self, nid: &str) -> Result<(Whole, Option<String>), Refusal> {
        let record = &self.lib.measured["functions"][nid];
        let name = self
            .function_entry(nid)
            .and_then(|i| {
                self.lib.names["functions"][i]["function"]
                    .as_str()
                    .map(str::to_string)
            })
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.clone()))
            .ok_or_else(|| Refusal("no name for this function: name it first".into()))?;
        if !names::is_sony_api(&name) {
            return refuse(format!(
                "{name} has no sce prefix: libc declares it, not names/ (decision-17)"
            ));
        }
        let converted = if !record["errno_wrapper"].is_null() {
            Some("errno_wrapper: the failure path returns 0x80020000 | errno in eax (ABI-43)")
        } else if record["forwarder"]["shape"] == "errno-return" {
            Some("forwarder errno-return: a non-zero result becomes 0x80020000 | errno in eax (ABI-71)")
        } else {
            None
        };
        // The return type: the conversion's int32_t, or `ty` where its width agrees.
        let returns = |ty: &str, source: &Value| -> ((String, Value), Option<String>) {
            if let Some(fact) = converted {
                return (
                    (
                        "int32_t".into(),
                        json!({"for": [], "kind": "measurement", "fact": fact}),
                    ),
                    None,
                );
            }
            let why = atlas_external::freebsd_compare::return_disagreement(ty, record)
                .map(|why| format!("{name}: {why}, so F copies nothing"));
            let mut source = source.clone();
            let agrees = "the return type's width agrees with every return measured (ABI-18)";
            let note = match source["note"].as_str() {
                Some(n) => format!("{n}; {agrees}"),
                None => agrees.to_string(),
            };
            source["note"] = json!(note);
            ((ty.to_string(), source), why)
        };
        if record["wrapper"]["value"] == true {
            let nr = record["wrapper"]["syscall"].as_u64().unwrap_or(u64::MAX);
            let Some((commit, table)) = &self.syscalls else {
                return refuse("no syscalls.master loaded");
            };
            let Some(s) = table.get(&nr) else {
                return refuse(format!("syscall {nr} has no prototype in syscalls.master"));
            };
            let open = s.prototype.find('(').unwrap_or(0);
            let head = s.prototype[..open].trim();
            let (ret_ty, syscall) = head.rsplit_once(' ').unwrap_or(("", head));
            // `void *mmap(...)`: the star belongs to the return type.
            let ret_ty = match syscall.starts_with('*') {
                true => format!("{} *", ret_ty.trim()),
                false => ret_ty.trim().to_string(),
            };
            let syscall = syscall.trim_start_matches('*');
            // ⚠ Sony reused syscall numbers; only a name that is the syscall's says which one it is.
            let own = name.strip_prefix("sceKernel").unwrap_or("").to_lowercase();
            if own != syscall.to_lowercase() {
                return refuse(format!(
                    "{name} has the shape of a thin wrapper over syscall {nr} ({syscall}), but its \
                     name is not that syscall's, and Sony reused numbers: nothing says which it is"
                ));
            }
            let source = json!({"for": [], "kind": "freebsd", "commit": commit,
                                "at": format!("sys/kern/syscalls.master:{}", s.line)});
            let close = s.prototype.rfind(')').unwrap_or(s.prototype.len());
            let inner = s.prototype[open + 1..close].trim();
            let params: Vec<atlas_external::freebsd_man::Param> =
                if inner == "void" || inner.is_empty() {
                    Vec::new()
                } else {
                    inner
                        .split(',')
                        .map(atlas_external::freebsd_man::split_param)
                        .collect()
                };
            let ints: Vec<&atlas_external::freebsd_man::Param> = params.iter().collect();
            let stack = atlas_external::freebsd_compare::stack_disagreements(&ints, record);
            if !stack.is_empty() {
                return refuse(format!(
                    "syscall {nr} ({syscall}) disagrees with the measurement: {}",
                    stack.join("; ")
                ));
            }
            let (ret, why) = returns(&ret_ty, &source);
            let whole = Whole {
                from: format!("syscall {nr}, {}", s.prototype),
                returns: ret,
                params: params
                    .into_iter()
                    .map(|p| (p.name, p.ty, source.clone()))
                    .collect(),
            };
            return Ok((whole, why));
        }
        let Some((proto, _)) = self.freebsd_proposal(nid) else {
            return refuse("no FreeBSD prototype agrees with the measurement");
        };
        let how = self.freebsd_name(nid).map(|(_, how)| how);
        let (commit, at) = self.freebsd_citation(&proto)?;
        let mut source = json!({"for": [], "kind": "freebsd", "commit": commit, "at": at});
        if let Some(how) = how.as_ref().filter(|h| h.starts_with("Sony's export name")) {
            source["note"] = json!(format!("matched by {how}"));
        }
        let (ret, why) = match proto.returns.as_deref() {
            Some(ty) => returns(ty, &source),
            None => (
                (String::new(), Value::Null),
                Some(format!("FreeBSD's {} gives no return type", proto.page)),
            ),
        };
        // A forwarder whose callee is the page's function keeps its mark (ps4-abi ABI-71).
        let forwarded = self
            .forwarded_to(nid)
            .filter(|k| k.trim_start_matches('_') == proto.name);
        let from = match forwarded {
            Some(callee) => format!("{} ({}), forwarded to {callee}", proto.name, proto.page),
            None => format!("{} ({})", proto.name, proto.page),
        };
        let whole = Whole {
            from,
            returns: ret,
            // names/ never spells `restrict` (atlas_shared::types::without_restrict).
            params: proto
                .params
                .iter()
                .map(|p| {
                    let ty = atlas_shared::types::without_restrict(&p.ty);
                    (p.name.clone(), ty, source.clone())
                })
                .collect(),
        };
        Ok((whole, why))
    }

    /// A mark for the function list: `[F syscall 73]` or `[F open]` where `F` copies a whole
    /// prototype, `[FreeBSD]` where a page agrees but cannot be copied (libc's name, or nothing
    /// measured about the return). A forwarder's is `[F → pthread_exit]` (ps4-abi ABI-71).
    pub fn origin(&self, nid: &str) -> Option<String> {
        match self.freebsd_whole(nid) {
            Ok(w) if w.from.contains(", forwarded to ") => Some(format!(
                "[F → {}]",
                w.from.split(' ').next().unwrap_or_default()
            )),
            Ok(w) => Some(format!(
                "[F {}]",
                w.from
                    .split([',', ' '])
                    .take(2)
                    .collect::<Vec<_>>()
                    .join(" ")
            )),
            Err(_) => self.freebsd_proposal(nid).map(|_| "[FreeBSD]".to_string()),
        }
    }

    /// Copy [`Self::freebsd_whole`] into the names file: the function named, its return type and
    /// every parameter replaced, each with its source. A person's key, never the tool's own move.
    pub fn accept_freebsd_whole(&mut self, nid: &str) -> Result<String, Refusal> {
        let whole = self.freebsd_whole(nid)?;
        if self.function_entry(nid).is_none() {
            let name = self
                .lib
                .known
                .get(nid)
                .map(|k| k.name.clone())
                .ok_or_else(|| Refusal("no name for this function".into()))?;
            self.name_function(nid, &name)?;
        }
        let with = |mut s: Value, parts: &[&str]| {
            s["for"] = json!(parts);
            s
        };
        let entry = self.function_mut(nid)?;
        entry.insert("returns".into(), json!(whole.returns.0));
        entry.remove("sources");
        entry.insert(
            "sources".into(),
            json!([with(whole.returns.1.clone(), &["returns"])]),
        );
        if whole.params.is_empty() {
            entry.remove("params");
        } else {
            let params: Vec<Value> = whole
                .params
                .iter()
                .map(|(n, ty, s)| match n {
                    Some(n) => json!({"name": n, "type": ty, "sources": [with(s.clone(), &["name", "type"])]}),
                    None => json!({"type": ty, "sources": [with(s.clone(), &["type"])]}),
                })
                .collect();
            entry.insert("params".into(), json!(params));
        }
        self.lib.touch();
        Ok(whole.from)
    }

    /// The name proposed for the export `nid` (decision-20, one path for every list of names):
    /// ps4libdoc's, verified by its hash, else ps5rs's (atl-107.78), else sce_symbols', whose NID is orbatlas's own hash of
    /// it, else a string of the export's image that hashes to it (ATL-59.5); none for a NID the
    /// image does not export. A person's name in names/ is above them all: the name step proposes
    /// nothing once its entry is written.
    pub fn proposed_name(&self, nid: &str) -> Option<ProposedName> {
        if let Some(k) = self.known_name(nid) {
            return Some(ProposedName {
                name: k.name.clone(),
                list: match &k.list {
                    List::Ps4libdoc => NameList::Ps4libdoc {
                        file: k.file.clone(),
                        firmware: k.firmware.clone(),
                    },
                    List::Ps5rs { commit } => NameList::Ps5rs {
                        file: k.file.clone(),
                        commit: commit.clone(),
                    },
                },
            });
        }
        // Only a NID the image exports.
        self.lib.measured["functions"].get(nid)?;
        let list = self.tools.sce_symbols().ok();
        if let Some(named) = list.as_ref().and_then(|l| l.name(nid)) {
            return Some(ProposedName {
                name: named.name.clone(),
                list: NameList::SceSymbols {
                    file: named.file.clone(),
                    commit: list.as_ref()?.commit.clone(),
                },
            });
        }
        let names = self.string_names();
        let found = names.as_ref().as_ref().ok()?.get(nid)?;
        Some(ProposedName {
            name: found.name.clone(),
            list: NameList::ImageString {
                image: self.image_file(),
                at: found.at,
            },
        })
    }

    /// The store the images are read from, and the home directory, so the name step proposes what
    /// an image's strings name (ATL-59.5).
    pub fn with_images(mut self, store: PathBuf, home: Option<PathBuf>) -> Session {
        // ATL-90, decision-25: the store's error codes, from its shell assemblies.
        self.error_tables = crate::error_names::Tables::of(Some(&store));
        for file in self.annotation_documents.get_mut().values_mut() {
            file.read_from(&store, home.as_deref());
        }
        self.images = Some((store, home));
        self
    }

    /// Sony's error codes of the store the images are read from, per platform and firmware
    /// (ATL-90, decision-25); none where the session reads no image.
    pub fn error_tables(&self) -> &crate::error_names::Tables {
        &self.error_tables
    }

    /// The names the current library's image holds among its strings for its exports no list
    /// names, by NID ([`crate::image_strings::names`]), read once per image; why none where the
    /// session reads no image or the store lacks it.
    pub fn string_names(&self) -> std::sync::Arc<StringNames> {
        let measured = &self.lib.measured;
        let key = crate::code::image_key(measured);
        if let Some(found) = self.strings.borrow().get(&key) {
            return found.clone();
        }
        let found = std::sync::Arc::new(self.read_string_names());
        self.strings.borrow_mut().insert(key, found.clone());
        found
    }

    fn read_string_names(&self) -> StringNames {
        let (store, home) = self
            .images
            .as_ref()
            .ok_or("no store to read the image from")?;
        let measured = &self.lib.measured;
        let list = self.tools.sce_symbols().ok();
        let unnamed: Vec<&str> = measured["functions"]
            .as_object()
            .into_iter()
            .flat_map(|f| f.keys())
            .map(String::as_str)
            .filter(|nid| self.known_name(nid).is_none())
            .filter(|nid| list.as_ref().is_none_or(|l| l.name(nid).is_none()))
            .collect();
        if unnamed.is_empty() {
            return Ok(Default::default());
        }
        let raw = atlas_measure::module_cache::find(store, home.as_deref(), measured)?;
        let elf = atlas_image::sce::unwrap_self(raw)?;
        crate::image_strings::names(&elf, &unnamed)
    }

    /// The file name of the current library's image, `libkernel.sprx`.
    fn image_file(&self) -> String {
        let path = self.lib.measured["image"]["source_path"]
            .as_str()
            .unwrap_or_default();
        path.rsplit('/').next().unwrap_or(path).to_string()
    }

    /// The name ps4libdoc, else ps5rs, gives the function at `nid`, verified by its hash.
    pub fn known_name(&self, nid: &str) -> Option<&atlas_external::known::Known> {
        self.lib.known.get(nid)
    }

    /// The names ps4libdoc, else ps5rs, gives the exports of `library`, whose image lies at the console path
    /// `source_path`, each verified by its hash (ps4-abi decision-8): a library nothing measures
    /// (ps4-abi ABI-136.22). None where the session reads no external/.
    pub fn known_names_in(
        &self,
        library: &str,
        source_path: &str,
    ) -> Result<std::collections::BTreeMap<String, atlas_external::known::Known>, String> {
        match &self.external {
            Some(e) => atlas_external::known::known_names(library, source_path, e),
            None => Ok(Default::default()),
        }
    }

    /// The declaration of `nid` the generator would write now, part by part, or why it writes none
    /// (ps4-abi doc-5 §3.2). The generator's own code, so the bar cannot drift from the header.
    pub fn declaration(&self, nid: &str) -> Result<atlas_generate::generate::Declaration, String> {
        atlas_generate::generate::function_declaration(
            &self.lib.measured,
            &self.lib.names,
            nid,
            self.lib.known.get(nid).map(|k| k.name.as_str()),
        )
    }

    /// The declaration the header carries for `nid` beside the list its names entry writes, and
    /// why the header's is unspecified where it is (ATL-54): the generator's own code, as
    /// [`Self::declaration`].
    pub fn carried(&self, nid: &str) -> Result<atlas_generate::generate::Carried, String> {
        atlas_generate::generate::carried_declaration(
            &self.lib.measured,
            &self.lib.names,
            nid,
            self.lib.known.get(nid).map(|k| k.name.as_str()),
        )
    }

    /// libc's declaration of `nid`, an export a pinned tree's page makes libc's (ps4-abi decision-17): libc-
    /// report's own verdicts over this session's pages ([`atlas_generate::libc_report::libc_declaration`],
    /// ps4-abi ABI-159). `None` for a function in the naming queue. Never a header's: libc declares it.
    pub fn libc_declaration(&self, nid: &str) -> Option<atlas_generate::libc_report::LibcDeclared> {
        let name = self
            .function_entry(nid)
            .and_then(|i| self.lib.names["functions"][i]["function"].as_str())
            .or_else(|| self.lib.known.get(nid).map(|k| k.name.as_str()))?;
        atlas_generate::libc_report::libc_declaration(
            self.freebsd.iter().map(|(l, p)| (l.as_str(), p)),
            name,
            &self.lib.measured["functions"][nid],
        )
    }

    /// Each pinned tree's manual pages, by label, in pins.toml's order (ps4-abi decision-15, ABI-49).
    pub fn freebsd_pages(&self) -> &[(String, Pages)] {
        &self.freebsd
    }

    /// The block the header will carry for `nid`, its provenance comment first, or why it carries
    /// none (ps4-abi doc-5 §3.2, ABI-70): the generator's own code over this session's names, with the
    /// inputs named as `ps4-abi generate` names them.
    pub fn header_block(&self, nid: &str) -> Result<Vec<String>, String> {
        self.header_block_by(nid, self.docs.as_ref().ok())
    }

    /// As [`Self::header_block`], FreeBSD's descriptions read from `docs`: the preview's, which the
    /// header it generates is written with (ATL-55.4).
    pub fn header_block_by(
        &self,
        nid: &str,
        docs: Option<&atlas_external::freebsd_doc::Docs>,
    ) -> Result<Vec<String>, String> {
        let library = self.library();
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let measured_dir = self
            .catalog
            .as_ref()
            .map_or(Path::new("measured"), |c| c.measured_dir.as_path());
        let known: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        atlas_generate::generate::function_block(
            &self.lib.measured,
            &self.lib.names,
            self.tools.headers(),
            nid,
            &known,
            &atlas_generate::generate::names_input(names_dir, library),
            &atlas_generate::generate::input_path(
                measured_dir,
                &atlas_generate::generate::library_file(library),
            ),
            docs,
        )
    }

    /// The manual page `ps4-abi manuals` would write for `nid` from this session's names, unsaved
    /// edits included, in mdoc, or why it writes none (ps4-abi decision-33): its own code, with the inputs
    /// named as it names them.
    pub fn manual_page(&self, nid: &str) -> Result<String, String> {
        self.manual_page_with(&self.lib.names, nid)
    }

    /// As [`Self::manual_page`], from `names_doc` in place of the session's names: what a change not
    /// made yet would write (ps4-abi decision-40's preview of a carried section).
    pub fn manual_page_with(
        &self,
        names_doc: &Map<String, Value>,
        nid: &str,
    ) -> Result<String, String> {
        self.manual_page_by(names_doc, nid, self.docs.as_ref().ok())
    }

    /// As [`Self::manual_page_with`], FreeBSD's pages read from `docs`: the preview's, which the
    /// manual pages it generates are written with (ATL-55.4).
    pub fn manual_page_by(
        &self,
        names_doc: &Map<String, Value>,
        nid: &str,
        docs: Option<&atlas_external::freebsd_doc::Docs>,
    ) -> Result<String, String> {
        let library = self.library();
        let names_dir = self.lib.path.as_path().parent().unwrap_or(Path::new("."));
        let measured_dir = self
            .catalog
            .as_ref()
            .map_or(Path::new("measured"), |c| c.measured_dir.as_path());
        let names: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        let names_path = atlas_generate::generate::names_input(names_dir, library);
        let measured_path = atlas_generate::generate::input_path(
            measured_dir,
            &atlas_generate::generate::library_file(library),
        );
        let lib = atlas_generate::manuals::Library {
            library,
            measured: &self.lib.measured,
            names_doc,
            names: &names,
            known: &self.lib.known,
            names_path: &names_path,
            measured_path: &measured_path,
            docs,
        };
        atlas_generate::manuals::page(&lib, nid)
    }

    /// FreeBSD's one-line descriptions, loaded as `ps4-abi generate` loads them (ps4-abi decision-24), or
    /// why they could not be: `b` then says so.
    pub fn with_docs(mut self, docs: Result<atlas_external::freebsd_doc::Docs, String>) -> Session {
        // ps4-abi decision-40: a section chosen and not transposed yet is previewed from its tree.
        self.docs = docs.map(|d| atlas_external::freebsd_doc::Docs { live: true, ..d });
        self.lib.revision = next_revision();
        self
    }

    /// FreeBSD's one line (`.Nd`) of the page for `name`, from the first pinned tree that describes
    /// it (ps4-abi decision-24): a call's card (ps4-abi ABI-136.23). `None` where no tree does.
    pub fn freebsd_one_line(&self, name: &str) -> Option<String> {
        let docs = self.docs.as_ref().ok()?;
        docs.trees
            .iter()
            .find_map(|t| t.descriptions.get(name).map(|d| d.text.clone()))
    }

    /// Why FreeBSD's descriptions are not loaded, if they are not: the block `b` shows may then
    /// lack the `/** */` block the generated header carries.
    pub fn docs_missing(&self) -> Option<&str> {
        self.docs.as_ref().err().map(String::as_str)
    }

    /// Every library open with unsaved edits, by name, as the text its save would write: what the
    /// preview reads in place of its file on disk (ATL-17).
    pub fn edited_names(&self) -> std::collections::BTreeMap<String, String> {
        let mut out = std::collections::BTreeMap::new();
        if self.lib.dirty {
            out.insert(self.library().to_string(), self.lib.render());
        }
        for (name, lib) in self.others.borrow().iter() {
            if let Ok(lib) = lib {
                if lib.dirty {
                    out.insert(name.clone(), lib.render());
                }
            }
        }
        out
    }

    /// The revision of every library open, by name (ATL-17).
    pub fn open_revisions(&self) -> std::collections::BTreeMap<String, u64> {
        let mut out = std::collections::BTreeMap::new();
        out.insert(self.library().to_string(), self.lib.revision);
        for (name, lib) in self.others.borrow().iter() {
            if let Ok(lib) = lib {
                out.insert(name.clone(), lib.revision);
            }
        }
        out
    }

    /// The revision of `library` if it is open, without opening it.
    pub fn revision_of(&self, library: &str) -> Option<u64> {
        if library == self.library() {
            return Some(self.lib.revision);
        }
        self.others
            .borrow()
            .get(library)
            .and_then(|l| l.as_ref().ok())
            .map(|l| l.revision)
    }

    /// `library`'s measurement and names document, as open in this session or else read from its
    /// catalog without opening it (ps4-abi ABI-82: the facts decomp is told), at the selection's firmware;
    /// `None` when the library is not measured there.
    pub fn library_parts(&self, library: &str) -> Option<(Value, Map<String, Value>)> {
        self.library_parts_at(library, &self.selection.firmware)
    }

    /// Imported context belongs to the firmware of the code being read, which can differ
    /// from the viewer's selection during comparison or persisted-source verification.
    pub(crate) fn library_parts_at(
        &self,
        library: &str,
        firmware: &str,
    ) -> Option<(Value, Map<String, Value>)> {
        #[cfg(test)]
        crate::code::LIBRARY_PARTS_READS.with(|count| count.set(count.get() + 1));
        let parts = |lib: &Library| {
            let declared = lib.measured["image"]["firmware"]
                .as_str()
                .unwrap_or(lib.declared());
            let measured = if firmware == declared {
                &lib.measured
            } else {
                &lib.older.iter().find(|(fw, _)| fw == firmware)?.1
            };
            Some((measured.clone(), lib.names.clone()))
        };
        if library == self.library() {
            return parts(&self.lib);
        }
        if let Some(Ok(lib)) = self.others.borrow().get(library) {
            return parts(lib);
        }
        self.load(library).ok().and_then(|lib| parts(&lib))
    }

    pub fn measured(&self) -> &Value {
        &self.lib.measured
    }

    pub fn names(&self) -> &Map<String, Value> {
        &self.lib.names
    }

    pub fn is_dirty(&self) -> bool {
        self.lib.dirty
    }

    /// The current library's revision: it changes with every edit and every input added, and no
    /// two libraries share one, so a cache keyed on it is stale exactly when it should be.
    pub fn revision(&self) -> u64 {
        self.lib.revision
    }

    pub fn path(&self) -> &NamesPath {
        &self.lib.path
    }

    /// Every contradiction the names document has with the measurement, now.
    pub fn faults(&self) -> Vec<Fault> {
        self.lib.faults(&self.tools)
    }

    /// How complete each function and layout of the current library is, over the names as edited
    /// now (ps4-abi ABI-105): abi-core's progress model, the one `ps4-abi progress` prints, with `faults`
    /// what check says of these names.
    pub fn progress(&self, faults: &[Fault]) -> atlas_generate::progress::Library {
        self.progress_of(faults, None)
    }

    /// Function `nid`'s entry of [`Self::progress`], assessed alone (ATL-38): what an edit of it
    /// shows at once, before the whole library is assessed again.
    pub fn function_progress(
        &self,
        faults: &[Fault],
        nid: &str,
    ) -> Option<atlas_generate::progress::Entry> {
        self.progress_of(faults, Some(nid))
            .entries
            .into_iter()
            .find(|e| e.row.kind == atlas_choices::names::Kind::Function && e.row.key == nid)
    }

    fn progress_of(
        &self,
        faults: &[Fault],
        only: Option<&str>,
    ) -> atlas_generate::progress::Library {
        let known: std::collections::BTreeMap<String, String> = self
            .lib
            .known
            .iter()
            .map(|(n, k)| (n.clone(), k.name.clone()))
            .collect();
        let facts = atlas_generate::progress::Facts {
            measured: &self.lib.measured,
            corpora: &self.lib.corpora,
            console: &self.lib.console,
            names: &self.lib.names,
            known: &known,
            pages: &self.freebsd,
            others: self,
            families: &self.tools.families(),
        };
        let report = names::Report {
            faults: faults.to_vec(),
            ..Default::default()
        };
        let mut progress = match only {
            None => atlas_generate::progress::assess(&facts, &report),
            Some(nid) => atlas_generate::progress::assess_function(&facts, &report, nid),
        };
        // ps4-abi decision-29 §7: over the range. `assess` counted the arms; the older roots are laid on
        // here, as `ps4-abi progress` lays them (`atlas_generate::progress::load_roots`), with check's
        // own pending differences over every version (ps4-abi ABI-117).
        if !self.lib.older.is_empty() {
            let pending = atlas_generate::versions::pending(
                &self.lib.report(&self.tools).differs,
                &self.lib.platform,
            );
            let functions = atlas_generate::versions::differences_of(
                &self.lib.names,
                &self.lib.measured,
                &self.lib.platform,
                self.lib.declared(),
                &self.lib.older,
                false,
                only,
            );
            atlas_generate::progress::over_range(
                &mut progress,
                &self.lib.names,
                &functions,
                &pending,
            );
        }
        progress
    }

    /// The names document as it would be written.
    pub fn render(&self) -> String {
        self.lib.render()
    }

    /// Write the current library's names file, and only when it contradicts nothing measured
    /// ([`Self::save_all`] writes every library's).
    pub fn save(&mut self) -> Result<(), Refusal> {
        let faults = self.check_faults();
        let written = [self.library().to_string()];
        self.forget_beside(&written);
        self.lib.save_checked(false, faults).map_err(Refusal::from)
    }
}

/// A name proposed for an export with no names entry ([`Session::proposed_name`]): it hashes to the
/// export's NID, and the list it is from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposedName {
    pub name: String,
    pub list: NameList,
}

/// Which list of names proposes a name, and where in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameList {
    /// external/ps4libdoc's `file`, and the firmware branches listing the export, if a dump does.
    Ps4libdoc {
        file: String,
        firmware: Option<String>,
    },
    /// external/ps5rs's `file`, of ps5rs at `commit` (atl-107.78).
    Ps5rs { file: String, commit: String },
    /// zecoxao/sce_symbols' `file` at `commit` (decision-20).
    SceSymbols { file: String, commit: String },
    /// A string of the export's image `image` (its file name) at the address `at` (ATL-59.5).
    ImageString { image: String, at: u64 },
}
