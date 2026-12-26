//! Navigation parity against the baseline resolver, over synthetic modules only.
use super::*;
use crate::{api::App, launch::Inputs, settings::Settings, tiny};
use atlas_api::{Action, Atlas, CallAt, FunctionId, Subject, TokenAt, View};
use std::path::Path;

// Frozen verbatim from main (219e691b758b37e1be75381e3e4ea58b0afe70ac), renamed only.
// This oracle is independent of jump_destination, including its binary validation.
impl Workbench {
    fn main_place_of(
        &self,
        shown: &Shown,
        jump: &atlas_decomp::listing::Jump,
    ) -> Result<Followed, String> {
        use atlas_decomp::listing::Jump;
        let shown_unmeasured = match shown {
            Shown::Unmeasured(u) => Some(u),
            _ => None,
        };
        let here = shown_unmeasured
            .map_or_else(|| self.session.library().to_string(), |u| u.library.clone());
        match jump {
            Jump::Local(to) => Err(format!("{to:#x} is a branch, not a function")),
            Jump::Address(to) => Err(format!(
                "{to:#x} is no export and no function start .eh_frame lists: nowhere to go"
            )),
            Jump::Function {
                address, callers, ..
            } => {
                // A label is a person's name for the current library's image, and no other's.
                let label = self
                    .session
                    .labels_of(shown.measured(&self.session)?)
                    .get(address)
                    .cloned();
                let shown = label.map_or_else(
                    || format!("fn_{address:x}"),
                    |l| format!("{l} (fn_{address:x})"),
                );
                Ok(Followed::Place {
                    library: here.clone(),
                    function: format!("fn_{address:x}"),
                    message: format!(
                        "{here}: {shown}, not exported, {callers} site(s) of the image call it"
                    ),
                })
            }
            Jump::Export { nids, .. } if shown_unmeasured.is_some() => {
                let nid = nids.first().ok_or("an export with no NID")?;
                self.unmeasured_place(shown, &here, nid)
                    .map(Self::unmeasured_followed)
            }
            Jump::Export { nids, .. } => {
                let measured = &shown.measured(&self.session)?["functions"];
                let nid = nids
                    .iter()
                    .find(|n| {
                        matches!(shown, Shown::InImage { explicit: true, .. })
                            || measured.get(n.as_str()).is_some()
                    })
                    .ok_or_else(|| format!("{here} measures none of {}", nids.join(", ")))?;
                let name = self.export_name(nid);
                Ok(Followed::Place {
                    library: here.clone(),
                    function: nid.clone(),
                    message: format!("{here}: {name}"),
                })
            }
            Jump::Import { nid, library } => {
                let library = library
                    .clone()
                    .ok_or_else(|| format!("the import {nid} names no library"))?;
                let Some((measured, names)) = self.session.library_parts(&library) else {
                    // ps4-abi ABI-136.22: its code is read from the store's image, read-only.
                    return self
                        .unmeasured_place(shown, &library, nid)
                        .map(Self::unmeasured_followed);
                };
                if measured["functions"].get(nid.as_str()).is_none() {
                    return Err(format!("{library} measures no function {nid}"));
                }
                let name = Names::functions_of(&names)
                    .into_iter()
                    .find(|e| e.nid() == *nid)
                    .map_or_else(|| nid.clone(), |e| e.function);
                Ok(Followed::Place {
                    message: format!("{library}: {name}"),
                    library,
                    function: nid.clone(),
                })
            }
        }
    }
}

fn inputs(root: &Path) -> Inputs {
    let mut inputs = Inputs::new(root, root.join("store"), Settings::located().unwrap());
    inputs.pinned_pages = false;
    inputs
}

fn fixture(root: &Path, alias: bool, object_is_function: bool) {
    fixture_made(root, alias, object_is_function, |raw| raw)
}

/// [`fixture`] over its two modules of libSceTiny as `made` makes them.
fn fixture_made(
    root: &Path,
    alias: bool,
    object_is_function: bool,
    made: impl Fn(Vec<u8>) -> Vec<u8>,
) {
    // A real alias in the binary's export table; no fixture patch to a decoded Jump.
    let header = root.join("navigation.h");
    let object = if object_is_function {
        ".text\n.globl gTinyExternal\n.type gTinyExternal,@function\ngTinyExternal: ret\n.size gTinyExternal,.-gTinyExternal\n"
    } else {
        ".data\n.globl gTinyExternal\n.type gTinyExternal,@object\ngTinyExternal: .long 7\n.size gTinyExternal,4\n"
    };
    let assembly = format!(
        "{object}.text\n.globl syntheticAlias\n.set syntheticAlias,sceTinySdkGatedCallee\n"
    );
    std::fs::write(
        &header,
        format!(
            "__asm__({assembly:?});\nstatic volatile int syntheticState = 19;\n\
         __attribute__((noinline)) int syntheticInternal(void) {{ return syntheticState; }}\n\
         int syntheticCallsInternal(void) {{ return syntheticInternal() + 2; }}\n"
        ),
    )
    .unwrap();
    let flags = [
        "-fasynchronous-unwind-tables",
        "-Wl,--eh-frame-hdr",
        "-include",
        header.to_str().unwrap(),
    ];
    let mut exports = vec![
        "fnNoArgs",
        "syntheticCallsInternal",
        "sceTinySdkViaCallee",
        "sceTinySdkGatedCallee",
        "sceTinyPassesSecond",
        "sceTinyLogs",
        "gTinyExternal",
    ];
    if alias {
        exports.push("syntheticAlias");
    }
    let mut base_flags = flags.to_vec();
    base_flags.extend(["-DTINY_VERSIONS", "-DTINY_VERSIONS_NEWER"]);
    let base =
        atlas_testkit::sce::build_copy_as(&root.join("base"), &base_flags, &exports, tiny::TINY)
            .unwrap();
    exports.extend(["fnBumps", "sceTinyTakesPath"]);
    let alternate =
        atlas_testkit::sce::build_copy_as(&root.join("alternate"), &flags, &exports, tiny::TINY)
            .unwrap();
    for module in [&base, &alternate] {
        std::fs::write(module, made(std::fs::read(module).unwrap())).unwrap();
    }
    tiny::image_reads(root, &base, &alternate, &Settings::located().unwrap()).unwrap();
    let caller = atlas_testkit::sce::build_caller(&root.join("caller")).unwrap();
    tiny::image_import_caller(root, &caller, &Settings::located().unwrap()).unwrap();
}

struct Row {
    kind: &'static str,
    caller: FunctionId,
    target: Option<FunctionId>,
    jump: JumpKind,
    c_calls: bool,
}

enum JumpKind {
    Export,
    Internal,
    Import(&'static str),
    Unresolved,
}

impl Row {
    fn matches(&self, jump: &atlas_decomp::listing::Jump) -> bool {
        use atlas_decomp::listing::Jump;
        match (&self.jump, jump) {
            (JumpKind::Export, Jump::Export { .. }) => true,
            (JumpKind::Internal, Jump::Function { .. }) => true,
            (JumpKind::Import(name), Jump::Import { nid, .. }) => *nid == atlas_shared::nid(name),
            (JumpKind::Unresolved, Jump::Import { library: None, .. }) => true,
            _ => false,
        }
    }
}

fn check_row(root: &Path, row: &Row, available: bool) {
    let mut wb = crate::launch::open_library(&row.caller.library, &inputs(root)).unwrap();
    let shown = wb.shown_function(&row.caller).unwrap();
    let app = App::opened(inputs(root), None, None, "navigation table").unwrap();
    let at = app.revision();
    let pseudo = wb.decompile(&shown).unwrap();
    let assembly = wb.code_lines(&shown).unwrap();
    let c = app.function_c(at, &row.caller).unwrap();
    let listing = app.listing(at, &row.caller).unwrap();
    let c_sites: Vec<_> = pseudo
        .lines
        .iter()
        .enumerate()
        .flat_map(|(line, l)| {
            l.calls.iter().enumerate().filter_map(move |(call, c)| {
                c.jump
                    .as_ref()
                    .filter(|j| row.matches(j))
                    .map(|jump| (line, call, jump))
            })
        })
        .collect();
    assert_eq!(!c_sites.is_empty(), row.c_calls, "{}: C sites", row.kind);
    let listing_sites: Vec<_> = assembly
        .iter()
        .enumerate()
        .filter_map(|(line, l)| {
            l.jump
                .as_ref()
                .filter(|j| row.matches(j))
                .map(|jump| (line, 0, jump))
        })
        .collect();
    assert!(!listing_sites.is_empty(), "{}: listing sites", row.kind);
    for (view, sites) in [(View::C, c_sites), (View::Listing, listing_sites)] {
        for (line, call, jump) in sites {
            // Execute main's resolver as the destination/followability oracle, then add
            // only the image required by this slice. No current resolver feeds it.
            let baseline = wb.main_place_of(&shown, jump).ok().map(|p| {
                let Followed::Place {
                    library, function, ..
                } = p
                else {
                    panic!("function jump")
                };
                FunctionId {
                    library,
                    function,
                    image: row.target.as_ref().and_then(|id| id.image.clone()),
                }
            });
            assert_eq!(baseline, row.target, "{}: main baseline", row.kind);
            let code_line = if view == View::C {
                &c.lines[line]
            } else {
                &listing.lines[line].line
            };
            assert_eq!(
                code_line.calls[call].target, baseline,
                "{}: {view:?} target",
                row.kind
            );
            let site = CallAt {
                function: row.caller.clone(),
                line,
                call,
            };
            let card = if view == View::C {
                app.call_card(at, &site)
            } else {
                app.listing_card(at, &site)
            }
            .unwrap();
            assert_eq!(card.callee, baseline, "{}: {view:?} card", row.kind);
            assert_eq!(
                card.followable,
                baseline.is_some(),
                "{}: {view:?} followable",
                row.kind
            );
            if !available {
                assert!(
                    card.follow.contains("code unavailable:"),
                    "{}: card reason",
                    row.kind
                );
                if view == View::C {
                    assert!(code_line.calls[call]
                        .said
                        .as_ref()
                        .unwrap()
                        .words
                        .contains("code unavailable:"));
                } else {
                    assert!(listing.lines[line]
                        .notes
                        .iter()
                        .any(|n| n.contains("code unavailable:")));
                }
            }
            let token = code_line
                .tokens
                .iter()
                .position(|t| t.subject == Some(Subject::Call { call }))
                .unwrap();
            let token = TokenAt {
                function: row.caller.clone(),
                line,
                token,
            };
            let menu = if view == View::C {
                app.token_menu(at, &token)
            } else {
                app.listing_menu(at, &token)
            }
            .unwrap();
            let follow = menu
                .items
                .iter()
                .find(|i| i.action == Action::Follow)
                .unwrap();
            assert_eq!(
                follow.disabled.is_none(),
                baseline.is_some(),
                "{}: {view:?} menu",
                row.kind
            );
            match (app.follow(at, view, &site), baseline) {
                (Ok(atlas_api::Followed::Place { function, .. }), Some(expected)) => {
                    assert_eq!(function, expected, "{}: {view:?} follow", row.kind);
                    assert_eq!(
                        app.function_c(at, &function).is_ok(),
                        available,
                        "{}: following opens available code only",
                        row.kind
                    );
                }
                (Err(_), None) => {}
                (answer, expected) => panic!(
                    "{}: {view:?} follow {answer:?}, expected {expected:?}",
                    row.kind
                ),
            }
        }
    }
}

#[test]
fn jump_consumers_match_main_with_alias_and_object_function_controls() {
    use atlas_shared::nid;
    let base = |library, name| FunctionId::base(library, nid(name));
    let other = |name| FunctionId::in_image(tiny::TINY, nid(name), "libSceTiny_sys.sprx");
    for alias in [false, true] {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        fixture(&root, alias, false);
        let image =
            atlas_image::image::Image::read(std::fs::read(root.join("base/tiny.oelf")).unwrap())
                .unwrap();
        let internal = image.export_address(&nid("sceTinyTakesPath"));
        assert!(internal.is_none());
        let starts = atlas_testkit::sce::functions(&root.join("base/tiny.so")).unwrap();
        let internal = FunctionId::base(tiny::TINY, format!("fn_{:x}", starts["sceTinyTakesPath"]));
        let mut aliases = vec![nid("sceTinySdkGatedCallee")];
        if alias {
            aliases.push(nid("syntheticAlias"));
        }
        aliases.sort();
        // Control: the exact same call address exports one NID when the alias is removed.
        assert_eq!(image.exports()[&starts["sceTinySdkGatedCallee"]], aliases);
        let target = FunctionId::base(tiny::TINY, &aliases[0]);
        for row in [
            Row {
                kind: if alias {
                    "export alias"
                } else {
                    "local export / single-NID control"
                },
                caller: base(tiny::TINY, "sceTinySdkViaCallee"),
                target: Some(target),
                jump: JumpKind::Export,
                c_calls: true,
            },
            Row {
                kind: "alternate local export",
                caller: other("sceTinySdkViaCallee"),
                target: Some(FunctionId::in_image(
                    tiny::TINY,
                    &aliases[0],
                    "libSceTiny_sys.sprx",
                )),
                jump: JumpKind::Export,
                c_calls: true,
            },
            Row {
                kind: "local internal",
                caller: base(tiny::TINY, "sceTinyPassesSecond"),
                target: Some(internal),
                jump: JumpKind::Internal,
                c_calls: true,
            },
            Row {
                kind: "alternate local internal",
                caller: other("syntheticCallsInternal"),
                target: Some(FunctionId::in_image(
                    tiny::TINY,
                    format!(
                        "fn_{:x}",
                        atlas_testkit::sce::functions(&root.join("alternate/tiny.so")).unwrap()
                            ["syntheticInternal"]
                    ),
                    "libSceTiny_sys.sprx",
                )),
                jump: JumpKind::Internal,
                c_calls: true,
            },
            Row {
                kind: "measured base import",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerTwo"),
                target: Some(base(tiny::TINY, "sceTinyPassesSecond")),
                jump: JumpKind::Import("sceTinyPassesSecond"),
                c_calls: true,
            },
            Row {
                kind: "measured alternate import",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerOne"),
                target: Some(other("sceTinyTakesPath")),
                jump: JumpKind::Import("sceTinyTakesPath"),
                c_calls: true,
            },
            Row {
                kind: "measured data object",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerOne"),
                target: None,
                jump: JumpKind::Import("gTinyExternal"),
                c_calls: false,
            },
            Row {
                kind: "unresolved import",
                caller: base(tiny::TINY, "sceTinyLogs"),
                target: None,
                jump: JumpKind::Unresolved,
                c_calls: true,
            },
        ] {
            check_row(&root, &row, true);
        }
        for name in ["libSceTiny.sprx", "libSceTiny_sys.sprx"] {
            std::fs::remove_file(
                root.join("store/ps4/firmware/11.00/system/common/lib")
                    .join(name),
            )
            .unwrap();
        }
        for row in [
            Row {
                kind: "missing measured base binary",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerTwo"),
                target: Some(base(tiny::TINY, "sceTinyPassesSecond")),
                jump: JumpKind::Import("sceTinyPassesSecond"),
                c_calls: true,
            },
            Row {
                kind: "missing measured alternate binary",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerOne"),
                target: Some(other("sceTinyTakesPath")),
                jump: JumpKind::Import("sceTinyTakesPath"),
                c_calls: true,
            },
        ] {
            check_row(&root, &row, false);
        }
    }
    for object_is_function in [false, true] {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        fixture(&root, false, object_is_function);
        // A caller-only project still finds the library in its synthetic store.
        std::fs::remove_dir_all(root.join("measured/ps4").join(tiny::TINY)).unwrap();
        for row in [
            Row {
                kind: "unmeasured function import",
                caller: base(tiny::TINY_CALLER, "sceTinyCallerTwo"),
                target: Some(base(tiny::TINY, "sceTinyPassesSecond")),
                jump: JumpKind::Import("sceTinyPassesSecond"),
                c_calls: true,
            },
            Row {
                kind: if object_is_function {
                    "object made a function control"
                } else {
                    "unmeasured data object"
                },
                caller: base(tiny::TINY_CALLER, "sceTinyCallerOne"),
                target: object_is_function.then(|| base(tiny::TINY, "gTinyExternal")),
                jump: JumpKind::Import("gTinyExternal"),
                c_calls: false,
            },
        ] {
            check_row(&root, &row, true);
        }
    }
}

/// atl-107.56: an image opened by its own export table, one nothing measures or one named, opens a
/// NID at its lowest address, so a call of the other is not followed there. The control: exported
/// under its own NID, the same call is.
#[test]
fn a_call_of_a_second_address_is_not_followed_to_the_lowest() {
    // The fixture's object made a function, assembled before the C.
    const LOWEST: &str = "gTinyExternal";
    const CALLED: &str = "sceTinySdkGatedCallee";
    let twice = |raw: Vec<u8>| {
        let read = |raw: &[u8]| atlas_image::image::Image::read(raw.to_vec()).unwrap();
        let [lowest, called] =
            [LOWEST, CALLED].map(|n| read(&raw).export_address(&atlas_shared::nid(n)));
        assert!(lowest < called, "{lowest:x?} {called:x?}");
        let raw = atlas_testkit::sce::export_under(&raw, CALLED, LOWEST).unwrap();
        let image = read(&raw);
        let nid = atlas_shared::nid(LOWEST);
        assert!(image.exports()[&called.unwrap()].contains(&nid));
        assert_eq!(image.export_address(&nid), lowest);
        raw
    };
    let caller = atlas_shared::nid("sceTinySdkViaCallee");
    let named = FunctionId::in_image(tiny::TINY, &caller, "libSceTiny_sys.sprx");
    let unmeasured = FunctionId::base(tiny::TINY, &caller);
    for (caller, measured) in [(named, true), (unmeasured, false)] {
        let call = |made: &dyn Fn(Vec<u8>) -> Vec<u8>| {
            let root = atlas_testkit::temp::TempDir::new().unwrap();
            fixture_made(&root, false, true, made);
            if !measured {
                std::fs::remove_dir_all(root.join("measured/ps4").join(tiny::TINY)).unwrap();
            }
            let app = App::opened(
                inputs(&root),
                None,
                Some(tiny::TINY_CALLER),
                "second address",
            )
            .unwrap();
            let c = app.function_c(app.revision(), &caller).unwrap();
            assert_eq!(c.banner.is_some(), !measured, "{:?}", c.banner);
            let mut calls = c
                .lines
                .iter()
                .enumerate()
                .filter(|(_, l)| !l.calls.is_empty());
            let (line, _) = calls.next().expect("one call");
            let site = CallAt {
                function: caller.clone(),
                line,
                call: 0,
            };
            app.call_card(app.revision(), &site).unwrap()
        };
        let card = call(&twice);
        assert!(!card.followable && card.callee.is_none(), "{card:?}");
        assert!(card.follow.contains("opens the function at"), "{card:?}");
        let card = call(&|raw| raw);
        let callee = FunctionId {
            function: atlas_shared::nid(CALLED),
            ..caller.clone()
        };
        assert!(card.followable, "{card:?}");
        assert_eq!(card.callee, Some(callee));
    }
}

/// atl-107.61: several exports at one address are one function, and an address in a named image
/// answers it by the name a jump there takes: the first, but for one the image opens at another
/// address. The control: exported under one name, it is answered by that.
#[test]
fn an_address_of_several_exports_is_the_function_a_jump_there_names() {
    // Two functions of `.eh_frame`: the second's symbol is moved to the first's address.
    const FUNCTION: &str = "sceTinyLogs";
    const ALIAS: &str = "sceTinyPassesSecond";
    // The object made a function, at a lower address (above).
    const ELSEWHERE: &str = "gTinyExternal";
    let nid = atlas_shared::nid;
    let start_of = |raw: Vec<u8>, name: &str| {
        let image = atlas_image::image::Image::read(raw).unwrap();
        image.export_address(&nid(name)).unwrap()
    };
    let under = |made: &dyn Fn(Vec<u8>) -> Vec<u8>| {
        let root = atlas_testkit::temp::TempDir::new().unwrap();
        fixture_made(&root, false, true, made);
        let app = App::opened(inputs(&root), None, None, "several exports").unwrap();
        let at = app.revision();
        ["base", "alternate"]
            .into_iter()
            .zip(["libSceTiny.sprx", "libSceTiny_sys.sprx"])
            .map(|(build, image)| {
                let start = atlas_testkit::sce::functions(&root.join(build).join("tiny.so"))
                    .unwrap()[FUNCTION];
                let module = std::fs::read(root.join(build).join("tiny.oelf")).unwrap();
                let module = atlas_image::image::Image::read(module).unwrap();
                let found = app
                    .call_sites_at(at, tiny::TINY, Some(image), start)
                    .map(|sites| {
                        assert_eq!(sites.function.image.as_deref(), Some(image));
                        assert_eq!(app.reading(at, &sites.function).unwrap().address, start);
                        sites.function.function
                    });
                let mut exports = module.exports()[&start].clone();
                exports.sort();
                (exports, found)
            })
            .collect::<Vec<_>>()
    };
    let sorted = |names: [&str; 2]| {
        let mut nids = names.map(nid);
        nids.sort();
        nids
    };
    let two = |raw: Vec<u8>| {
        let (from, to) = (
            start_of(raw.clone(), ALIAS),
            start_of(raw.clone(), FUNCTION),
        );
        atlas_testkit::sce::move_symbols(&raw, from, to).unwrap()
    };
    for (exports, found) in under(&two) {
        assert_eq!(exports, sorted([FUNCTION, ALIAS]));
        assert_eq!(found, Ok(exports[0].clone()));
    }
    // The first name's place taken by one the image opens at the lower address.
    let [first, second] = sorted([FUNCTION, ALIAS]);
    let taken = if first == nid(FUNCTION) {
        FUNCTION
    } else {
        ALIAS
    };
    let moved =
        |raw: Vec<u8>| atlas_testkit::sce::export_under(&two(raw), taken, ELSEWHERE).unwrap();
    for (exports, found) in under(&moved) {
        let mut both = [nid(ELSEWHERE), second.clone()];
        both.sort();
        assert_eq!(exports, both);
        assert_eq!(found, Ok(second.clone()));
    }
    for (exports, found) in under(&|raw| raw) {
        assert_eq!(exports, [nid(FUNCTION)]);
        assert_eq!(found, Ok(nid(FUNCTION)));
    }
}
