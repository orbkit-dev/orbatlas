//! ATL-65: sce_symbols read from a checkout, over atlas-testkit's synthetic list (never the pinned
//! one): each name under orbatlas's own hash of it; a line listing a NID beside a name that does not
//! hash to it names nothing under that NID; a missing file is an error naming bootstrap.

use atlas_external::sce_symbols::At;
use atlas_testkit::{nid, sce_symbols};

fn at() -> At {
    let (dir, commit, files) = sce_symbols::synthetic();
    At { dir, commit, files }
}

#[test]
fn every_name_is_kept_under_its_own_hash() {
    let list = at().read().expect("reads");
    for n in sce_symbols::NAMES {
        assert_eq!(list.name(&nid(n)).map(|x| x.name.as_str()), Some(*n));
    }
    assert_eq!(list.commit, sce_symbols::COMMIT);
    // Control: the csv's line lists the first name's NID beside another name, which is kept under
    // its own hash and never under the NID it is listed with.
    assert_eq!(
        list.name(&nid(sce_symbols::NAMES[0]))
            .map(|x| x.name.as_str()),
        Some(sce_symbols::NAMES[0])
    );
    assert!(list.name(&nid("sceAtlasInventedMislisted")).is_some());
    assert_eq!(list.read[1].listed_differs, 1);
}

#[test]
fn control_a_file_not_there_is_an_error() {
    let mut a = at();
    a.files.push("ps5_names.txt".into());
    let why = a.read().expect_err("missing");
    assert!(why.contains("cargo xtask bootstrap"), "{why}");
}
