//! Count the actual evidence scans and measurement resolutions, with an uncached control.
use super::*;
use crate as atlas_app;
use crate::{api::App, tiny};
use atlas_testkit::temp::TempDir;
use serde_json::{json, Value};

#[allow(dead_code)]
#[path = "fixture.rs"]
mod fixture;
use fixture::Fixture;

mod support {
    pub fn settings() -> crate::settings::Settings {
        let mut settings = crate::settings::Settings::located().unwrap();
        let (dir, commit, files) = atlas_testkit::sce_symbols::synthetic();
        settings.sce_symbols = atlas_external::sce_symbols::At { dir, commit, files };
        settings
    }
}

fn reset_counts() {
    crate::reading::caller::SCANS.with(|count| count.set(0));
    crate::reading::caller::RESOLUTIONS.with(|count| count.set(0));
}

fn counts() -> (usize, usize) {
    (
        crate::reading::caller::SCANS.with(Cell::get),
        crate::reading::caller::RESOLUTIONS.with(Cell::get),
    )
}

#[test]
fn caller_sources_share_one_scan_per_image_in_gate_check_and_save_with_uncached_control() {
    use crate::corpus_source::Verdict;
    use crate::reading::ReadingAbout;
    let fixture = Fixture::new();
    let nid = atlas_shared::nid("sceTinyThunk");
    let caller_nid = atlas_shared::nid("sceTinyThunkCaller");
    let source = json!({"kind": "reading", "for": ["returns"],
        "image": "libSceTinyCaller.sprx", "at": fixture.caller["functions"][&caller_nid]["address"]});
    let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
        "functions": [{"function": "sceTinyThunk", "returns": "int32_t", "sources": vec![source.clone(); 32]}]});
    let text = atlas_choices::names::write(doc.as_object().unwrap(), "");
    let session = Session::from_parts(
        crate::NamesPath::new(fixture.root.join("names/libSceTiny.yaml")).unwrap(),
        fixture.owner.clone(),
        Some(&text),
    )
    .unwrap()
    .with_images(fixture.root.join("store"), None)
    .with_annotations(&fixture.root.join("annotations"))
    .unwrap();
    let described = crate::reading::subject(Some("sceTinyThunk"), &fixture.owner);
    reset_counts();
    let code = Code::open(&fixture.root.join("store"), &fixture.owner);
    for _ in 0..32 {
        assert!(matches!(
            code.reading_verdict(
                &session,
                &source,
                described.clone(),
                ReadingAbout::Signature,
                Some(&nid)
            ),
            Verdict::Holds
        ));
    }
    assert_eq!(
        counts(),
        (2, 1),
        "32 gate sources must share both images and one resolution"
    );
    reset_counts();
    assert!(session.check_faults().unwrap().is_empty());
    assert_eq!(
        counts(),
        (2, 2),
        "persisted-source validation must share both images"
    );
    reset_counts();
    assert!(session.save_check().unwrap().is_empty());
    assert_eq!(counts(), (2, 2), "Save preflight must share both images");
    reset_counts();
    for _ in 0..32 {
        // Taking away cache reuse must violate the same operation-count limit.
        code.images.borrow_mut().clear();
        assert!(matches!(
            code.reading_verdict(
                &session,
                &source,
                described.clone(),
                ReadingAbout::Signature,
                Some(&nid)
            ),
            Verdict::Holds
        ));
    }
    assert_eq!(counts(), (64, 32));
    assert!(counts().0 > 2);
    // Both identity and digest are part of the existing cache, not just the image name.
    let mut changed = fixture.owner.clone();
    changed["image"]["sha256"] = json!("synthetic wrong digest");
    assert!(code.reading_image(&changed, |_, _| ()).is_err());
    assert!(code.reading_image(&fixture.owner, |_, _| ()).is_ok());
    let mut alternate = fixture.owner.clone();
    alternate["image"]["name"] = json!("libSceTiny_copy.sprx");
    alternate["image"]["source_path"] = json!("system/common/lib/libSceTiny_copy.sprx");
    let directory = fixture
        .root
        .join("store/ps4/firmware/11.00/system/common/lib");
    std::fs::copy(
        directory.join("libSceTiny.sprx"),
        directory.join("libSceTiny_copy.sprx"),
    )
    .unwrap();
    reset_counts();
    assert!(code.reading_image(&alternate, |_, _| ()).is_ok());
    assert_eq!(
        counts().0,
        1,
        "identical bytes at another identity need their own cache entry"
    );
    assert!(code.reading_image(&alternate, |_, _| ()).is_ok());
    assert!(code.reading_image(&fixture.owner, |_, _| ()).is_ok());
    assert_eq!(counts().0, 1);
}

#[test]
fn a_check_names_the_image_once_whatever_its_sources_with_a_per_source_control() {
    use crate::reading::ReadingAbout;
    let fixture = Fixture::new();
    let nid = atlas_shared::nid("sceTinyThunk");
    let source = json!({"kind": "reading", "for": ["returns"], "image": "libSceTiny.sprx",
        "at": fixture.owner["functions"][&nid]["address"]});
    let views = |f: &dyn Fn()| {
        OPENED_VIEWS.with(|count| count.set(0));
        f();
        OPENED_VIEWS.with(Cell::get)
    };
    let session = |sources: usize| {
        let doc = json!({"schema": atlas_choices::names::SCHEMA, "library": tiny::TINY,
            "functions": [{"function": "sceTinyThunk", "returns": "int32_t",
                "sources": vec![source.clone(); sources]}]});
        Session::from_parts(
            crate::NamesPath::new(fixture.root.join("names/libSceTiny.yaml")).unwrap(),
            fixture.owner.clone(),
            Some(&atlas_choices::names::write(doc.as_object().unwrap(), "")),
        )
        .unwrap()
        .with_images(fixture.root.join("store"), None)
    };
    for sources in [1, 32] {
        let session = session(sources);
        assert_eq!(
            views(&|| assert!(session.check_faults().unwrap().is_empty())),
            1,
            "{sources} sources"
        );
    }
    // The control: the names made for each source go over that count.
    let session = session(32);
    let code = Code::open(&fixture.root.join("store"), &fixture.owner);
    let described = crate::reading::subject(Some("sceTinyThunk"), &fixture.owner);
    let each = views(&|| {
        for _ in 0..32 {
            let quoted = code.quoted(&session, None);
            assert_eq!(
                quoted.verdict(&source, described.clone(), ReadingAbout::Code),
                crate::corpus_source::Verdict::Holds
            );
        }
    });
    assert_eq!(each, 32);
}
