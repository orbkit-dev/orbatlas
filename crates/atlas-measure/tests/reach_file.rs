// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A library's reach file (atl-107.87) from a module built here, on both platforms' layouts: its
//! exports read in the image, at the kind's digest and valid, the same twice, only those of the
//! library asked for, and only the arguments an access was found through. Every value is invented.

use atlas_format::reach::{Direction, Reach};
use atlas_measure::reach::{file, Ceilings};
use serde_json::Value;

#[test]
fn a_librarys_file_lists_what_its_exports_reach() {
    let scratch = atlas_testkit::temp::TempDir::new().expect("fixture directory");
    let none = Ceilings::default();
    let digest = atlas_measure::ingest::kind_digest(atlas_format::layout::Family::Library, "reach");
    assert_eq!(digest.len(), 64);
    // The functions' extents, which a synthetic module has only when asked.
    let extents = ["-fasynchronous-unwind-tables", "-Wl,--eh-frame-hdr"];
    let built = [
        atlas_testkit::sce::build(&scratch.join("ps4"), &extents).expect("tiny.c builds"),
        atlas_testkit::sce::build_ps5(&scratch.join("ps5"), &extents).expect("tiny.c builds"),
    ];
    for path in built {
        let text = file::library(&path, "libSceTiny", &none).expect("the file is made");
        assert_eq!(
            text,
            file::library(&path, "libSceTiny", &none).expect("again")
        );
        let written: Value = serde_json::from_str(&text).expect("JSON");
        assert_eq!(written["digest"], digest.as_str());
        let doc = atlas_format::reach::assemble(&written).expect("reads back");
        assert_eq!(atlas_format::validate::check_reach_file(&doc), Vec::new());
        let record = Reach::of(&doc["reach"]).expect("typed");
        let raw = std::fs::read(&path).expect("the module");
        assert_eq!(record.sha256, atlas_shared::sha256(&raw));
        assert_eq!(record.image, path.file_name().unwrap().to_string_lossy());
        let listed = |name: &str| {
            let nid = atlas_shared::nid(name);
            let found = record.functions.iter().find(|f| f.nids.contains(&nid));
            &found
                .unwrap_or_else(|| panic!("{name} is not listed"))
                .arguments[..]
        };
        // fnTwoArgs fills the struct WithGap its second argument points at.
        let [with_gap] = listed("fnTwoArgs") else {
            panic!("another argument")
        };
        assert_eq!((with_gap.arg, with_gap.is_whole()), (1, true));
        let fields: Vec<(i64, u64, Direction)> = with_gap
            .accesses
            .iter()
            .map(|a| (a.offset, a.width, a.access))
            .collect();
        let write = Direction::Write;
        assert_eq!(fields, [(0, 8, write), (8, 4, write), (16, 8, write)]);
        // sceTinyPassesSecond hands its second argument to a function that reads it: one call.
        let [passed] = listed("sceTinyPassesSecond") else {
            panic!("another argument")
        };
        assert_eq!((passed.arg, passed.accesses[0].through.len()), (1, 1));

        // An argument no access was found through is not listed: the whole reading has more.
        let reading = file::reading(raw.clone(), &record.image, "libSceTiny", &none).expect("read");
        let all = |r: &Reach| -> Vec<_> {
            let of = |f: &atlas_format::reach::Function| {
                let address = f.address;
                f.arguments.clone().into_iter().map(move |a| (address, a))
            };
            r.functions.iter().flat_map(of).collect()
        };
        let (listed, whole) = (all(&record), all(&reading));
        assert!(listed.iter().all(|(_, a)| !a.accesses.is_empty()));
        let mut accessed = whole.clone();
        accessed.retain(|(_, a)| !a.accesses.is_empty());
        assert_eq!(listed, accessed);
        assert!(whole.len() > listed.len());

        // The control: a library the image does not export has nothing.
        let other = file::record(raw.clone(), &record.image, "libSceOther", &none).expect("read");
        assert_eq!((other.counts.exports, other.functions.len()), (0, 0));
    }
    assert!(file::library(&scratch.join("none.sprx"), "libSceTiny", &none).is_err());
}
