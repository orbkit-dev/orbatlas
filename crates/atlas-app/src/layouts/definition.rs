// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The definition, the grid and the fields (ps4-abi doc-5 §7.2).

use super::*;

/// What the definition is measured at, after it: the key, whose argument it is, the extent and its
/// method, and the console run where there is one.
pub fn definition_context(session: &Session, key: &str) -> Vec<String> {
    let measured = session.measured();
    let record = &measured["structures"][key];
    let nid = record["from"]["function_nid"].as_str().unwrap_or("");
    let mut parts = vec![key.to_string()];
    if let Some(arg) = record["from"]["arg"].as_u64() {
        parts.push(format!("arg {arg} of {}", function_name(session, nid)));
    } else if record["from"]["ret"] == true {
        parts.push(format!("what {} returns", function_name(session, nid)));
    }
    let size = &record["write_extent"];
    parts.push(match size["bytes"].as_u64() {
        Some(b) => format!("{b} B · {}", method_word(size)),
        // By the code read alone (atl-107.87).
        None => match session.sized(key) {
            Some((_, Some(said))) => said,
            _ if atlas_choices::reach::is_read_only(record) => {
                "no extent; read in the code, and no run saw it".into()
            }
            _ => "no extent".into(),
        },
    });
    if let Some(runs) = size["console"].as_str() {
        parts.push(runs.to_string());
    }
    parts
}

/// One byte of one lane of a grid row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cell {
    pub byte: u64,
    /// The access symbol, `·` a byte of the extent nothing touched, a space beyond it or under
    /// another lane's access.
    pub symbol: char,
    /// The access drawn here, an index of [`Model::accesses`], and the key it was measured at.
    pub access: Option<usize>,
    pub key: Option<usize>,
    /// A field begins at this byte.
    pub boundary: bool,
    /// A clear continues from the byte before.
    pub band: bool,
}

/// Sixteen bytes of the layout: every access in a lane where it fits, clears first, and FreeBSD's
/// members under them where its header agrees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GridRow {
    pub base: u64,
    pub lanes: Vec<Vec<Cell>>,
    /// FreeBSD's members under the row's bytes, three columns a byte, `┊` where one begins.
    pub freebsd: Option<String>,
}

/// The byte grid of `m`, 16 bytes a row (ps4-abi doc-5 §7.2).
pub fn grid(m: &Model, proposal: &Proposal) -> Vec<GridRow> {
    let starts: BTreeSet<u64> = m
        .fields
        .iter()
        .filter_map(span)
        .map(|(o, _)| o)
        .filter(|o| *o > 0)
        .collect();
    let proposed: Option<Vec<(u64, u64, String)>> = proposal.as_ref().ok().map(|(_, f)| {
        f.iter()
            .filter_map(|f| {
                let (o, e) = span(f)?;
                Some((o, e, f["name"].as_str().unwrap_or("?").to_string()))
            })
            .collect()
    });
    let rows = m.bytes.div_ceil(ROW).max(1);
    let mut out = Vec::new();
    for row in 0..rows {
        let base = row * ROW;
        let end = (base + ROW).min(m.bytes.max(1));
        // Lanes: clears first, so a band is one line; then every other access where it fits.
        let mut lanes: Vec<Vec<usize>> = Vec::new();
        let mut order: Vec<usize> = (0..m.accesses.len())
            .filter(|i| {
                let a = &m.accesses[*i];
                a.offset < end && base < a.end()
            })
            .collect();
        order.sort_by_key(|i| (!m.accesses[*i].clear, m.accesses[*i].offset));
        for i in order {
            let a = &m.accesses[i];
            let free = lanes.iter().position(|lane| {
                lane.iter().all(|j| {
                    let b = &m.accesses[*j];
                    a.end() <= b.offset || b.end() <= a.offset
                })
            });
            match free {
                Some(l) => lanes[l].push(i),
                None => lanes.push(vec![i]),
            }
        }
        if lanes.is_empty() {
            lanes.push(Vec::new());
        }
        let cells = lanes
            .iter()
            .enumerate()
            .map(|(l, lane)| {
                (base..base + ROW)
                    .map(|byte| {
                        let hit = lane.iter().copied().find(|i| {
                            let a = &m.accesses[*i];
                            a.offset <= byte && byte < a.end()
                        });
                        let symbol = match hit {
                            Some(i) => m.accesses[i].symbol(),
                            None if byte >= m.bytes => ' ',
                            None if l == 0
                                && !m
                                    .accesses
                                    .iter()
                                    .any(|a| a.offset <= byte && byte < a.end()) =>
                            {
                                '·'
                            }
                            None => ' ',
                        };
                        Cell {
                            byte,
                            symbol,
                            access: hit,
                            key: hit.map(|i| m.accesses[i].key),
                            boundary: starts.contains(&byte) && byte < m.bytes,
                            // Within a row a clear is one band; each row begins aligned.
                            band: byte > base
                                && hit.is_some_and(|i| {
                                    let a = &m.accesses[i];
                                    a.clear && a.offset < byte
                                }),
                        }
                    })
                    .collect()
            })
            .collect();
        let freebsd = proposed.as_ref().map(|members| {
            let mut cells: Vec<char> = vec![' '; (ROW * 3) as usize];
            for (o, e, name) in members
                .iter()
                .filter(|(o, e, _)| *o < base + ROW && base < *e)
            {
                let from = (*o).max(base);
                let first = ((from - base) * 3) as usize;
                let stop = ((e.min(&(base + ROW)) - base) * 3) as usize;
                let text: Vec<char> = if *o >= base {
                    std::iter::once('┊').chain(name.chars()).collect()
                } else {
                    Vec::new()
                };
                for (at, c) in (first..stop).zip(text) {
                    cells[at] = c;
                }
            }
            cells.into_iter().collect()
        });
        out.push(GridRow {
            base,
            lanes: cells,
            freebsd,
        });
    }
    out
}

/// The grid as text, a line per lane: `+0010 ` then each byte as a separator (`│` a field begins,
/// `▒` a clear goes on) and two characters, its symbol and the key's digit where several are bound;
/// FreeBSD's members on a line of their own under the row, led by `  F   `.
pub fn grid_text(m: &Model, rows: &[GridRow]) -> Vec<String> {
    let multi = m.keys.len() > 1;
    let mut head = String::from("      ");
    for c in 0..ROW {
        head.push_str(&format!(" {c:02x}"));
    }
    let mut out = vec![head];
    for row in rows {
        for (l, lane) in row.lanes.iter().enumerate() {
            let mut line = if l == 0 {
                format!("+{:04x} ", row.base)
            } else {
                "      ".to_string()
            };
            for c in lane {
                line.push(if c.boundary {
                    '│'
                } else if c.band {
                    '▒'
                } else {
                    ' '
                });
                line.push(c.symbol);
                line.push(match (c.symbol, c.key) {
                    ('▒', _) => '▒',
                    (_, Some(k)) if multi => {
                        char::from_digit((k as u32 + 1) % 10, 10).unwrap_or('?')
                    }
                    _ => ' ',
                });
            }
            out.push(line);
        }
        if let Some(f) = &row.freebsd {
            out.push(format!("  F   {f}"));
        }
    }
    out
}

/// What byte `at` is in, and whether a split there is offered, or the first clause of why not.
pub fn cursor(m: &Model, at: u64) -> (String, Result<(), String>) {
    let field = field_at(m, at)
        .map(|i| {
            format!(
                "in {} ({})",
                m.fields[i]["name"].as_str().unwrap_or("?"),
                m.fields[i]["type"].as_str().unwrap_or("?")
            )
        })
        .unwrap_or_else(|| "in no field".into());
    let split = split_check(m, at).map(|_| ()).map_err(|why| {
        why.split(", and ")
            .next()
            .and_then(|w| w.split(", which").next())
            .unwrap_or("")
            .to_string()
    });
    (field, split)
}

/// A part's status: `◐` measured, `●` sourced, `✗` no source backs it.
pub(crate) fn part_status(field: &Value, part: &str, measured: bool) -> char {
    let backed = names::backed_parts("field", field).contains(part);
    match (backed, measured) {
        (true, true) => '◐',
        (true, false) => '●',
        (false, _) => '✗',
    }
}

/// One field beside its measurement (ps4-abi ABI-16): each part's status, and every contradiction `check`
/// finds in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldRow {
    pub index: usize,
    pub offset: u64,
    pub name: String,
    pub ty: String,
    /// `◐` measured, `●` sourced, `✗` unsourced.
    pub name_status: char,
    pub type_status: char,
    pub filler: bool,
    pub unsure: bool,
    /// The codes of the contradictions reported at it.
    pub faults: Vec<String>,
    /// What was measured under it.
    pub evidence: String,
    /// Its sources, as serve labels each ([`crate::cite::cite`], ps4-abi ABI-136.9); after them, for
    /// a field whose type is a set, those of the set's values that were read in another library's
    /// image, each behind the value's name (atl-107.96).
    pub cited: Vec<crate::cite::Cited>,
}

/// The fields of `m`, each beside its measurement.
pub fn field_rows(session: &Session, faults: &[Fault], m: &Model) -> Vec<FieldRow> {
    let bound = m.bound.clone().unwrap_or_default();
    m.fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let offset = f["offset"].as_u64().unwrap_or(0);
            let name = f["name"].as_str().unwrap_or("").to_string();
            let ty = f["type"].as_str().unwrap_or("").to_string();
            let mechanical = atlas_choices::names::is_mechanical_name(&name, offset);
            let here = format!("structures.{bound}.fields[{i}]");
            FieldRow {
                index: i,
                offset,
                name_status: part_status(f, "name", mechanical),
                type_status: part_status(f, "type", names::is_filler(&ty)),
                filler: names::is_filler(&ty),
                unsure: f["unsure"] == true,
                faults: faults
                    .iter()
                    .filter(|x| x.at.starts_with(&here))
                    .map(|x| x.code.to_string())
                    .collect(),
                cited: {
                    let trees = session.freebsd_trees();
                    let whole = session.original_measurement.as_ref();
                    let complete = whole.unwrap_or_else(|| session.measured());
                    let read = crate::reading::field::elsewhere(session.names(), &ty, complete);
                    let read = read.into_iter().map(|(name, source)| {
                        let mut cited = crate::cite::cite(source, trees);
                        cited.label = format!("{name}: {}", cited.label);
                        cited
                    });
                    let mut cited = crate::cite::cited(f, trees);
                    cited.extend(read);
                    cited
                },
                evidence: session.field_evidence(
                    &m.keys[0],
                    offset,
                    atlas_shared::types::type_size(
                        &ty,
                        &std::collections::BTreeMap::<String, u64>::new(),
                    ),
                ),
                name,
                ty,
            }
        })
        .collect()
}

/// The structure's name's status: `●` sourced, `✗` unsourced.
pub fn structure_status(entry: &Value) -> char {
    if names::backed_parts("structure", entry).contains("structure") {
        '●'
    } else {
        '✗'
    }
}
