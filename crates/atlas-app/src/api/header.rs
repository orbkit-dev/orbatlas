//! ATL-55.10 (board `Header`): the declarations of a library's own header, each by the
//! generator's own lines of it. A function's are the block the header carries for it
//! ([`crate::preview::Preview::header_block`], the code that writes the header), found in the
//! file; a structure's run from the link to its evidence the generator writes above it to the
//! blank line after its asserts. What each says of its entry is the session's: a function whose
//! header line declares less than its entry (the argument list left out), whether its entry is
//! marked ready, and a structure's fields, those of them filler, and its size.

use atlas_api::{DeclarationKind, FunctionId, HeaderDeclaration};

use crate::workbench::Workbench;

/// The name the generator gives a region no access gave a type (`unmeasured8`): its filler.
const FILLER: &str = "unmeasured";

/// Where `block` starts among `lines`, as a run of whole lines.
fn find(lines: &[&str], block: &[String]) -> Option<usize> {
    if block.is_empty() || block.len() > lines.len() {
        return None;
    }
    (0..=lines.len() - block.len())
        .find(|&i| block.iter().zip(&lines[i..]).all(|(b, l)| b.as_str() == *l))
}

/// A structure's span: from the line `head` to the blank line after it, or the file's end.
fn span_from(lines: &[&str], head: &str) -> Option<(usize, usize)> {
    let first = lines.iter().position(|l| l.trim_end() == head)?;
    let end = lines[first..]
        .iter()
        .position(|l| l.trim().is_empty())
        .map_or(lines.len(), |n| first + n);
    Some((first, end))
}

/// A structure's fields and filler, as its definition says, and its size, as its assert in the
/// file says (the generator writes every structure's asserts after them all).
fn shape(lines: &[&str], name: &str) -> (u32, u32, Option<u64>) {
    let open = format!("struct {name} {{");
    let mut inside = false;
    let (mut fields, mut filler) = (0, 0);
    let mut size = None;
    let sizeof = format!("_Static_assert(sizeof({name}) == ");
    for l in lines {
        let t = l.trim();
        if t == open {
            inside = true;
            continue;
        }
        if inside && t.starts_with("};") {
            inside = false;
            continue;
        }
        let declarator = t.split("/*").next().unwrap_or(t).trim_end();
        if inside && declarator.ends_with(';') {
            fields += 1;
            if declarator
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|w| w.starts_with(FILLER))
            {
                filler += 1;
            }
        }
        if let Some(rest) = t.strip_prefix(&sizeof) {
            size = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse().ok());
        }
    }
    (fields, filler, size)
}

/// Where each function `declared` (its name and its NID) stands in `library`'s own header `text`:
/// from the link to its evidence the generator writes above a measured function's block to the
/// blank line after it; a function it writes no link for, by the block the header carries for it
/// (`block`, the generator's own code), found whole. Read once over the file, however many
/// functions it declares.
pub fn function_spans(
    target: atlas_generate::platform::Target,
    library: &str,
    text: &str,
    declared: Vec<(String, String)>,
    mut block: impl FnMut(&str) -> Result<Vec<String>, String>,
) -> Vec<(String, String, usize, usize)> {
    let lines: Vec<&str> = text.lines().collect();
    let links: std::collections::HashMap<&str, usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("/* evidence: "))
        .map(|(k, l)| (*l, k))
        .collect();
    let mut out = Vec::new();
    for (name, nid) in declared {
        let link = format!(
            "/* evidence: {} */",
            atlas_generate::reader::evidence_url(target, library, &name)
        );
        let span = match links.get(link.as_str()) {
            Some(&first) => span_from(&lines[first..], &link).map(|(a, b)| (first + a, first + b)),
            None => block(&nid)
                .ok()
                .and_then(|b| find(&lines, &b).map(|first| (first, first + b.len()))),
        };
        if let Some((first, end)) = span {
            out.push((name, nid, first, end));
        }
    }
    out
}

/// Every declaration of `library`'s own header `text`: each function at its span
/// ([`function_spans`]), and each structure of the session's names, in the file's order.
pub fn declarations(
    library: &str,
    text: &str,
    spans: Vec<(String, String, usize, usize)>,
    wb: &Workbench,
) -> Vec<HeaderDeclaration> {
    let target = atlas_generate::platform::Target::of(wb.session.measured());
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (name, nid, first, end) in spans {
        let says_less = wb
            .session
            .carried(&nid)
            .ok()
            .filter(|_| wb.session.libc_declaration(&nid).is_none())
            .is_some_and(|c| super::function::in_header(&c).differs.is_some());
        // Read from its entry, not the library's progress, which the header has no need to build.
        let ready = wb
            .session
            .function_entry_of(&nid)
            .is_some_and(|e| e.rest.get("ready") == Some(&serde_json::Value::Bool(true)));
        out.push(HeaderDeclaration {
            kind: DeclarationKind::Function,
            name,
            function: Some(FunctionId {
                library: library.to_string(),
                function: nid,
            }),
            layout: None,
            first,
            end,
            says_less,
            ready,
            fields: 0,
            filler: 0,
            size: None,
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    let rows = wb.session.structures();
    for row in &rows {
        let Some(name) = row.name.clone() else {
            continue;
        };
        if !seen.insert(name.clone()) {
            continue;
        }
        let head = format!(
            "/* evidence: {} */",
            atlas_generate::type_pages::evidence_url(target, &name)
        );
        let Some((first, end)) = span_from(&lines, &head) else {
            continue;
        };
        let layout = rows
            .iter()
            .find(|r| r.name.as_deref() == Some(name.as_str()) && !r.key.is_empty())
            .map(|r| r.key.clone());
        let ready = layout
            .as_deref()
            .and_then(|k| wb.session.structure_entry_of(k))
            .is_some_and(|e| e.rest.get("ready") == Some(&serde_json::Value::Bool(true)));
        let (fields, filler, _) = shape(&lines[first..end], &name);
        let (_, _, size) = shape(&lines, &name);
        out.push(HeaderDeclaration {
            kind: DeclarationKind::Structure,
            name,
            function: None,
            layout,
            first,
            end,
            says_less: false,
            ready,
            fields,
            filler,
            size,
        });
    }
    out.sort_by_key(|d| d.first);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block is found where its lines stand whole, and nowhere else; the control: a block one
    /// of whose lines differs is not found.
    #[test]
    fn a_block_is_found_by_its_whole_lines() {
        let lines = ["a", "b", "c", "b", "d"];
        let block = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(find(&lines, &block(&["b", "d"])), Some(3));
        assert_eq!(find(&lines, &block(&["a"])), Some(0));
        assert_eq!(find(&lines, &block(&["b", "x"])), None);
        assert_eq!(find(&lines, &[]), None);
    }

    /// A structure's fields, its filler and its size, read from its definition and its assert;
    /// the control: a structure with no filler counts none.
    #[test]
    fn a_structure_s_shape_is_its_fields_filler_and_size() {
        let text = [
            "/* evidence: x */",
            "struct TinyObject {",
            "\tuint8_t unmeasured0[4];  /* +0x00 */",
            "\tint32_t mode;  /* +0x04 */",
            "\tuint8_t unmeasured8[16];  /* +0x08 */",
            "};",
            "typedef struct TinyObject TinyObject;",
            "_Static_assert(sizeof(TinyObject) == 24,",
            "               \"TinyObject is 24 bytes.\");",
            "",
            "after",
        ];
        assert_eq!(span_from(&text, "/* evidence: x */"), Some((0, 9)));
        assert_eq!(shape(&text[..7], "TinyObject"), (3, 2, None));
        assert_eq!(shape(&text, "TinyObject"), (3, 2, Some(24)));
        let plain = ["struct S {", "\tint32_t mode;", "};"];
        assert_eq!(shape(&plain, "S"), (1, 0, None));
    }
}
