//! The spike's recording (ATL-1) and where it starts from: the functions it records whole, and the
//! judgements on them it is recorded over (`cargo xtask record-spike`). A test that holds atlas-app
//! over the reference to the recording starts the project from the same judgements, by this one
//! path, so the recording and the application are asked of the same data.

use atlas_api::{Atlas, Command, Edit, FunctionId, Source};

pub const LIBRARY: &str = "libSceRandom";
pub const NID: &str = "PI7jIZj4pcE";

/// Every function recorded whole (its C, menus, cards, forms, steps and views), the first the
/// spike's: sceKernelRename is the function view's (ATL-2.3), for its arity choice and the
/// FreeBSD page it carries; sceKernelGetCompiledSdkVersion, which the spike's function calls and
/// which reads a global, and libSceLibcInternal's memcpy, which nothing measures (ATL-2.4).
pub const FUNCTIONS: &[(&str, &str)] = &[
    (LIBRARY, NID),
    ("libkernel", "52NcYU9+lEo"),
    ("libkernel", "WB66evu8bsU"),
    ("libSceLibcInternal", "Q3VBxCXhUHs"),
];

fn f(library: &str, nid: &str) -> FunctionId {
    FunctionId {
        library: library.into(),
        function: nid.into(),
    }
}

/// The judgements on the functions recorded whole, as the spike's tests start from them whatever
/// the owner has judged since (decision-22: no test follows the owner's naming): the spike's
/// function ready, the others not; no section of a FreeBSD page carried and no page under SEE
/// ALSO. Made as a person makes them, by `a`'s commands, and saved before anything is recorded; a
/// judgement `a` refuses is the error.
pub fn start(a: &mut dyn Atlas) -> Result<(), String> {
    let mut edits = Vec::new();
    let mut last = Vec::new();
    for (k, (l, n)) in FUNCTIONS.iter().enumerate() {
        let function = f(l, n);
        let wanted = k == 0;
        let at = a.revision();
        // A library nothing measures has no steps and takes no judgement (ATL-2.4): nothing of
        // it to put.
        let Ok(steps) = a.steps(at, &function) else {
            continue;
        };
        let mut ready = false;
        let mut listed = Vec::new();
        let mut arity = None;
        let params = steps.steps.iter().filter(|s| s.kind == "param").count() as u32;
        for (step, s) in steps.steps.iter().enumerate() {
            let open_arity = s.kind == "arity" && wanted && s.state != atlas_api::StepState::Done;
            if !open_arity && !matches!(s.kind.as_str(), "see_also" | "ready") {
                continue;
            }
            let at_step = atlas_api::StepAt {
                function: function.clone(),
                step,
            };
            let fill = a
                .fill_in(at, &at_step)
                .map_err(|r| format!("{l} {n}'s {} step: {r}", s.kind))?;
            match s.kind.as_str() {
                "ready" => ready = fill.ready.unwrap_or(false),
                "see_also" => listed.extend(fill.see_also.map(|c| c.listed).unwrap_or_default()),
                _ => arity = fill.arity.map(|c| c.values),
            }
        }
        // The function judged ready settles its count first where the measurement leaves it
        // open: the arguments its entry names, chosen within the bounds and read at its entry.
        if let Some(values) = arity {
            if !values.contains(&params) {
                return Err(format!(
                    "{l} {n}: its {params} arguments are not within the measured bounds {values:?}"
                ));
            }
            let entry = a
                .function_c(at, &function)
                .map_err(|r| format!("{l} {n}'s C: {r}"))?
                .address;
            last.push(Edit::Arity {
                function: function.clone(),
                arity: params,
                source: Source::Reading {
                    corpus: None,
                    image: format!("{l}.sprx"),
                    at: format!("{entry:#x}"),
                },
                also: vec![],
            });
        }
        // Not ready first, so nothing of it is taken back from a ready entry; ready last, over
        // the rest.
        let judged = Edit::Ready {
            function: function.clone(),
            ready: wanted,
        };
        if ready && !wanted {
            edits.push(judged.clone());
        }
        if let Ok(carry) = a.carry(at, &function) {
            for s in carry.sections.iter().filter(|s| s.carried) {
                edits.push(Edit::Carry {
                    function: function.clone(),
                    section: s.section,
                    carried: false,
                    chosen: None,
                });
            }
        }
        for page in listed {
            edits.push(Edit::SeeAlso {
                function: function.clone(),
                page,
                listed: false,
            });
        }
        if wanted && !ready {
            last.push(judged);
        }
    }
    edits.extend(last);
    edits.push(Edit::Save { confirmed: vec![] });
    for edit in edits {
        let against = a.revision();
        a.command(Command {
            against,
            edit: edit.clone(),
        })
        .map_err(|r| format!("the spike's starting judgement {edit:?} was refused: {r}"))?;
    }
    Ok(())
}
