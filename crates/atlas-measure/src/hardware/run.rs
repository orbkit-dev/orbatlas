// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! One run: its record and its log read together, every observation held to what the record
//! declares, and the run's directory.

use super::exports::Exports;
use super::sources::{corroborate, Told};
use super::*;

/// The guard-catch control's verdict (ps4-abi ABI-102): the runtime's own read of `bytes`, searched with the
/// guarded probe, must bisect to exactly `bytes` in every fill. It is what shows the catch worked in
/// this run, on this console, before any floor of the run is kept.
pub(super) fn guard(
    g: &Value,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
    targets: &Map<String, Value>,
    context: &BTreeSet<&str>,
) -> Result<Value, String> {
    let tag = strings(&g["tag"], "guard.tag")?;
    let expected = g["bytes"].as_u64().ok_or("guard.bytes is a number")?;
    strings(&g["why"], "guard.why")?;
    if targets.contains_key(tag) || context.contains(tag) {
        return Err(format!(
            "the guard control {tag} is also a target or context"
        ));
    }
    let lines = by_tag.get(tag).cloned().unwrap_or_default();
    let fills = read_extent(tag, &lines, Layout::Dir, None)?;
    let fills = fills.as_array().cloned().unwrap_or_default();
    let floors: Vec<Value> = fills.iter().map(|f| f["floor"].clone()).collect();
    let passed = !fills.is_empty()
        && fills.iter().all(|f| {
            f["floor"].as_u64() == Some(expected)
                && f["probe"] == "ps4abi_guard_probe"
                && f.get("void").is_none()
        });
    Ok(json!({
        "tag": tag,
        "expected_bytes": expected,
        "why": g["why"],
        "observed": format!("floors {}", json!(floors)),
        "passed": passed,
    }))
}

pub(super) fn read_run(
    manifest: &Manifest,
    external: &Path,
    measured: &Path,
    rows: &[Row],
) -> Result<Run, String> {
    let dir = manifest.dir.as_path();
    let shown = manifest.path.display().to_string();
    let Record {
        doc,
        id,
        log_name,
        log_bytes,
        log_text,
        lines,
    } = read_record(manifest)?;
    let (id, log_name) = (id.as_str(), log_name.as_str());
    let e = |what: String| format!("{shown}: {what}");

    // Another platform's exports are of a firmware, so its run names one before anything is read.
    // PS4's list is of every firmware at once.
    let platform = manifest.platform;
    let row = atlas_format::firmware::row_of_record(rows, platform, doc["firmware"].as_str());
    let root = match &row {
        Ok(row) => Root::of(row),
        Err(why) if platform != DEFAULT_PLATFORM => return Err(e(why.clone())),
        Err(_) => Root::of(&atlas_format::firmware::ROWS[0]),
    };
    let mut exports = Exports::new(external, measured, root);

    let targets = doc["targets"]
        .as_object()
        .ok_or_else(|| e("targets is an object".into()))?;
    let no_calls = Map::new();
    let calls = match manifest.layout {
        Layout::Flat => &no_calls,
        Layout::Dir => doc["calls"]
            .as_object()
            .ok_or_else(|| e("calls is an object".into()))?,
    };
    if manifest.layout == Layout::Dir {
        if ["values", "unread", "mark"]
            .iter()
            .any(|k| doc.get(*k).is_some())
        {
            return Err(e("only a flat run has values or a mark of its own".into()));
        }
        dir_run(&doc, &lines, calls, dir, &mut exports).map_err(e)?;
    }
    // ps4-abi ABI-126: one header's stamps, the other held to it; the record says which it read.
    let (lines, header) = one_header(&lines).map_err(|w| e(format!("{log_name}: {w}")))?;
    let (context, by_tag) =
        sort_lines(&doc, manifest, &lines, header, log_name, targets, calls).map_err(e)?;
    let void = doc.get("void").and_then(Value::as_object);
    // A directory run that measured nothing (its calls only) is in no measured/ file.
    if manifest.layout == Layout::Dir && targets.is_empty() {
        return Ok(Run {
            id: id.to_string(),
            root,
            record: Value::Null,
            observed: Vec::new(),
            libraries: BTreeSet::new(),
        });
    }

    // A run of a binary that carries its build's nonce (ps4-abi ABI-102): what its runtime prints, and the
    // controls it must state, are held to the runtime of that task. An older run is read as it was.
    let nonce = doc["harness"]["nonce"].is_string();
    let seen = values::read(&doc, &by_tag).map_err(e)?;
    let gates = gates(
        &doc,
        manifest.layout,
        &by_tag,
        targets,
        &context,
        nonce,
        &seen.groups,
    )
    .map_err(e)?;
    let mut record = run_record(
        manifest,
        &doc,
        (log_name, &log_bytes),
        (rows, row.map_err(e)?),
        by_tag.get("stamp"),
        gates.control.as_ref(),
        gates.guard.as_ref(),
    )
    .map_err(e)?;

    let reading = Reading {
        doc: &doc,
        by_tag: &by_tag,
        void,
        layout: manifest.layout,
        nonce,
        log_text: &log_text,
        control_passed: gates.control_passed,
        floors_passed: gates.floors_passed,
    };
    let mut observed = Vec::new();
    let mut libraries = BTreeSet::new();
    // Tag → a stepped target's control verdict (ps4-abi ABI-55), kept in the run's entry.
    let mut stepped_verdicts = Map::new();
    for (tag, target) in targets {
        let (library, seen) = read_target(
            &reading,
            tag,
            target,
            &mut exports,
            &mut stepped_verdicts,
            &e,
        )?;
        libraries.insert(library);
        observed.extend(seen);
    }
    let values::Read { groups, mut unread } = seen;
    for (name, list) in groups {
        let here = format!("values.{name}");
        let of = target_of(&here, &doc["values"][&name], &mut exports).map_err(e)?;
        libraries.insert(of.library.clone());
        // A run whose control failed yields nothing, and its library's file says so.
        let unread = unread.remove(&name).unwrap_or_default();
        let list = list.iter().map(|o| (Kind::Value, json!(o)));
        let list = list.chain(unread.iter().map(|u| (Kind::Unread, json!(u))));
        for (kind, value) in list.filter(|_| gates.control_passed) {
            observed.push(Observed {
                key: of.key.clone(),
                library: of.library.clone(),
                kind,
                from: of.from.clone(),
                task: of.task.clone(),
                value,
                known: Vec::new(),
            });
        }
    }
    if let Some(void) = void {
        if let Some(tag) = void.keys().find(|t| !targets.contains_key(*t)) {
            return Err(e(format!("void.{tag} is not a target")));
        }
    }
    if !stepped_verdicts.is_empty() {
        record.insert("stepped".into(), Value::Object(stepped_verdicts));
    }

    let told = Told {
        doc: &doc,
        log_text: &log_text,
        by_tag: &by_tag,
        control_passed: gates.control_passed,
    };
    corroborate(&told, &mut observed).map_err(e)?;

    Ok(Run {
        id: id.to_string(),
        root,
        record: Value::Object(record),
        observed,
        libraries,
    })
}

/// The controls' verdicts, and what each lets through. A run whose control fails yields nothing of
/// what that control gates, and says so: two fills are gated by the two-fills control, a
/// page-boundary search by the guard control when the run states one (ps4-abi ABI-102), and by the
/// two-fills control in a run from before.
struct Gates {
    control: Option<Value>,
    guard: Option<Value>,
    control_passed: bool,
    floors_passed: bool,
}

fn gates(
    doc: &Value,
    layout: Layout,
    by_tag: &ByTag,
    targets: &Map<String, Value>,
    context: &BTreeSet<&str>,
    nonce: bool,
    seen: &BTreeMap<String, Vec<atlas_format::hardware::values::Observation>>,
) -> Result<Gates, String> {
    let measures = |method: &str| {
        targets
            .values()
            .any(|t| t["method"].as_str() == Some(method))
    };
    let control = if doc["control"].get("repeats").is_some() {
        if !targets.is_empty() {
            return Err(
                "control.repeats is the control of a run with values and no targets".into(),
            );
        }
        Some(values::control(&doc["control"], seen)?)
    } else {
        control_verdict(doc, layout, by_tag, nonce, measures("two-fills"))?
    };
    let guard =
        match doc.get("guard") {
            None if nonce && measures("read-extent-search") => return Err(
                "the run searches for read floors and states no guard control, which a run with a \
                 nonce must (ABI-102)"
                    .into(),
            ),
            None => None,
            Some(g) => Some(guard(g, by_tag, targets, context)?),
        };
    let control_passed = control.as_ref().is_some_and(|c| c["passed"] == true);
    let floors_passed = match &guard {
        Some(g) => g["passed"] == true,
        None => control_passed,
    };
    Ok(Gates {
        control,
        guard,
        control_passed,
        floors_passed,
    })
}

/// What reading each target of a run needs: the run, its lines by tag, the targets it declares
/// void, and what its controls let through.
struct Reading<'a, 'l> {
    doc: &'a Value,
    by_tag: &'a ByTag<'l>,
    void: Option<&'a Map<String, Value>>,
    layout: Layout,
    nonce: bool,
    log_text: &'a str,
    control_passed: bool,
    floors_passed: bool,
}

/// What an entry of a record is of: the argument of a library's function.
struct Of {
    library: String,
    key: String,
    from: Value,
    task: String,
}

/// What `t`, the entry `at` of a record, is of.
fn target_of(at: &str, t: &Value, exports: &mut Exports) -> Result<Of, String> {
    let function = strings(&t["function"], "function")?;
    let library = strings(&t["library"], "library")?;
    let module = strings(&t["module"], "module")?;
    let arg = t["arg"]
        .as_u64()
        .ok_or_else(|| format!("{at}.arg is a number"))?;
    let task = strings(&t["task"], "task")?.to_string();
    // ⚠ The library is not taken on trust: the function's name has to hash to a NID the module
    // exports under that library, per what lists the exports of the run's platform.
    let id = nid(function);
    let since = exports.of(at, function, library, module)?.ok_or_else(|| {
        format!(
            "{at}: {function} ({id}) is not an export of {library} in {module} according to \
             external/"
        )
    })?;
    Ok(Of {
        library: library.to_string(),
        key: format!("{library}:{id}:arg{arg}"),
        from: json!({"function": function, "function_nid": id, "arg": arg, "exported": since}),
        task,
    })
}

/// One target of a run: its library, and what it observed, unless its control did not let it
/// through or the log printed only text for it. `e` names the run in an error.
fn read_target(
    r: &Reading,
    tag: &String,
    target: &Value,
    exports: &mut Exports,
    stepped_verdicts: &mut Map<String, Value>,
    e: &dyn Fn(String) -> String,
) -> Result<(String, Option<Observed>), String> {
    let t = target
        .as_object()
        .ok_or_else(|| e(format!("targets.{tag} is an object")))?;
    unknown_keys(t, TARGET_KEYS, &format!("targets.{tag}")).map_err(e)?;
    let Of {
        library,
        key,
        from,
        task,
    } = target_of(&format!("targets.{tag}"), target, exports).map_err(e)?;
    // A stepped target is gated by its own control steps, whose verdict the run keeps (ps4-abi ABI-55):
    // what a refused call answered is a result, so its steps are kept with their rc.
    let gated = match t["method"].as_str() {
        Some("read-extent-search") => r.floors_passed,
        Some("stepped") => true,
        _ => r.control_passed,
    };
    if !gated {
        return Ok((library, None));
    }
    let lines = r.by_tag.get(tag.as_str()).cloned().unwrap_or_default();
    if lines.is_empty() {
        return Err(e(format!(
            "targets.{tag}: the log has no line with this tag"
        )));
    }
    if let Some(reason) = r.void.and_then(|v| v.get(tag)) {
        let reason = strings(reason, "a void reason").map_err(e)?;
        let value =
            json!({"run": id_of(r.doc), "tag": tag, "log_lines": span(&lines), "reason": reason});
        let seen = Observed {
            key,
            library: library.clone(),
            kind: Kind::Void,
            from,
            task,
            value,
            known: Vec::new(),
        };
        return Ok((library, Some(seen)));
    }
    // A target the harness reports it skipped is a line of text and nothing else. A stepped one
    // still states its verdict: none of its control steps was read.
    if lines.iter().all(|l| matches!(l.entry, Entry::Text(_))) {
        if t["method"] == "stepped" {
            stepped_verdicts.insert(
                tag.clone(),
                json!({"control_steps": [], "passed": false, "why": "not stepped: the run printed text only"}),
            );
        }
        return Ok((library, None));
    }
    let (kind, mut value) = observe(
        tag,
        t,
        &lines,
        r.layout,
        r.nonce,
        r.log_text,
        stepped_verdicts,
    )
    .map_err(e)?;
    value["run"] = json!(id_of(r.doc));
    value["tag"] = json!(tag);
    with_inputs(&mut value, t, tag).map_err(e)?;
    let seen = Observed {
        key,
        library: library.clone(),
        kind,
        from,
        task,
        value,
        known: Vec::new(),
    };
    Ok((library, Some(seen)))
}

/// A run's record as read: the document held to its schema and its place, and its log.
struct Record {
    doc: Value,
    id: String,
    log_name: String,
    log_bytes: Vec<u8>,
    log_text: String,
    lines: Vec<Line>,
}

/// The record `manifest` names, held to its schema, its keys and its place, and the log it names.
fn read_record(manifest: &Manifest) -> Result<Record, String> {
    let dir = manifest.dir.as_path();
    let shown = manifest.path.display().to_string();
    let text = std::fs::read_to_string(&manifest.path).map_err(|e| format!("{shown}: {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
    let m = doc
        .as_object()
        .ok_or_else(|| format!("{shown}: not an object"))?;
    let run = |r: Result<(), String>| r.map_err(|e| format!("{shown}: {e}"));
    let (schema, keys, place) = match manifest.layout {
        Layout::Flat => (RUN_SCHEMA, RUN_KEYS.to_vec(), "the file's name"),
        Layout::Dir => (
            RUN_DIR_SCHEMA,
            [RUN_KEYS, RUN_DIR_KEYS].concat(),
            "the directory's name",
        ),
    };
    run(unknown_keys(m, &keys, "the run"))?;
    if !m
        .get("schema")
        .and_then(Value::as_str)
        .is_some_and(|s| atlas_format::schema::accepts(s, schema))
    {
        return Err(format!("{shown}: schema is not {schema}"));
    }
    let id = strings(&doc["run"], "run").map_err(|e| format!("{shown}: {e}"))?;
    if manifest.id != id {
        return Err(format!("{shown}: run {id:?} is not {place}"));
    }
    // Before its log is read: how a log is read is the platform's.
    run(says_its_platform(&doc, manifest.platform))?;
    let log_name = strings(&doc["log"], "log").map_err(|e| format!("{shown}: {e}"))?;
    let log_bytes = std::fs::read(dir.join(log_name)).map_err(|e| format!("{log_name}: {e}"))?;
    let log_text = String::from_utf8(log_bytes.clone()).map_err(|e| format!("{log_name}: {e}"))?;
    run(says_its_mark(&doc))?;
    let lines = parse_of(&doc, &log_text).map_err(|e| format!("{log_name}: {e}"))?;
    unmasked(&text, &doc, &log_text, &lines).map_err(|e| format!("{shown}: {e}"))?;
    Ok(Record {
        id: id.to_string(),
        log_name: log_name.to_string(),
        doc,
        log_bytes,
        log_text,
        lines,
    })
}

/// decision-14: neither the record nor its klog holds a user id the cut masks (docs/klog-cut.md),
/// and a masked one stands only in the dump of a tag whose target is the login list.
fn unmasked(record: &str, doc: &Value, log_text: &str, lines: &[Line]) -> Result<(), String> {
    if holds_user_id(record) {
        return Err(format!(
            "the record quotes a user id, which it writes as {USER_TOKEN} (decision-14, \
             docs/klog-cut.md)"
        ));
    }
    let tags = user_id_tags(doc);
    if mask_user_ids(log_text, &tags) != log_text {
        return Err(format!(
            "its klog holds a user id the cut masks as {USER_TOKEN}: cut it again from the raw \
             capture (docs/klog-cut.md)"
        ));
    }
    for line in lines {
        if let Entry::Dump { bytes, .. } = &line.entry {
            if bytes.contains(&None) && !tags.contains(&line.tag) {
                return Err(format!(
                    "klog line {}: a masked user id in the dump of {}, whose target is not \
                     {LOGIN_USER_LIST}",
                    line.number, line.tag
                ));
            }
        }
    }
    Ok(())
}

/// The record's own mark, where it has one, is a word and a full stop, and its log is read for values
/// alone.
fn says_its_mark(doc: &Value) -> Result<(), String> {
    let Some(mark) = doc.get("mark") else {
        return Ok(());
    };
    if !mark.as_str().is_some_and(is_mark) {
        return Err("mark is a word and a full stop".into());
    }
    if doc["targets"].as_object().is_none_or(|t| !t.is_empty()) {
        return Err(
            "a log with a mark of its own is read for values alone: it has no targets".into(),
        );
    }
    Ok(())
}

/// ps4-abi decision-29 §6: the record says the platform `here` that it lies with. A run under hardware/
/// is a PS4 run, and a PS5 run is recorded under hardware/ps5/.
fn says_its_platform(doc: &Value, here: &str) -> Result<(), String> {
    let said = doc.get("platform");
    if said.map_or(DEFAULT_PLATFORM, |p| p.as_str().unwrap_or("")) != here {
        return Err(match here {
            DEFAULT_PLATFORM => format!(
                "platform {}: a run under hardware/ is a PS4 run, and a PS5 run is recorded \
                 under hardware/ps5/",
                doc["platform"]
            ),
            other => format!(
                "a run under {} says platform: {other:?} (decision-29 §6), and this one says {}",
                atlas_format::runs::shown_dir(other),
                said.map_or("nothing".into(), Value::to_string)
            ),
        });
    }
    Ok(())
}

/// A run's log lines, by tag.
type ByTag<'l> = BTreeMap<&'l str, Vec<&'l Line>>;

/// A run's log lines by tag, each held to the record: one header the record says it read
/// (ps4-abi ABI-126), the stamp's sdk (ps4-abi decision-29 §5), and every tag a target, a
/// marker of the run's own or declared context. The context is returned beside them.
fn sort_lines<'l>(
    doc: &'l Value,
    manifest: &Manifest,
    lines: &'l [Line],
    header: Header,
    log_name: &str,
    targets: &Map<String, Value>,
    calls: &Map<String, Value>,
) -> Result<(BTreeSet<&'l str>, ByTag<'l>), String> {
    if header == Header::Closing && doc.get("header").and_then(Value::as_str) != Some("closing") {
        return Err(
            "the log has no run.begin before its closing header, and the record does not say it \
             read the closing one"
                .into(),
        );
    }
    // ps4-abi decision-29 §5: the record's sdk is its stamp's, or neither has one; a flat record has none.
    sdk_agrees(doc, lines, manifest.platform)?;
    let layout = manifest.layout;
    let context: BTreeSet<&str> = doc["context"]
        .as_array()
        .ok_or_else(|| "context is a list of tags".to_string())?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let read = values::tags(doc);
    let mut by_tag: BTreeMap<&str, Vec<&Line>> = BTreeMap::new();
    for line in lines {
        // A directory run's own markers were checked above; a call that measures nothing is context.
        let marker = layout == Layout::Dir
            && (line.tag.starts_with("run.")
                || calls.contains_key(&line.tag)
                || doc["guard"]["tag"].as_str() == Some(line.tag.as_str()));
        if line.tag != "stamp"
            && !marker
            && !targets.contains_key(&line.tag)
            && !context.contains(line.tag.as_str())
            && !read.contains(line.tag.as_str())
        {
            return Err(format!(
                "{log_name}:{}: tag {:?} is neither a target nor declared context",
                line.number, line.tag
            ));
        }
        by_tag.entry(line.tag.as_str()).or_default().push(line);
    }
    Ok((context, by_tag))
}

/// The call a target's record names, and the bytes the harness set itself before it, beside its
/// observation.
fn with_inputs(value: &mut Value, t: &Map<String, Value>, tag: &str) -> Result<(), String> {
    // A generated record has no prose for the call: the source beside it is the call.
    if let Some(call) = t.get("call") {
        value["call"] = call.clone();
    }
    // Bytes the harness sets itself before the call (an in-parameter such as a size field):
    // excluded from the fill, and said so, so that "not written" is not read as "not measured".
    if let Some(input) = t.get("input") {
        let ok = input["offset"].as_u64().is_some()
            && input["bytes"].as_u64().is_some_and(|b| b > 0)
            && input["why"].as_str().is_some_and(|w| !w.trim().is_empty());
        if !ok {
            return Err(format!(
                "targets.{tag}.input is {{offset, bytes, why}}, and may have value"
            ));
        }
        // What it was set to, so that the dump says what the call did to it.
        if let Some(set) = input.get("value") {
            let set = set.as_str().and_then(parse_dump);
            if set.is_none_or(|v| Some(v.len() as u64) != input["bytes"].as_u64()) {
                return Err(format!(
                    "targets.{tag}.input.value is hex bytes, as many as the input has"
                ));
            }
        }
        value["input"] = input.clone();
    }
    Ok(())
}

/// A run's entry in `measured/<platform>/hardware/<lib>.json` before its observations: its log and
/// record, the firmware row it is held to (ps4-abi ABI-90, decision-29 §6), its stamp and its controls'
/// verdicts.
fn run_record(
    manifest: &Manifest,
    doc: &Value,
    (log_name, log_bytes): (&str, &[u8]),
    (rows, row): (&[Row], &Row),
    stamp_lines: Option<&Vec<&Line>>,
    control: Option<&Value>,
    guard: Option<&Value>,
) -> Result<Map<String, Value>, String> {
    let mut record = Map::new();
    record.insert("log".into(), json!(manifest.shown(log_name)));
    record.insert("log_sha256".into(), json!(atlas_shared::sha256(log_bytes)));
    record.insert(
        "record".into(),
        json!(manifest.shown(
            manifest
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
        )),
    );
    for key in [
        "firmware",
        "title",
        "package",
        "harness",
        "custody",
        "raw_capture",
    ] {
        record.insert(key.into(), doc[key].clone());
    }
    // Every run that measures is held to a row of the firmware table (ps4-abi ABI-90, decision-29 §6): by
    // its record, and by its stamp where it has one. The row decides the root its facts go to.
    let key = match Root::of(row).is_base() {
        true => "reference_firmware",
        false => "firmware_row",
    };
    record.insert(key.into(), json!(row.firmware));
    // ps4-abi decision-29 §6: only where recorded. A committed run has none, and absent means not recorded
    // (and, for platform, ps4).
    for key in ["sdk", "console", "platform"] {
        if let Some(v) = doc.get(key) {
            record.insert(key.into(), v.clone());
        }
    }
    let stamp = match stamp_lines {
        Some(lines) => Some(stamp(lines, doc, rows, row)?),
        None => None,
    };
    // PS4's first runs came before the stamp. No other platform's did, and a person's word for the
    // console is not enough where the platform decides what a run may back (atl-107.120).
    let stamped = stamp.as_ref().is_some_and(|s| s["sw_version"].is_string());
    if row.platform != DEFAULT_PLATFORM && !stamped {
        return Err(format!(
            "the log has no stamp with the firmware, and a {} run is known by it",
            row.platform.to_uppercase()
        ));
    }
    if let Some(stamp) = stamp {
        record.insert("stamp".into(), stamp);
    }
    record.insert("control".into(), control.cloned().unwrap_or(Value::Null));
    if let Some(g) = guard {
        record.insert("guard".into(), g.clone());
    }
    Ok(record)
}

/// The verdict of a run's two-fills control (ps4-abi ABI-102): a control that wrote exactly its bytes once
/// each fill passed. `None` for a directory run that states none and measures nothing by two fills.
fn control_verdict(
    doc: &Value,
    layout: Layout,
    by_tag: &BTreeMap<&str, Vec<&Line>>,
    nonce: bool,
    two_fill_targets: bool,
) -> Result<Option<Value>, String> {
    let control = &doc["control"];
    Ok(if control.is_null() && (layout == Layout::Dir) {
        if two_fill_targets {
            return Err("the run measures by two fills and states no control".into());
        }
        None
    } else {
        let control_tag = strings(&control["tag"], "control.tag")?;
        let expected = control["bytes"]
            .as_u64()
            .ok_or_else(|| "control.bytes is a number".to_string())?;
        let control_lines = by_tag.get(control_tag).cloned().unwrap_or_default();
        let control_obs = two_fills(control_tag, &control_lines, None, nonce)?;
        let passed = control_obs["rc"] == json!([0, 0])
            && control_obs["written"] == json!({"first": 0, "end": expected})
            && control_obs["one_fill_only"] == json!({"0xaa": 0, "0x55": 0});
        let observed_text = match &control_obs["written"] {
            Value::Null => format!("rc {}, nothing written", control_obs["rc"]),
            w => format!(
                "rc {}, wrote [{}, {})",
                control_obs["rc"], w["first"], w["end"]
            ),
        };
        Some(json!({
            "tag": control_tag,
            "expected_bytes": expected,
            "why": control["why"],
            "observed": observed_text,
            "passed": passed,
        }))
    })
}

/// What one target's lines show, by its method: two fills, a page-boundary search, or a stepped
/// table (ps4-abi ABI-55), whose control verdict goes to `stepped_verdicts`.
fn observe(
    tag: &str,
    t: &Map<String, Value>,
    lines: &[&Line],
    layout: Layout,
    nonce: bool,
    log_text: &str,
    stepped_verdicts: &mut Map<String, Value>,
) -> Result<(Kind, Value), String> {
    let method = strings(&t["method"], "method")?;
    Ok(match method {
        "two-fills" => {
            let input = t
                .get("input")
                .and_then(|i| Some((i["offset"].as_u64()?, i["bytes"].as_u64()?)));
            (Kind::Structure, two_fills(tag, lines, input, nonce)?)
        }
        "read-extent-search" => {
            // The table's input is `{offset, bytes}`; the runtime names it `[from, to)`.
            let input = t
                .get("input")
                .and_then(|i| Some((i["offset"].as_u64()?, i["bytes"].as_u64()?)))
                .map(|(o, n)| (o, o + n));
            (
                Kind::Floor,
                json!({"fills": read_extent(tag, lines, layout, input)?}),
            )
        }
        // ps4-abi ABI-55: a directory run's only, since its table's steps are compiled into the payload.
        "stepped" if layout == Layout::Dir => {
            let obs = stepped(tag, lines, &t["steps"], log_text)?;
            let controls: Vec<Value> = obs["steps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| s["kind"] == "control")
                .map(|s| json!({"step": s["step"], "rc": s["rc"]}))
                .collect();
            stepped_verdicts.insert(
                tag.to_string(),
                json!({"control_steps": controls, "passed": obs["controls_passed"]}),
            );
            (Kind::Stepped, obs)
        }
        other => return Err(format!("targets.{tag}: no method {other:?}")),
    })
}

/// What a directory run's record claims beyond a flat one's, checked against its log and its
/// directory: the log is one run from `run.begin` to `run.end` of the experiment the record names,
/// every function the record says a tag called is the one the log's `run.call` names for it (both
/// ways), a call that names its library is an export of it, and the source it names is beside it.
pub(super) fn dir_run(
    doc: &Value,
    lines: &[Line],
    calls: &Map<String, Value>,
    dir: &Path,
    exports: &mut Exports,
) -> Result<(), String> {
    let markers = declared_calls(lines)?;
    let experiment = strings(&doc["harness"]["experiment"], "harness.experiment")?;
    // ps4-abi ABI-126: which header the record's stamp was read from. Absent is the opening one.
    let header = match doc.get("header") {
        None => Header::Opening,
        Some(h) if h == "opening" => Header::Opening,
        Some(h) if h == "closing" => Header::Closing,
        Some(h) => return Err(format!("header {h} is neither \"opening\" nor \"closing\"")),
    };
    // ps4-abi ABI-127: how the run reached the host. Absent is the console's log, every run before.
    match doc.get("transport") {
        None => {}
        Some(t) if t == "klog" || t == "server" => {}
        Some(t) => return Err(format!("transport {t} is neither \"klog\" nor \"server\"")),
    }
    let nonce = doc["harness"]["nonce"].as_str();
    let Some((last, end)) = &markers.end else {
        return Err("the log is not one run: it has no run.end line".into());
    };
    match (&markers.begin, header) {
        (Some((first, begin)), Header::Opening) => {
            if *first != 1 || begin != experiment {
                return Err(format!(
                    "the log is not one run of {experiment}: run.begin {begin} at line {first}"
                ));
            }
        }
        // The console's log lost the run's first lines: the closing header stands for them, and
        // only a run with a nonce prints one.
        (None, Header::Closing) => match (&markers.close, nonce) {
            (Some((_, name)), Some(_)) if name == experiment => {}
            (Some((at, name)), _) => {
                return Err(format!(
                    "the closing header at line {at} is {name}'s, in a record of {experiment} \
                     with nonce {nonce:?}"
                ))
            }
            (None, _) => {
                return Err(
                    "the record reads its stamp from the closing header, and the log has no \
                     run.close"
                        .into(),
                )
            }
        },
        (Some(_), Header::Closing) => {
            return Err(
                "the record reads its stamp from the closing header, and the log has its \
                 run.begin"
                    .into(),
            )
        }
        (None, Header::Opening) => {
            return Err(
                "the log is not one run: it has no run.begin, and the record does not say its \
                 stamp is the closing header's"
                    .into(),
            )
        }
    }
    if *last != lines.len() || end != experiment {
        return Err(format!(
            "the log is not one run of {experiment}: run.end {end} at line {last} of {}",
            lines.len()
        ));
    }
    // The nonce ties the log to the binary (ps4-abi ABI-102): every marker carries the one the record read
    // out of the binary, or, in a run from before, neither marker and the record carry one.
    let (b, en, c) = (
        markers.begin_nonce.as_deref(),
        markers.end_nonce.as_deref(),
        markers.close_nonce.as_deref(),
    );
    if (markers.begin.is_some() && b != nonce)
        || en != nonce
        || (markers.close.is_some() && c != nonce)
    {
        return Err(format!(
            "the record's nonce is {nonce:?}, and the log's run.begin carries {b:?}, its run.close \
             {c:?} and its run.end {en:?}: the log is not of the binary the record names"
        ));
    }
    if let Some(n) = nonce {
        if !is_nonce(n) {
            return Err(format!("harness.nonce {n:?} is not a nonce"));
        }
        // And the stamp's commit is the build's, which record checked against the binary.
        let commit = strings(&doc["harness"]["commit"], "harness.commit")?;
        let stamped = lines.iter().find_map(|l| match &l.entry {
            Entry::Text(t) if l.tag == "stamp" => {
                scan(t, "commit {}   package {}   title {}").map(|v| v[0].trim().to_string())
            }
            _ => None,
        });
        if stamped.as_deref() != Some(commit) {
            return Err(format!(
                "a run with a nonce is stamped with its build's commit {commit}, and this log's \
                 stamp says {stamped:?}"
            ));
        }
    }
    match &doc["harness"]["source"] {
        Value::Null => {}
        Value::String(s) if !s.contains('/') && s != RUN_RECORD && s != RUN_LOG => {
            if !dir.join(s).is_file() {
                return Err(format!("harness.source {s} is not in the run's directory"));
            }
        }
        other => return Err(format!("harness.source {other} is not a file name")),
    }
    let sha = strings(&doc["harness"]["binary_sha256"], "harness.binary_sha256")?;
    if sha.len() != 64 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("harness.binary_sha256 {sha:?} is not a sha256"));
    }
    let targets = doc["targets"].as_object().cloned().unwrap_or_default();
    for (tag, t) in targets.iter().chain(calls) {
        let function = strings(&t["function"], &format!("{tag}.function"))?;
        match markers.calls.get(tag) {
            Some(logged) if logged == function => {}
            Some(logged) => {
                return Err(format!(
                    "{tag}: the record names {function} and the log's run.call names {logged}"
                ))
            }
            None => {
                return Err(format!(
                    "{tag}: the record names {function} and the log has no run.call for {tag}"
                ))
            }
        }
    }
    if let Some(tag) = markers
        .calls
        .keys()
        .find(|t| !targets.contains_key(*t) && !calls.contains_key(*t))
    {
        return Err(format!(
            "the log's run.call for {tag} is in neither the record's targets nor its calls"
        ));
    }
    for (tag, c) in calls {
        let c = c
            .as_object()
            .ok_or_else(|| format!("calls.{tag} is an object"))?;
        unknown_keys(c, CALL_KEYS, &format!("calls.{tag}"))?;
        match (c.get("library"), c.get("module")) {
            (None, None) => {}
            (Some(library), Some(module)) => {
                let (library, module) = (strings(library, "library")?, strings(module, "module")?);
                let function = c["function"].as_str().unwrap_or("");
                exports.of(&format!("calls.{tag}"), function, library, module)?;
            }
            _ => {
                return Err(format!(
                    "calls.{tag}: a library without its module, or the reverse"
                ))
            }
        }
    }
    Ok(())
}

pub(super) fn id_of(doc: &Value) -> String {
    doc["run"].as_str().unwrap_or("").to_string()
}

/// A run's record and the raw capture it names, read and held to the record's sha256. The record says
/// its platform and its mark as the ingest asks, since the cut goes by both.
struct Capture {
    shown: String,
    doc: Value,
    file: String,
    text: String,
    first: usize,
    last: usize,
    /// The run's klog, beside its record.
    klog: std::path::PathBuf,
}

/// The runs under `dir` whose record names no raw capture, by id: a program's own lines, kept as its
/// author cut them (atl-107.119). Nothing here holds such a klog to what the console printed.
pub fn without_raw(dir: &Path) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for m in manifests(dir)? {
        let shown = m.path.display();
        let text = std::fs::read_to_string(&m.path).map_err(|e| format!("{shown}: {e}"))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{shown}: {e}"))?;
        // A log with the harness's mark is cut from a capture, which its record names.
        if doc["raw_capture"].is_null() && doc.get("mark").is_some() {
            out.push(m.id);
        }
    }
    Ok(out)
}

fn capture(manifest: &Manifest, raw_dir: &Path) -> Result<Capture, String> {
    let shown = manifest.path.display().to_string();
    let doc: Value = serde_json::from_str(
        &std::fs::read_to_string(&manifest.path).map_err(|e| format!("{shown}: {e}"))?,
    )
    .map_err(|e| format!("{shown}: {e}"))?;
    says_its_platform(&doc, manifest.platform)
        .and_then(|()| says_its_mark(&doc))
        .map_err(|e| format!("{shown}: {e}"))?;
    let raw = &doc["raw_capture"];
    let (Some(file), Some(want), Some([first, last])) = (
        raw["file"].as_str(),
        raw["sha256"].as_str(),
        raw["lines"].as_array().map(Vec::as_slice),
    ) else {
        return Err(format!(
            "{shown}: raw_capture is {{file, sha256, lines: [first, last]}}"
        ));
    };
    let path = raw_dir.join(file);
    let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if atlas_shared::sha256(&bytes) != want {
        return Err(format!("{}: sha256 is not {want}", path.display()));
    }
    let log = doc["log"].as_str().unwrap_or("");
    Ok(Capture {
        file: file.to_string(),
        text: String::from_utf8_lossy(&bytes).into_owned(),
        first: first.as_u64().unwrap_or(0) as usize,
        last: last.as_u64().unwrap_or(0) as usize,
        klog: manifest.dir.join(log),
        doc,
        shown,
    })
}

impl Capture {
    /// The run's klog as the cut makes it, which the ingest reads. A line that it does not read may be
    /// another process's, and then its place in the capture is told and never its text.
    fn klog(&self) -> Result<String, String> {
        let upto = |last: usize| cut(&self.text, self.first, last, &self.doc);
        let klog = upto(self.last);
        let Err(why) = parse_of(&self.doc, &klog) else {
            return Ok(klog);
        };
        let numbered = why.strip_prefix("line ").and_then(|w| w.split_once(':'));
        let number = numbered.and_then(|(n, _)| n.parse::<usize>().ok());
        let at = number.map(|number| {
            let last = self.last.min(self.text.lines().count());
            let taken: Vec<usize> = (self.first..=last).collect();
            self.first + taken.partition_point(|n| upto(*n).lines().count() < number)
        });
        Err(format!(
            "{}: the cut of {} takes {}, which the ingest does not read, so no klog is written. It \
             may be another process's line, and is not shown",
            self.shown,
            self.file,
            at.map_or("a line".into(), |at| format!("line {at}")),
        ))
    }
}

/// Check a run's klog against the raw capture it was cut from, and every corroborating line against
/// the capture too. `raw_dir` holds the captures by file name.
pub fn verify_raw(dir: &Path, raw_dir: &Path) -> Result<usize, String> {
    let mut checked = 0;
    let without = without_raw(dir)?;
    for manifest in manifests(dir)? {
        if without.contains(&manifest.id) {
            continue;
        }
        let shown = manifest.path.display().to_string();
        let c = capture(&manifest, raw_dir)?;
        let (doc, file, first, last) = (&c.doc, &c.file, c.first, c.last);
        let log = doc["log"].as_str().unwrap_or("");
        let kept = std::fs::read_to_string(&c.klog).map_err(|e| format!("{log}: {e}"))?;
        if cut(&c.text, first, last, doc) != kept {
            let (mark, bare) = match doc["mark"].as_str() {
                mark if doc["platform"] == "ps5" => (
                    mark.unwrap_or(UNTAGGED_MARK),
                    " without the recorder's time,",
                ),
                None => (MARK, ""),
                Some(mark) => (mark, " without the recorder's time and the klog's tag,"),
            };
            return Err(format!(
                "{log} is not lines {first}-{last} of {file} filtered to {mark:?},{bare} the user \
                 ids masked (docs/klog-cut.md)"
            ));
        }
        let raw_lines: Vec<&str> = c.text.lines().collect();
        for q in doc["corroboration"].as_array().into_iter().flatten() {
            let Some(n) = q["source"]["raw_line"].as_u64() else {
                continue;
            };
            // decision-14: the quote is the capture's line with its user id masked.
            let line = raw_lines
                .get((n as usize).wrapping_sub(1))
                .map(|l| mask_text(l));
            if line.as_deref() != q["source"]["text"].as_str() {
                return Err(format!(
                    "{shown}: line {n} of {file} is not the text quoted, its user id masked"
                ));
            }
        }
        checked += 1;
    }
    Ok(checked)
}

/// Every run's klog under `dir` cut again from the raw capture its record names ([`cut`]: the
/// lines the record states, the user ids masked), and written beside the record. The klogs
/// written, by count. A capture missing, or not of the record's sha256, a record that does not say the
/// platform it lies with, and a cut that the ingest does not read are refused before any klog is
/// written, so no other process's line reaches the disk and the klog that was there stays.
pub fn cut_from_raw(dir: &Path, raw_dir: &Path) -> Result<usize, String> {
    let without = without_raw(dir)?;
    let captures = manifests(dir)?
        .iter()
        .filter(|m| !without.contains(&m.id))
        .map(|m| capture(m, raw_dir))
        .collect::<Result<Vec<_>, _>>()?;
    let klogs = captures.iter().map(Capture::klog);
    let klogs = klogs.collect::<Result<Vec<_>, _>>()?;
    for (c, text) in captures.iter().zip(klogs) {
        std::fs::write(&c.klog, text).map_err(|e| format!("{}: {e}", c.klog.display()))?;
    }
    Ok(captures.len())
}

// How a run lies under `hardware/` and every run found there, and what the generator reads of
// them for display, are atlas-shared's `runs` (decision-3).

/// A run's declarations in its klog (ps4-abi decision-26): the `run.begin` and `run.end` names and, per
/// `run.call <tag> <function>` line, the function the program called under that tag.
pub fn declared_calls(lines: &[Line]) -> Result<RunMarkers, String> {
    let mut out = RunMarkers::default();
    for line in lines {
        let Entry::Text(data) = &line.entry else {
            if line.tag.starts_with("run.") {
                return Err(format!(
                    "line {}: a {} line of no known shape",
                    line.number, line.tag
                ));
            }
            continue;
        };
        let words: Vec<&str> = data.split_whitespace().collect();
        match (line.tag.as_str(), words.as_slice()) {
            ("run.begin", [name, rest @ ..]) if out.begin.is_none() && rest.len() < 2 => {
                out.begin = Some((line.number, name.to_string()));
                out.begin_nonce = rest.first().map(|n| n.to_string());
            }
            ("run.end", [name, rest @ ..]) if out.end.is_none() && rest.len() < 2 => {
                out.end = Some((line.number, name.to_string()));
                out.end_nonce = rest.first().map(|n| n.to_string());
            }
            // ps4-abi ABI-126: the closing header, which only a runtime with a nonce prints.
            ("run.close", [name, nonce]) if out.close.is_none() => {
                out.close = Some((line.number, name.to_string()));
                out.close_nonce = Some(nonce.to_string());
            }
            ("run.call", [tag, function]) => {
                let second = out
                    .calls
                    .insert(tag.to_string(), function.to_string())
                    .is_some();
                if second {
                    return Err(format!(
                        "line {}: a second run.call for tag {tag}",
                        line.number
                    ));
                }
            }
            (t, _) if t.starts_with("run.") => {
                return Err(format!(
                    "line {}: {t} {data:?} is not a run marker this tool knows",
                    line.number
                ))
            }
            _ => {}
        }
    }
    Ok(out)
}

/// What [`declared_calls`] reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunMarkers {
    /// The line and the name of `run.begin` and of `run.end`.
    pub begin: Option<(usize, String)>,
    pub end: Option<(usize, String)>,
    /// The build's nonce each marker carries, since ps4-abi ABI-102; `None` on a marker from before.
    pub begin_nonce: Option<String>,
    pub end_nonce: Option<String>,
    /// The line and the name of `run.close`, and its nonce (ps4-abi ABI-126): the closing header's marker.
    pub close: Option<(usize, String)>,
    pub close_nonce: Option<String>,
    /// Tag → the function `run.call` names.
    pub calls: BTreeMap<String, String>,
}
