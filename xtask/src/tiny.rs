//! `record-tiny`: atlas-fake's committed recording (crates/atlas-fake/recordings/tiny.json), made
//! from ps4-abi's serve fixtures copied under xtask/fixtures/serve. Those are serve's answers over
//! its synthetic repository, built from tiny.c: no code of Sony's, no text of FreeBSD's, no host
//! path, so they and what is made from them may be committed. `--check` fails on any difference.
//!
//! A command of atlas-api is one or more of serve's requests (a name, then its source); it is
//! recorded only where serve's fixtures hold every one of them, and its answer is the last one's,
//! or the first refusal.

use std::path::{Path, PathBuf};

use atlas_api::{
    CheckAsk, Choice, Cited, Edit, FormFor, FunctionId, FunctionPages, ManualPage, PageId, Part,
    Pick, Refusal, Reuse, Revision, Source, SourceForm, SourceLine, Versions,
};
use atlas_fake::{FunctionViews, Recording};
use serde_json::Value;

use crate::views;

const LIBRARY: &str = "libSceTiny";
/// The layout the fixtures record whole.
const LAYOUT: &str = "libSceTiny:pl1SObUN+Jg:arg0";

pub fn fixtures_dir() -> PathBuf {
    crate::tools::root().join("xtask/fixtures/serve")
}

pub fn recording_file() -> PathBuf {
    crate::tools::root().join("crates/atlas-fake/recordings/tiny.json")
}

pub fn run(args: &[String]) -> Result<(), String> {
    let check = match args {
        [] => false,
        [a] if a == "--check" => true,
        [a, mandoc] if a == "--mandoc" => {
            // The synthetic FreeBSD page's Markdown, made again by the pinned mandoc.
            let (_, v) = fixture(&fixtures_dir(), "freebsd")?;
            let mdoc = v[0]["source"]["Ok"].as_str().ok_or("freebsd: no source")?;
            let md = views::markdown_of(Path::new(mandoc), mdoc)?;
            let path = fixtures_dir().join("freebsd.md");
            std::fs::write(&path, md).map_err(|e| format!("{}: {e}", path.display()))?;
            println!("record-tiny: {}", path.display());
            false
        }
        other => {
            return Err(format!(
                "record-tiny takes --check, --mandoc <the pinned mandoc> or nothing, not {other:?}"
            ))
        }
    };
    let text = render(&fixtures_dir())?;
    let path = recording_file();
    if check {
        let was = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if was != text {
            return Err(format!(
                "{} differs from what the fixtures make: run `cargo xtask record-tiny`",
                path.display()
            ));
        }
        println!("record-tiny: {} is what the fixtures make", path.display());
        return Ok(());
    }
    std::fs::write(&path, &text).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("record-tiny: {}", path.display());
    Ok(())
}

/// The recording's text, as committed.
pub fn render(dir: &Path) -> Result<String, String> {
    let r = recording(dir)?;
    let mut text = serde_json::to_string_pretty(&r).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// A fixture: its status and its body.
fn fixture(dir: &Path, name: &str) -> Result<(u16, Value), String> {
    let path = dir.join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let status = v["status"]
        .as_u64()
        .ok_or_else(|| format!("{name}: no status"))? as u16;
    Ok((status, v["body"].clone()))
}

fn body(dir: &Path, name: &str) -> Result<Value, String> {
    match fixture(dir, name)? {
        (200, b) => Ok(b),
        (s, b) => Err(format!("{name}: {s} {b}")),
    }
}

/// A fixture's answer as a command's: its message, or its refusal.
fn answer(dir: &Path, name: &str, field: Option<&str>) -> Result<Result<String, Refusal>, String> {
    let (status, b) = fixture(dir, name)?;
    let why = b["refused"].as_str().unwrap_or_default().to_string();
    Ok(match status {
        200 => Ok(match &b {
            Value::String(s) => s.clone(),
            v => v["message"].as_str().unwrap_or("done").to_string(),
        }),
        404 => Err(Refusal::NotFound { why }),
        _ => Err(Refusal::Refused {
            field: field.map(String::from),
            why,
        }),
    })
}

/// Several requests of one command: the first refusal, else the last answer.
fn answers(dir: &Path, names: &[&str]) -> Result<Result<String, Refusal>, String> {
    let mut last = Ok(String::new());
    for n in names {
        last = answer(dir, n, None)?;
        if last.is_err() {
            break;
        }
    }
    Ok(last)
}

/// A fixture's request: its path and its body.
fn request(dir: &Path, name: &str) -> Result<(String, Value), String> {
    let path = dir.join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let p = v["request"]["path"]
        .as_str()
        .ok_or_else(|| format!("{name}: no path"))?
        .to_string();
    Ok((p, v["request"]["body"].clone()))
}

/// The text a fixture's request typed.
fn typed(dir: &Path, name: &str) -> Result<String, String> {
    let path = dir.join(format!("{name}.json"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    v["request"]["body"]["text"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| format!("{name}: no text typed"))
}

fn source_line(pick: Source) -> SourceLine {
    SourceLine {
        label: pick.words(),
        pick,
    }
}

fn line(dir: &Path, name: &str) -> Result<SourceLine, String> {
    let label = typed(dir, name)?;
    Ok(SourceLine {
        pick: views::source_of_words(&label)?,
        label,
    })
}

/// `%xx` read back as its byte.
fn unpct(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3)) {
            (b'%', Some(h)) => match u8::from_str_radix(&String::from_utf8_lossy(h), 16) {
                Ok(x) => {
                    out.push(x);
                    i += 3;
                    continue;
                }
                Err(_) => out.push(b'%'),
            },
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A check's request as its part and its pick.
fn query_pick(path: &str) -> (String, Pick) {
    let mut part = String::new();
    let mut pick = Pick::new();
    let query = path.split_once('?').map_or("", |(_, q)| q);
    for kv in query.split('&') {
        let Some((k, v)) = kv.split_once('=') else {
            continue;
        };
        match k {
            "part" => part = unpct(v),
            "also" | "target" => {}
            _ => {
                pick.insert(unpct(k), unpct(v));
            }
        }
    }
    (part, pick)
}

/// The form of a subject serve's fixtures hold no form of (an API structure's, a range's): the
/// line its steps offer, reused as it is, and no other kind. Nothing more is claimed of it.
fn offered_form(of: FormFor, sources: &[SourceLine]) -> SourceForm {
    SourceForm {
        title: of.words(),
        text: None,
        reuse: sources
            .iter()
            .map(|l| {
                let pick = l.pick.pick();
                Reuse {
                    cited: Cited {
                        kind: pick.get("kind").cloned().unwrap_or_default(),
                        label: l.label.clone(),
                        text: l.label.clone(),
                    },
                    backs: vec![],
                    pick,
                }
            })
            .collect(),
        kinds: vec![],
        backs: vec![],
        of,
    }
}

/// ATL-2.9: the source form of every subject the recording names with a source. A constant
/// set's value and binding are serve's forms and the checks its fixtures ask; a subject they hold
/// no form of offers the line its steps offer.
fn source_forms(dir: &Path, r: &Recording) -> Result<FunctionViews, String> {
    use crate::function_views::{checked_of, form_of};
    let mut v = FunctionViews::default();
    for of in atlas_fake::source_subjects(r) {
        let form = match &of {
            FormFor::ConstantValue { .. } => form_of(&of, &body(dir, "constant-source-form")?),
            FormFor::Binding { .. } => form_of(&of, &body(dir, "constant-source-form-binding")?),
            FormFor::Structure { layout } | FormFor::Field { layout, .. } => {
                let sources = r
                    .layout_steps
                    .iter()
                    .find(|(k, _)| k == layout)
                    .map(|(_, l)| l.sources.clone())
                    .unwrap_or_default();
                offered_form(of.clone(), &sources)
            }
            FormFor::Global { at, .. } | FormFor::GlobalField { at, .. } => {
                let sources = r
                    .range_steps
                    .iter()
                    .find(|((_, start, _), _)| start == at)
                    .map(|(_, l)| l.sources.clone())
                    .unwrap_or_default();
                offered_form(of.clone(), &sources)
            }
            other => return Err(format!("the fixtures hold no form of {}", other.words())),
        };
        v.source_forms.push((of, Ok(form)));
    }
    for name in ["constant-source-check", "constant-source-check-refused"] {
        let (path, _) = request(dir, name)?;
        let (status, b) = fixture(dir, name)?;
        let (part, pick) = query_pick(&path);
        let set = path
            .split('/')
            .nth(5)
            .ok_or_else(|| format!("{name}: no set in the path"))?
            .to_string();
        let (library, set) = (LIBRARY.to_string(), set);
        let of = match part.as_str() {
            "binding" => FormFor::Binding { library, set },
            _ => FormFor::ConstantValue { library, set },
        };
        let checked = checked_of(status, &b).ok_or_else(|| format!("{name}: {status}"))?;
        v.checks.push((
            CheckAsk {
                of,
                pick,
                also: vec![],
            },
            checked,
        ));
    }
    Ok(v)
}

fn recording(dir: &Path) -> Result<Recording, String> {
    let functions: Vec<(FunctionId, String)> = body(dir, "functions")?["rows"]
        .as_array()
        .ok_or("functions: no rows")?
        .iter()
        .filter_map(|r| {
            let nid = r["nid"].as_str()?;
            Some((
                FunctionId {
                    library: LIBRARY.into(),
                    function: nid.into(),
                },
                r["name"].as_str().unwrap_or(nid).to_string(),
            ))
        })
        .collect();
    let v = body(dir, "versions")?;
    let versions = Versions {
        library: LIBRARY.into(),
        bar: v["bar"].as_str().unwrap_or_default().into(),
        platforms: v["platforms"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str())
                    .map(|p| Choice {
                        id: p.into(),
                        text: p.to_uppercase(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        firmwares: v["firmwares"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|f| {
                        Some(Choice {
                            id: f["firmware"].as_str()?.into(),
                            text: f["text"].as_str()?.into(),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default(),
        arms: vec![],
    };

    // ATL-2.5: the layouts, the one recorded whole, and the module state.
    let layouts = views::layouts(&body(dir, "layouts")?)?;
    let name = layouts
        .rows
        .iter()
        .find(|r| r.key == LAYOUT)
        .and_then(|r| r.name.clone());
    let (layout, findings) = views::layout(LAYOUT, name, &body(dir, "layout")?)?;
    let layout_steps = views::step_list(
        &body(dir, "layout-steps")?,
        &findings,
        vec![line(dir, "layout-source")?],
    )?;
    let proposals = views::proposals(
        &body(dir, "layout-names")?,
        Some(&body(dir, "layout-types")?),
    )?;
    let ranges = views::ranges(&body(dir, "module-state")?)?;
    let range = ranges.first().ok_or("module-state: no range")?;
    let range_steps = views::step_list(
        &body(dir, "range-steps")?,
        &[],
        vec![line(dir, "annotate-global-scalar-source")?],
    )?;

    // An edit of module state selects the image by any export of the library (the fixtures'
    // by daSK3+x2RDQ): recorded by the first, as a front end sends it.
    let image = functions.first().ok_or("functions: none")?.0.clone();
    let reading = |at: &str| Source::Reading {
        image: format!("{LIBRARY}.sprx"),
        at: at.into(),
    };
    let proposed = &proposals.names[0];
    let taken_type = &proposals.types[0];
    let commands = vec![
        (
            Edit::Field {
                layout: LAYOUT.into(),
                index: 1,
                part: Part::Name,
                text: typed(dir, "layout-field")?,
                source: views::source_of_words(&typed(dir, "layout-source")?)?,
            },
            answers(dir, &["layout-field", "layout-source"])?,
        ),
        (
            Edit::Field {
                layout: LAYOUT.into(),
                index: 1,
                part: Part::Name,
                text: proposed.name.clone(),
                source: proposed.source.clone(),
            },
            answer(dir, "take-name", None)?,
        ),
        (
            Edit::Field {
                layout: LAYOUT.into(),
                index: 1,
                part: Part::Type,
                text: taken_type.ty.clone(),
                source: Source::Measurement {
                    fact: taken_type.why.clone(),
                },
            },
            answer(dir, "take-type", None)?,
        ),
        (
            Edit::Split {
                layout: LAYOUT.into(),
                at: 16,
            },
            answer(dir, "layout-split", None)?,
        ),
        (
            Edit::Split {
                layout: LAYOUT.into(),
                at: 4,
            },
            answer(dir, "split-refused", Some("at"))?,
        ),
        (
            Edit::Merge {
                layout: LAYOUT.into(),
                index: 0,
            },
            answer(dir, "merge", None)?,
        ),
        (
            Edit::Global {
                function: image.clone(),
                at: 0x10030,
                size: 16,
                name: typed(dir, "annotate-global")?,
                source: reading("0x8a4"),
            },
            answers(dir, &["annotate-global", "annotate-global-source"])?,
        ),
        (
            Edit::GlobalScalar {
                function: image.clone(),
                at: range.start,
                size: 4,
                part: Part::Name,
                text: typed(dir, "annotate-global-scalar")?,
                source: reading("0x704"),
            },
            answers(
                dir,
                &["annotate-global-scalar", "annotate-global-scalar-source"],
            )?,
        ),
        (
            Edit::GlobalField {
                function: image.clone(),
                at: 0x10030,
                offset: 0,
                size: 4,
                part: Part::Name,
                text: typed(dir, "annotate-global-field")?,
                source: reading("0x8a4"),
            },
            answers(
                dir,
                &["annotate-global-field", "annotate-global-field-source"],
            )?,
        ),
        (
            Edit::GlobalField {
                function: image,
                at: 0x10030,
                offset: 6,
                size: 2,
                part: Part::Name,
                text: typed(dir, "annotate-global-field-refused")?,
                source: reading("0x8a4"),
            },
            answer(dir, "annotate-global-field-refused", None)?,
        ),
        (Edit::Save { confirmed: vec![] }, answer(dir, "save", None)?),
        (Edit::Discard, answer(dir, "discard", None)?),
    ];

    // ATL-2.6: the constants, the set recorded whole, its family and headers, the argument
    // values of the function its binding names, and every edit of a set.
    let nid_of = |name: &str| {
        functions
            .iter()
            .find(|(_, n)| n == name)
            .map(|(f, _)| f.clone())
    };
    let constants = views::constants::list(&body(dir, "constants-bound")?)?;
    let set_sources = vec![
        source_line(views::constants::source(
            &request(dir, "constant-value")?.1["source"],
        )?),
        source_line(views::constants::source(
            &request(dir, "constant-bind")?.1["source"],
        )?),
    ];
    let set = views::constants::set(LIBRARY, &body(dir, "constant-set")?, &nid_of, set_sources)?;
    let (steps_path, _) = request(dir, "steps-values")?;
    let valued = FunctionId {
        library: LIBRARY.into(),
        function: steps_path
            .split('/')
            .nth(5)
            .ok_or("steps-values: no function in the path")?
            .into(),
    };
    let arg_values = views::constants::arg_values(&valued, &body(dir, "steps-values")?)?;
    // Its steps too: an argument's values row is drawn in that argument's step.
    let valued_steps = crate::spike::steps(&valued, &body(dir, "steps-values")?)?;
    let yielded = views::constants::yields(&body(dir, "constant-family")?)?;
    let argument = (valued.clone(), 0);
    let proposed = views::constants::headers(&body(dir, "constant-headers")?)?;
    let mut commands = commands;
    for name in [
        "constant-new",
        "constant-kind",
        "constant-from",
        "constant-from-refused",
        "constant-value",
        "constant-remove-value",
        "constant-bind",
        "constant-bind-param",
        "constant-unbind",
        "constant-remove",
    ] {
        let (path, b) = request(dir, name)?;
        let set = path
            .rsplit('/')
            .next()
            .ok_or("no set in the path")?
            .to_string();
        let library = LIBRARY.to_string();
        let edit = match b["edit"].as_str().ok_or("no edit")? {
            "new" => Edit::ConstantNew {
                library,
                set,
                kind: views::constants::kind(b["kind"].as_str().unwrap_or("enum"))?,
            },
            "kind" => Edit::ConstantKind {
                library,
                set,
                kind: views::constants::kind(b["kind"].as_str().unwrap_or_default())?,
            },
            "from" => Edit::ConstantFrom {
                library,
                set,
                from: views::constants::family(&b),
            },
            "value" => Edit::ConstantValue {
                library,
                set,
                value: b["value"].as_i64().ok_or("a value with no value")?,
                name: b["name"].as_str().unwrap_or_default().into(),
                source: views::constants::source(&b["source"])?,
            },
            "remove-value" => Edit::ConstantRemoveValue {
                library,
                set,
                value: b["value"].as_i64().ok_or("no value")?,
            },
            "bind" => Edit::ConstantBind {
                library,
                set,
                target: views::constants::target(&b, &nid_of)?,
                source: views::constants::source(&b["source"])?,
            },
            "unbind" => Edit::ConstantUnbind {
                library,
                set,
                target: views::constants::target(&b, &nid_of)?,
            },
            "remove" => Edit::ConstantRemove { library, set },
            other => return Err(format!("{name}: an edit of a set atlas-api lacks: {other}")),
        };
        let field = matches!(edit, Edit::ConstantFrom { .. }).then_some("prefix");
        commands.push((edit, answer(dir, name, field)?));
    }

    // ATL-2.7: the project, its store, and the FreeBSD page matched for the function it is
    // written for, as the pinned mandoc renders it to Markdown (freebsd.md, `--mandoc`).
    let store = views::project::store(&body(dir, "store")?)?;
    let project = views::project::project(
        "tiny",
        &body(dir, "choices")?,
        &body(dir, "index")?,
        store.clone(),
    )?;
    let (freebsd_path, _) = request(dir, "freebsd")?;
    let paged = FunctionId {
        library: LIBRARY.into(),
        function: freebsd_path
            .split('/')
            .nth(5)
            .ok_or("freebsd: no function in the path")?
            .into(),
    };
    let fb = &body(dir, "freebsd")?[0];
    let file = fb["page"].as_str().ok_or("freebsd: no page")?.to_string();
    let (name, section) = file
        .rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .ok_or("freebsd: a page of no section")?;
    let page = PageId {
        name: name.into(),
        section: section.into(),
    };
    let md_path = dir.join("freebsd.md");
    let markdown =
        std::fs::read_to_string(&md_path).map_err(|e| format!("{}: {e}", md_path.display()))?;
    let tree = fb["trees"][0].as_str().unwrap_or_default();
    let pages = vec![ManualPage {
        page: page.clone(),
        from: format!("{tree} {file}, mandoc 1.14.6 -T markdown"),
        markdown,
    }];
    let function_pages = vec![FunctionPages {
        function: paged,
        manual: None,
        freebsd: Some(page),
    }];

    // ATL-2.9: SEE ALSO and ready, of the function the fixtures' parameters are read of.
    let (params_path, _) = request(dir, "parameters")?;
    let head = &body(dir, "parameters")?["head"];
    let judged = FunctionId {
        library: LIBRARY.into(),
        function: params_path
            .split('/')
            .nth(5)
            .ok_or("parameters: no function in the path")?
            .into(),
    };
    commands.push((
        Edit::SeeAlso {
            function: judged.clone(),
            page: typed(dir, "commit-see-also")?,
            listed: true,
        },
        answer(dir, "commit-see-also", Some("page"))?,
    ));
    commands.push((
        Edit::Ready {
            function: judged,
            ready: !head["ready"].as_bool().unwrap_or(false),
        },
        answer(dir, "ready", None)?,
    ));

    let mut r = Recording {
        recorded_from: "ps4-abi's serve fixtures (abi-serve/fixtures at ps4-abi f6c51e4): its \
                        synthetic repository, built from tiny.c"
            .into(),
        revision: Some(Revision(1)),
        functions,
        versions: vec![versions],
        commands,
        layouts: vec![layouts],
        layout: vec![layout],
        layout_steps: vec![(LAYOUT.into(), layout_steps)],
        proposals: vec![((LAYOUT.into(), Some(1)), proposals)],
        module_state: vec![(LIBRARY.into(), ranges.clone())],
        range_steps: vec![((LIBRARY.into(), range.start, range.end), range_steps)],
        constants: vec![constants],
        constant_sets: vec![set],
        families: vec![(
            (
                LIBRARY.into(),
                yielded.family.clone(),
                Some(argument.clone()),
            ),
            yielded,
        )],
        headers: vec![((LIBRARY.into(), "11".into(), argument), proposed)],
        arg_values,
        steps: vec![valued_steps],
        project: Some(project),
        stores: vec![store],
        function_pages,
        pages,
        ..Recording::default()
    };
    r.function_views = source_forms(dir, &r)?;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_committed_recording_is_what_the_fixtures_make() {
        let made = render(&fixtures_dir()).expect("the fixtures translate");
        let committed = std::fs::read_to_string(recording_file()).expect("tiny.json");
        assert!(made == committed, "run `cargo xtask record-tiny`");
        // Control: a fixture changed makes another recording.
        let dir = std::env::temp_dir().join(format!("orbatlas-tiny-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        for e in std::fs::read_dir(fixtures_dir()).expect("fixtures") {
            let e = e.expect("entry");
            std::fs::copy(e.path(), dir.join(e.file_name())).expect("copy");
        }
        let merge = dir.join("merge.json");
        let text = std::fs::read_to_string(&merge).expect("merge.json");
        std::fs::write(
            &merge,
            text.replace("merged into filler", "merged into nothing"),
        )
        .expect("write");
        let perturbed = render(&dir).expect("still translates");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            perturbed != committed,
            "a changed fixture made the same recording"
        );
    }
}
