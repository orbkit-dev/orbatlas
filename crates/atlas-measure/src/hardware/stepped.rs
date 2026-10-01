// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A stepped observation (ps4-abi ABI-55): each step of an experiment's table, compared with the first.

use super::*;

/// The time of receipt a klog line begins with, `HH:MM:SS.mmm`, in milliseconds since midnight.
pub(super) fn received_ms(log: &str, number: usize) -> Option<u64> {
    let stamp = log.lines().nth(number.checked_sub(1)?)?.get(..12)?;
    let (h, rest) = stamp.split_once(':')?;
    let (m, rest) = rest.split_once(':')?;
    let (s, ms) = rest.split_once('.')?;
    let n = |t: &str| t.parse::<u64>().ok();
    Some(((n(h)? * 60 + n(m)?) * 60 + n(s)?) * 1000 + n(ms)?)
}

/// One `stepped` target (ps4-abi ABI-55): per step of the table, the prompt the runtime printed, the rc and
/// the whole buffer's dump, held to the table's steps in order, and each step's bytes compared with
/// the first step's. `log` is the klog's text, whose receive times say how long each wait was.
pub(super) fn stepped(
    tag: &str,
    lines: &[&Line],
    table: &Value,
    log: &str,
) -> Result<Value, String> {
    let at = |what: String| format!("{tag}: {what}");
    let want = table
        .as_array()
        .ok_or_else(|| at("a stepped target without its steps".into()))?;
    let mut groups: Vec<(&Line, Vec<&Line>)> = Vec::new();
    for line in lines {
        match &line.entry {
            Entry::Step { .. } => groups.push((line, Vec::new())),
            Entry::StepRead { .. } | Entry::Dump { .. } => match groups.last_mut() {
                Some((_, rest)) => rest.push(line),
                None => {
                    return Err(at(format!(
                        "line {}: comes before any step's prompt",
                        line.number
                    )))
                }
            },
            _ => {
                return Err(at(format!(
                    "line {}: not a line a stepped run prints",
                    line.number
                )))
            }
        }
    }
    if groups.len() != want.len() {
        return Err(at(format!(
            "the log has {} step(s) and the table {}: the run is not the table's",
            groups.len(),
            want.len()
        )));
    }
    let mut size: Option<u64> = None;
    let mut read: Vec<(StepBytes, Value)> = Vec::new();
    for ((prompt, rest), w) in groups.iter().zip(want) {
        let Entry::Step {
            id,
            kind,
            wait_ms,
            text,
        } = &prompt.entry
        else {
            return Err(at(format!("line {}: not a step's prompt", prompt.number)));
        };
        // ⚠ The prompt the person read is the one the record describes, or the run is of nothing.
        if w["step"] != id.as_str()
            || w["kind"] != kind.as_str()
            || w["wait_ms"] != *wait_ms
            || w["text"] != text.as_str()
        {
            return Err(at(format!(
                "line {}: the log's step is {id} {kind}, {wait_ms} ms, {text:?}, and the table's \
                 is {} {}, {} ms, {}",
                prompt.number, w["step"], w["kind"], w["wait_ms"], w["text"]
            )));
        }
        let Some((first, dump_lines)) = rest.split_first() else {
            return Err(at(format!(
                "line {}: step {id} has no rc line",
                prompt.number
            )));
        };
        let Entry::StepRead {
            id: rid,
            rc,
            bytes,
            clock,
        } = &first.entry
        else {
            return Err(at(format!(
                "line {}: step {id}'s rc line comes first after its prompt",
                first.number
            )));
        };
        if rid != id
            || dump_lines
                .iter()
                .any(|l| !matches!(l.entry, Entry::Dump { .. }))
        {
            return Err(at(format!(
                "line {}: step {id} reads once, as step {id}, and then dumps",
                first.number
            )));
        }
        if size.is_some_and(|s| s != *bytes) {
            return Err(at(format!(
                "line {}: step {id} reads {bytes} bytes, and an earlier step {size:?}",
                first.number
            )));
        }
        size = Some(*bytes);
        let dump = dumped(dump_lines)
            .map_err(at)?
            .into_iter()
            .collect::<Option<Vec<u8>>>()
            .ok_or_else(|| {
                at(format!(
                    "line {}: step {id} dumps a masked user id, which only a login list holds",
                    first.number
                ))
            })?;
        if dump.len() as u64 != *bytes {
            return Err(at(format!(
                "line {}: step {id} dumps {} of the {bytes} bytes it read: rows are missing",
                first.number,
                dump.len()
            )));
        }
        // How long the wait was by the payload's own clock, read as microseconds (STEP_CLOCK), and
        // apart from it, as the host received the lines, which the console's log batches.
        let (clock, waited) = match clock {
            Some((a, b)) => (json!({"start": a, "end": b}), json!((b - a) / 1000)),
            None => (Value::Null, Value::Null),
        };
        let received = match (
            received_ms(log, prompt.number),
            received_ms(log, first.number),
        ) {
            (Some(a), Some(b)) => json!((b + 86_400_000 - a) % 86_400_000),
            _ => Value::Null,
        };
        let mut all = vec![*prompt];
        all.extend(rest.iter().copied());
        read.push((
            StepBytes {
                control: kind == "control",
                rc: *rc,
                dump: dump.clone(),
            },
            json!({
                "step": id,
                "kind": kind,
                "text": text,
                "wait_ms": wait_ms,
                "waited_ms": waited,
                "clock": clock,
                "received_ms": received,
                "rc": format!("0x{rc:08x}"),
                "log_lines": span(&all),
                "dump": hex_string(&dump),
            }),
        ));
    }
    let bytes: Vec<StepBytes> = read
        .iter()
        .map(|(b, _)| StepBytes {
            control: b.control,
            rc: b.rc,
            dump: b.dump.clone(),
        })
        .collect();
    let (without, changed) = compare_steps(&bytes);
    let controls_passed = bytes.iter().filter(|s| s.control).all(|s| s.rc == 0);
    let steps: Vec<Value> = read
        .into_iter()
        .zip(changed)
        .map(|((b, mut v), c)| {
            match c {
                Some(c) => v["changed"] = json!(c),
                None => {
                    v["changed"] = Value::Null;
                    v["not_compared"] = json!(if controls_passed {
                        format!(
                            "the call returned rc 0x{:08x} at this step, so its bytes are not its \
                             output",
                            b.rc
                        )
                    } else {
                        "a control step's call did not return 0, so what the steps are compared \
                         with, or what changes by itself, is unknown"
                            .to_string()
                    });
                }
            }
            v
        })
        .collect();
    Ok(json!({
        "log_lines": span(lines),
        "bytes": size,
        "reference": want.first().map_or(Value::Null, |s| s["step"].clone()),
        "controls_passed": controls_passed,
        "without_input": without,
        "steps": steps,
    }))
}
