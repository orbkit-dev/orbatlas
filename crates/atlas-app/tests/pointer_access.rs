// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-93: synthetic instructions only. Every positive walk is paired with a changed input
//! that removes the pointer provenance, the access, or the readable instruction stream.

use atlas_app::pointer_access::{walk, Direction};

const START: u64 = 0x1000;
const GLOBAL: u64 = 0x8000;

/// mov rax,[rip + GLOBAL]; the displacement is built from this instruction's address.
fn load(at: u64) -> Vec<u8> {
    let mut bytes = vec![0x48, 0x8b, 0x05];
    bytes.extend_from_slice(
        &i32::try_from(GLOBAL as i64 - (at + 7) as i64)
            .unwrap()
            .to_le_bytes(),
    );
    bytes
}

#[test]
fn two_functions_read_and_write_through_the_global_and_a_copy() {
    let mut code = load(START);
    // mov rcx,rax; mov edx,[rcx+0x18]; ret
    code.extend_from_slice(&[0x48, 0x89, 0xc1, 0x8b, 0x51, 0x18, 0xc3]);
    let second = START + code.len() as u64;
    code.extend(load(second));
    // mov qword [rax+0x18],rcx; inc byte [rax+0x20]; ret
    code.extend_from_slice(&[0x48, 0x89, 0x48, 0x18, 0xfe, 0x40, 0x20, 0xc3]);
    let m = &code;
    let mut got = walk(m, START, second, &[(START, GLOBAL)]).unwrap();
    got.extend(
        walk(
            &m[(second - START) as usize..],
            second,
            START + code.len() as u64,
            &[(second, GLOBAL)],
        )
        .unwrap(),
    );
    assert_eq!(3, got.len());
    assert_eq!(
        (START, START + 10, 0x18, 4, Direction::Read),
        (
            got[0].function,
            got[0].at,
            got[0].offset,
            got[0].width,
            got[0].direction
        )
    );
    assert_eq!(
        (second, second + 7, 0x18, 8, Direction::Write),
        (
            got[1].function,
            got[1].at,
            got[1].offset,
            got[1].width,
            got[1].direction
        )
    );
    assert_eq!(
        (0x20, 1, Direction::ReadWrite),
        (got[2].offset, got[2].width, got[2].direction)
    );
    assert!(got.iter().all(|a| a.global == GLOBAL));
    // The control: taking the global's address accesses an object in place, no pointer load.
    code[1] = 0x8d;
    code[(second - START) as usize + 1] = 0x8d;
    let m = &code;
    assert!(walk(m, START, second, &[(START, GLOBAL)])
        .unwrap()
        .is_empty());
    assert!(walk(
        &m[(second - START) as usize..],
        second,
        START + code.len() as u64,
        &[(second, GLOBAL)]
    )
    .unwrap()
    .is_empty());
}

#[test]
fn overwriting_any_part_of_a_copy_loses_it_but_keeps_the_original() {
    let mut code = load(START);
    // mov rcx,rax; xor ecx,ecx; mov edx,[rcx+8]; mov edx,[rax+8]; ret
    code.extend_from_slice(&[
        0x48, 0x89, 0xc1, 0x31, 0xc9, 0x8b, 0x51, 8, 0x8b, 0x50, 8, 0xc3,
    ]);
    let end = START + code.len() as u64;
    let got = walk(&code, START, end, &[(START, GLOBAL)]).unwrap();
    assert_eq!(1, got.len());
    assert_eq!(START + 15, got[0].at);
    // The control: leave the copy intact.
    code[10..12].copy_from_slice(&[0x90, 0x90]);
    assert_eq!(
        2,
        walk(&code, START, end, &[(START, GLOBAL)]).unwrap().len()
    );
}

#[test]
fn branches_and_a_loop_follow_the_copy_without_repeating_sites() {
    let mut code = load(START);
    // test edx,edx; je +5; mov ecx,[rax+8]; jmp +3; mov ecx,[rax+16]; jmp -14
    code.extend_from_slice(&[
        0x85, 0xd2, 0x74, 5, 0x8b, 0x48, 8, 0xeb, 3, 0x8b, 0x48, 16, 0xeb, 0xf2,
    ]);
    let end = START + code.len() as u64;
    let got = walk(&code, START, end, &[(START, GLOBAL)]).unwrap();
    assert_eq!(
        vec![8, 16],
        got.iter().map(|a| a.offset).collect::<Vec<_>>()
    );
    // The control: the taken branch is the only reachable arm.
    code[9..11].copy_from_slice(&[0xeb, 5]);
    assert_eq!(
        vec![16],
        walk(&code, START, end, &[(START, GLOBAL)])
            .unwrap()
            .iter()
            .map(|a| a.offset)
            .collect::<Vec<_>>()
    );
}

#[test]
fn calls_lose_volatile_registers_and_keep_callee_saved_ones() {
    let mut code = load(START);
    // mov rbx,rax; call +0; mov ecx,[rax+8]; mov ecx,[rbx+16]; ret
    code.extend_from_slice(&[
        0x48, 0x89, 0xc3, 0xe8, 0, 0, 0, 0, 0x8b, 0x48, 8, 0x8b, 0x4b, 16, 0xc3,
    ]);
    let end = START + code.len() as u64;
    let got = walk(&code, START, end, &[(START, GLOBAL)]).unwrap();
    assert_eq!(vec![16], got.iter().map(|a| a.offset).collect::<Vec<_>>());
    // The control: with no call, both copies still hold the pointer.
    code[10..15].fill(0x90);
    assert_eq!(
        2,
        walk(&code, START, end, &[(START, GLOBAL)]).unwrap().len()
    );
}

#[test]
fn a_missing_or_broken_listing_is_an_error_instead_of_no_access() {
    let mut code = load(START);
    code.extend_from_slice(&[0x8b, 0x48, 8, 0xc3]);
    let end = START + code.len() as u64;
    assert_eq!(
        1,
        walk(&code, START, end, &[(START, GLOBAL)]).unwrap().len()
    );
    assert!(walk(&code, START, end + 1, &[(START, GLOBAL)]).is_err());
    assert!(walk(&code, START, START, &[(START, GLOBAL)]).is_err());
    assert!(walk(&code, START, end, &[(START + 1, GLOBAL)]).is_err());
    code[7..9].copy_from_slice(&[0x0f, 0x04]); // an invalid opcode
    assert!(walk(&code, START, end, &[(START, GLOBAL)]).is_err());
}

#[test]
fn seeds_must_load_the_named_global_and_indexed_addresses_are_not_fields() {
    let mut code = load(START);
    // mov ecx,[rax+rdx*4+8]; mov ecx,[rax+8]; ret
    code.extend_from_slice(&[0x8b, 0x4c, 0x90, 8, 0x8b, 0x48, 8, 0xc3]);
    let end = START + code.len() as u64;
    assert_eq!(
        1,
        walk(&code, START, end, &[(START, GLOBAL)]).unwrap().len()
    );
    assert!(walk(&code, START, end, &[(START, GLOBAL + 8)])
        .unwrap()
        .is_empty());
    // Control: the indexed address becomes an ordinary constant-offset field.
    code[7..11].copy_from_slice(&[0x8b, 0x48, 8, 0x90]);
    assert_eq!(
        2,
        walk(&code, START, end, &[(START, GLOBAL)]).unwrap().len()
    );
}

/// The whole runtime path: measured cross-references and function bounds over an image built
/// here, with instruction bodies chosen here. Changing mov to lea is the in-place control.
#[test]
fn a_synthetic_image_joins_global_cross_references_to_two_functions() {
    synthetic_pointer(false);
}

#[test]
fn an_exported_pointer_keeps_evidence_and_takes_fields_by_nid() {
    synthetic_pointer(true);
}

fn synthetic_pointer(exported: bool) {
    use atlas_app::{code::Code, NamesPath, Session};
    use atlas_image::{callsites, image::Image};
    use serde_json::json;

    let dir = std::env::temp_dir().join(format!(
        "atlas-pointer-image-{}-{exported}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let module = atlas_testkit::sce::build_exporting(
        &dir.join("build"),
        &[
            "-fasynchronous-unwind-tables",
            "-Wl,--eh-frame-hdr",
            "-DTINY_CANARY",
            "-DTINY_CLOCK_GETTIME",
        ],
        if exported {
            &["__stack_chk_guard"]
        } else {
            &[]
        },
    )
    .unwrap();
    let raw = std::fs::read(module).unwrap();
    let parsed = callsites::Image::parse(&raw).unwrap();
    let image = Image::read(raw.clone()).unwrap();
    let bounds: Vec<_> = parsed
        .functions()
        .into_iter()
        .filter(|(start, end)| end - start >= 32 && image.exports().contains_key(start))
        .take(2)
        .collect();
    assert_eq!(2, bounds.len());

    let global = if exported {
        atlas_image::sce::SceImage::parse(&raw)
            .unwrap()
            .exports
            .iter()
            .find(|e| e.nid == atlas_shared::nid("__stack_chk_guard"))
            .unwrap()
            .address
    } else {
        image
            .module()
            .segments
            .iter()
            .find(|s| s.writable && s.memsz >= 32)
            .unwrap()
            .vaddr
            + 16
    };
    let mut raw = raw.clone();
    let mut refs = Vec::new();
    for (i, &(start, end)) in bounds.iter().enumerate() {
        let file = file_offset(&raw, start);
        let body = &mut raw[file..file + (end - start) as usize];
        body.fill(0x90);
        body[..3].copy_from_slice(&[0x48, 0x8b, 0x05]);
        body[3..7].copy_from_slice(
            &i32::try_from(global as i64 - (start + 7) as i64)
                .unwrap()
                .to_le_bytes(),
        );
        // Keep the read observable by writing its result to an argument's memory.
        // mov ecx,[rax+0x18]; mov [rdi],ecx / mov [rax+0x18],rcx; ret
        let tail: &[u8] = if i == 0 {
            &[0x8b, 0x48, 0x18, 0x89, 0x0f, 0xc3]
        } else {
            &[0x48, 0x89, 0x48, 0x18, 0xc3]
        };
        body[7..7 + tail.len()].copy_from_slice(tail);
        refs.push(json!({"function": format!("{start:#x}"), "at": format!("{start:#x}"), "width": 8, "access": "read"}));
    }
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().unwrap()).unwrap();
    std::fs::write(&placed, &raw).unwrap();
    let mut measured = atlas_measure::ingest::ingest(
        &placed,
        &atlas_measure::ingest::Options {
            library: "libSceTiny".into(),
            ..Default::default()
        },
    )
    .unwrap();
    // These are this test's chosen cross-references, in the same shape the globals scan writes.
    measured["globals"]["addresses"] =
        json!([{"address": format!("{global:#x}"), "accesses": refs}]);
    let session = Session::from_parts(
        NamesPath::new(dir.join("names/libSceTiny.yaml")).unwrap(),
        measured,
        None,
    )
    .unwrap();
    let code = Code::open(&dir, session.measured());
    let got = code.pointer_accesses(&session).unwrap();
    assert_eq!(2, got.len(), "{got:?}");
    assert_eq!(
        (global, 0x18, 4, Direction::Read),
        (got[0].global, got[0].offset, got[0].width, got[0].direction)
    );
    assert_eq!(
        (bounds[1].0, 8, Direction::Write),
        (got[1].function, got[1].width, got[1].direction)
    );
    // The API lists the same sites, and locates a C dereference by its instruction addresses.
    use atlas_api::{Atlas, PointerTarget, Refusal, TokenAt, View};
    atlas_format::layout::write(
        &dir.join("measured/ps4/libSceTiny"),
        session.measured(),
        atlas_format::layout::Family::Library,
        &|kind| atlas_measure::digests::kind_digest(atlas_format::layout::Family::Library, kind),
        None,
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("names")).unwrap();
    let mut inputs = atlas_app::launch::Inputs::new(
        &dir,
        &dir,
        atlas_app::settings::Settings::located().unwrap(),
    );
    inputs.pinned_pages = false;
    let mut app = atlas_app::api::App::open(inputs, None, "libSceTiny", "synthetic").unwrap();
    let target = PointerTarget {
        library: "libSceTiny".into(),
        global,
        name: "test_global".into(),
        offset: 0x18,
    };
    let rows = app.pointer_accesses(app.revision(), &target).unwrap();
    assert_eq!(2, rows.len());
    assert_eq!(
        vec![bounds[0].0 + 7, bounds[1].0 + 7],
        rows.iter().map(|r| r.at).collect::<Vec<_>>()
    );
    let c = app.function_c(app.revision(), &rows[0].function).unwrap();
    let (line, token) = c
        .lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| {
            l.tokens
                .iter()
                .position(|t| t.subject == Some(atlas_api::Subject::Global { address: global }))
                .map(|j| (i, j))
        })
        .unwrap_or_else(|| panic!("no token of {global:#x}: {c:#?}"));
    let token = TokenAt {
        function: c.function.clone(),
        line,
        token,
    };
    let proposal = app.global_proposal(app.revision(), &token).unwrap();
    assert_eq!(2, proposal.pointer.len());
    assert!(proposal.candidate.is_none());
    assert_eq!(
        (bounds[0].0, bounds[0].0 + 7, 0x18, 4),
        (
            proposal.pointer[0].loaded_at,
            proposal.pointer[0].at,
            proposal.pointer[0].offset,
            proposal.pointer[0].width,
        )
    );
    let targets = app
        .pointer_targets(app.revision(), View::C, &token)
        .unwrap();
    assert_eq!(
        vec![(global, 0x18)],
        targets
            .iter()
            .map(|t| (t.global, t.offset))
            .collect::<Vec<_>>(),
        "{c:?}"
    );
    let absent = PointerTarget {
        offset: 0x28,
        ..target.clone()
    };
    assert!(app
        .pointer_accesses(app.revision(), &absent)
        .unwrap()
        .is_empty());
    assert!(matches!(
        app.pointer_accesses(atlas_api::Revision(app.revision().0 + 1), &target),
        Err(Refusal::Stale { .. })
    ));
    // ATL-92: one take creates the variable and widest observed field, one Undo removes both.
    let before = app.revision();
    let edit = atlas_api::Edit::GlobalVariable {
        function: c.function.clone(),
        at: global,
        size: 8,
        name: "test_global".into(),
        ty: None,
        source: atlas_api::Source::Reading {
            corpus: None,
            image: "libSceTiny.sprx".into(),
            at: format!("{:#x}", c.address),
        },
        structure: Some(atlas_api::NewStructure {
            name: "ObservedState".into(),
            size: None,
            observed: true,
        }),
    };
    let edit = if exported {
        let atlas_api::Edit::GlobalVariable {
            function,
            name,
            ty,
            source,
            structure,
            ..
        } = edit
        else {
            unreachable!()
        };
        assert!(proposal.object.is_some());
        atlas_api::Edit::Object {
            function,
            nid: atlas_shared::nid("__stack_chk_guard"),
            library: None,
            name,
            ty,
            source,
            structure,
        }
    } else {
        edit
    };
    app.command(atlas_api::Command {
        against: before,
        edit: edit.clone(),
    })
    .unwrap();
    assert_eq!(before.0 + 1, app.revision().0);
    let table = app
        .image_structure(
            app.revision(),
            &atlas_api::StructureAt {
                function: c.function.clone(),
                name: "ObservedState".into(),
            },
        )
        .unwrap();
    assert!(table.size_unknown);
    let fields: Vec<_> = table
        .rows
        .iter()
        .filter(|r| !r.is_gap())
        .map(|r| (r.offset, r.size, r.name.as_deref()))
        .collect();
    assert_eq!(vec![(0x18, 8, Some("field_0x18"))], fields);
    let text = |app: &atlas_app::api::App| {
        app.function_c(app.revision(), &c.function)
            .unwrap()
            .lines
            .iter()
            .map(|l| l.tokens.iter().map(|t| t.text.as_str()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        text(&app).contains("test_global->field_0x18"),
        "{}",
        text(&app)
    );
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Undo,
    })
    .unwrap();
    assert!(app.image_structure(app.revision(), &table.at).is_err());
    assert!(
        !text(&app).contains("test_global->field_0x18"),
        "control: Undo restores C"
    );
    let mut manual = edit.clone();
    if let atlas_api::Edit::GlobalVariable {
        structure: Some(s), ..
    }
    | atlas_api::Edit::Object {
        structure: Some(s), ..
    } = &mut manual
    {
        s.observed = false;
    }
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: manual,
    })
    .unwrap();
    let manual = app.image_structure(app.revision(), &table.at).unwrap();
    assert!(
        manual.rows.is_empty(),
        "control: no observed fields without taking the proposal"
    );
    assert!(!text(&app).contains("test_global->field_0x18"));
    app.command(atlas_api::Command {
        against: app.revision(),
        edit: atlas_api::Edit::Undo,
    })
    .unwrap();
    let mut sized = edit.clone();
    if let atlas_api::Edit::GlobalVariable {
        structure: Some(s), ..
    }
    | atlas_api::Edit::Object {
        structure: Some(s), ..
    } = &mut sized
    {
        s.size = Some(0x20);
    }
    let before = app.revision();
    assert!(app
        .command(atlas_api::Command {
            against: before,
            edit: sized
        })
        .is_err());
    assert_eq!(
        before,
        app.revision(),
        "a measured extent is no object size"
    );
    // Conflicting spans are refused even when a caller bypasses the UI.
    for displacement in [0xf8, 0x1a] {
        let mut conflicting = raw.clone();
        conflicting[file_offset(&raw, bounds[0].0) + 9] = displacement;
        std::fs::write(&placed, &conflicting).unwrap();
        let mut measured = session.measured().clone();
        measured["image"]["sha256"] = atlas_testkit::sha256(&conflicting).into();
        atlas_format::layout::write(
            &dir.join("measured/ps4/libSceTiny"),
            &measured,
            atlas_format::layout::Family::Library,
            &|kind| {
                atlas_measure::digests::kind_digest(atlas_format::layout::Family::Library, kind)
            },
            None,
        )
        .unwrap();
        let mut inputs = atlas_app::launch::Inputs::new(
            &dir,
            &dir,
            atlas_app::settings::Settings::located().unwrap(),
        );
        inputs.pinned_pages = false;
        let mut conflict =
            atlas_app::api::App::open(inputs, None, "libSceTiny", "synthetic").unwrap();
        let before = conflict.revision();
        let refused = conflict
            .command(atlas_api::Command {
                against: before,
                edit: edit.clone(),
            })
            .unwrap_err();
        assert!(
            refused.to_string().contains(if displacement == 0xf8 {
                "negative offset"
            } else {
                "overlapping accesses"
            }),
            "{refused}"
        );
        assert_eq!(before, conflict.revision());
        assert!(
            conflict
                .image_structure(conflict.revision(), &table.at)
                .is_err(),
            "nothing partially created"
        );
    }
    std::fs::write(&placed, &raw).unwrap();
    // Removing every seed removes the answer, including from a fresh runtime reader.
    let mut no_refs = session.measured().clone();
    no_refs["globals"]["addresses"] = json!([]);
    let no_refs = Session::from_parts(
        NamesPath::new(dir.join("names/libSceTiny.yaml")).unwrap(),
        no_refs,
        None,
    )
    .unwrap();
    assert!(Code::open(&dir, no_refs.measured())
        .pointer_accesses(&no_refs)
        .unwrap()
        .is_empty());
    // Same addresses and function bounds, but objects in place instead of loaded pointers.
    for &(start, _) in &bounds {
        let file = file_offset(&raw, start);
        raw[file + 1] = 0x8d;
    }
    std::fs::write(&placed, &raw).unwrap();
    let mut control = session.measured().clone();
    control["image"]["sha256"] = atlas_testkit::sha256(&raw).into();
    let control = Session::from_parts(
        NamesPath::new(dir.join("names/libSceTiny.yaml")).unwrap(),
        control,
        None,
    )
    .unwrap();
    assert!(Code::open(&dir, control.measured())
        .pointer_accesses(&control)
        .unwrap()
        .is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

/// Locate this test's replacement body in the synthetic ELF's loadable segment.
fn file_offset(raw: &[u8], address: u64) -> usize {
    let word = |at: usize| u64::from_le_bytes(raw[at..at + 8].try_into().unwrap());
    let phoff = word(32) as usize;
    let phsize = u16::from_le_bytes(raw[54..56].try_into().unwrap()) as usize;
    let count = u16::from_le_bytes(raw[56..58].try_into().unwrap()) as usize;
    (0..count)
        .find_map(|i| {
            let p = phoff + i * phsize;
            let (offset, start, size) = (word(p + 8), word(p + 16), word(p + 32));
            (start <= address && address < start + size)
                .then(|| (offset + address - start) as usize)
        })
        .expect("a file-backed segment")
}

#[test]
fn conditional_moves_keep_the_old_origin_and_copy_the_selected_origin() {
    let mut code = load(START);
    let second = START + code.len() as u64;
    let mut other = load(second);
    other[2] = 0x0d; // mov rcx,[rip + GLOBAL + 8]
    other[3..7].copy_from_slice(
        &i32::try_from((GLOBAL + 8) as i64 - (second + 7) as i64)
            .unwrap()
            .to_le_bytes(),
    );
    code.extend(other);
    // test edi,edi; cmovne rax,rcx; mov edx,[rax+0x18]; ret
    code.extend_from_slice(&[0x85, 0xff, 0x48, 0x0f, 0x45, 0xc1, 0x8b, 0x50, 0x18, 0xc3]);
    let end = START + code.len() as u64;
    let seeds = [(START, GLOBAL), (second, GLOBAL + 8)];
    let origins = |bytes: &[u8]| {
        walk(bytes, START, end, &seeds)
            .unwrap()
            .into_iter()
            .map(|a| (a.global, a.at, a.offset))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        vec![(GLOBAL, START + 20, 0x18), (GLOBAL + 8, START + 20, 0x18)],
        origins(&code)
    );
    // Control: an unconditional selection discards the old destination's origin.
    code[16..20].copy_from_slice(&[0x48, 0x89, 0xc8, 0x90]);
    assert_eq!(vec![(GLOBAL + 8, START + 20, 0x18)], origins(&code));
    // Control: removing the conditional copy keeps only the original destination.
    code[16..20].fill(0x90);
    assert_eq!(vec![(GLOBAL, START + 20, 0x18)], origins(&code));
}

/// ATL-92: adjacent cells loaded and dereferenced are separate pointers. Changing both loads
/// to lea makes the very same image an in-place structure control, measured afresh each time.
#[test]
fn pointer_proposals_separate_neighbours_and_keep_in_place_accesses() {
    use atlas_app::{code::Code, NamesPath, Session};
    use atlas_image::{callsites, image::Image};

    let dir = std::env::temp_dir().join(format!("atlas-pointer-proposal-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let module = atlas_testkit::sce::build(
        &dir.join("build"),
        &["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"],
    )
    .unwrap();
    let mut raw = std::fs::read(module).unwrap();
    let image = Image::read(raw.clone()).unwrap();
    let (start, end) = callsites::Image::parse(&raw)
        .unwrap()
        .functions()
        .into_iter()
        .find(|(start, end)| end - start >= 32 && image.exports().contains_key(start))
        .unwrap();
    let global = image
        .module()
        .segments
        .iter()
        .find(|s| s.writable && s.memsz >= 32)
        .unwrap()
        .vaddr;
    let file = file_offset(&raw, start);
    let body = &mut raw[file..file + (end - start) as usize];
    body.fill(0x90);
    for (i, offset) in [0x10, 0x08].into_iter().enumerate() {
        let at = start + (i * 12) as u64;
        let cell = global + (i * 8) as u64;
        let b = &mut body[i * 12..][..12];
        // mov rax,[rip+cell]; mov ecx,[rax+offset]; mov [rdi],ecx
        b[..3].copy_from_slice(&[0x48, 0x8b, 0x05]);
        b[3..7].copy_from_slice(
            &i32::try_from(cell as i64 - (at + 7) as i64)
                .unwrap()
                .to_le_bytes(),
        );
        b[7..].copy_from_slice(&[0x8b, 0x48, offset, 0x89, 0x0f]);
    }
    body[24] = 0xc3;
    let placed = dir.join("ps4/firmware/1.00/system/common/lib/libSceTiny.sprx");
    std::fs::create_dir_all(placed.parent().unwrap()).unwrap();
    let propose = |raw: &[u8]| {
        std::fs::write(&placed, raw).unwrap();
        let measured = atlas_measure::ingest::ingest(
            &placed,
            &atlas_measure::ingest::Options {
                library: "libSceTiny".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let session = Session::from_parts(
            NamesPath::new(dir.join("names/libSceTiny.yaml")).unwrap(),
            measured,
            None,
        )
        .unwrap();
        let code = Code::open(&dir, session.measured());
        let baseline = session.global_proposal(global).unwrap();
        let first = code.global_proposal(&session, global).unwrap();
        let second = code.global_proposal(&session, global + 8).unwrap();
        (baseline, first, second)
    };
    let (baseline, first, second) = propose(&raw);
    assert!(
        baseline.candidate.is_some(),
        "the old range would join them"
    );
    for (i, p) in [&first, &second].into_iter().enumerate() {
        let cell = global + (i * 8) as u64;
        assert_eq!((cell, 8, 0), (p.start, p.size, p.offset));
        assert!(p.candidate.is_none());
        assert!(p.from.contains("pointer to a structure"));
        assert_eq!(1, p.pointer.len());
        let a = &p.pointer[0];
        assert_eq!(
            (
                cell,
                start + (i * 12) as u64,
                start,
                start + (i * 12 + 7) as u64
            ),
            (a.global, a.loaded_at, a.function, a.at)
        );
        assert_eq!(
            ([0x10, 0x08][i], 4, Direction::Read),
            (a.offset, a.width, a.direction)
        );
        assert!(p.accesses.iter().all(|a| a.address == cell));
    }
    // One in-place global beside a pointer: the pointer does not become its field.
    raw[file + 1] = 0x8d;
    let (_, first, second) = propose(&raw);
    assert!(first.pointer.is_empty());
    assert!(first.candidate.is_none());
    assert_eq!(global, first.start);
    assert!(first.start + first.size <= global + 8);
    assert_eq!(1, second.pointer.len());
    // Both in place: accesses to their own bytes still propose the measured structure range.
    raw[file + 13] = 0x8d;
    let (baseline, first, second) = propose(&raw);
    assert!(first.pointer.is_empty() && second.pointer.is_empty());
    assert_eq!(baseline.candidate, first.candidate);
    assert!(first.candidate.is_some());
    assert!(first.accesses.iter().any(|a| a.address == global + 0x10));
    assert!(first
        .accesses
        .iter()
        .any(|a| a.address == global + 0x10 && a.at == start + 19));
    std::fs::remove_dir_all(dir).unwrap();
}
