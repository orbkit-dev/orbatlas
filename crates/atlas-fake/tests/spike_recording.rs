//! ATL-1's recording held to the trait: every query the front end makes of it has an answer. It
//! lives under ~/.cache/orbatlas-spike (it holds Sony's code), and a missing one fails, never skips.

use atlas_api::{Atlas, PageId};
use atlas_fake::Fake;

#[test]
fn the_spike_recording_answers_every_query_of_its_function() {
    let fake = Fake::load_spike().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(fake.gaps(), Vec::<String>::new());
    let page = fake
        .manual(
            fake.revision(),
            &PageId {
                name: "unlink".into(),
                section: "2".into(),
            },
        )
        .expect("unlink(2) is recorded");
    // mandoc drew each .Xr as a Markdown link (xtask's .Xr -> .Lk).
    assert!(page.markdown.contains("[chflags(2)](man:chflags.2)"));
}

#[test]
fn control_a_missing_recording_fails_and_says_how_to_record() {
    let e = match Fake::load(std::path::Path::new("/nonexistent/recording.json")) {
        Ok(_) => panic!("a missing recording loaded"),
        Err(e) => e,
    };
    assert!(e.contains("cargo xtask record-spike"), "{e}");
}
