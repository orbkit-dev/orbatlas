//! What a take leaves to read, in the type, its JSON and its words.

use atlas_api::{words, ReadingItem, ReadingNeed, TakeReading};

/// atl-107.68: a take not checked yet and one checked with nothing left to read are apart in the
/// type, in its JSON and in the words; an answer that says neither is refused, never read as
/// either. The control: one checked with something left names it.
#[test]
fn a_take_not_checked_is_never_one_with_nothing_left_to_read() {
    let clean = TakeReading::Checked { open: vec![] };
    let left = TakeReading::Checked {
        open: vec![ReadingItem {
            key: "taken:function:returns".into(),
            label: "Function · returns".into(),
            needs: vec![ReadingNeed::ImageReading],
            left_open: None,
            stale: None,
        }],
    };
    assert_eq!(TakeReading::NotChecked.open(), None);
    assert_eq!(clean.open(), Some(&[][..]));
    assert_eq!(left.open().map(<[_]>::len), Some(1));
    // The C not read there: not nothing, whether or not the names leave something open.
    let unread = |r: &TakeReading| TakeReading::Unread {
        open: r.open().unwrap().to_vec(),
    };
    let (unread_clean, unread_left) = (unread(&clean), unread(&left));
    assert_eq!(unread_clean.open(), None);
    let said = |r: &TakeReading| words::take_reading(r, "PS5", "PS4");
    assert_eq!(
        said(&TakeReading::NotChecked),
        words::take_not_checked("PS5", "PS4")
    );
    assert!(said(&TakeReading::NotChecked).contains("left to read on PS4"));
    assert!(said(&TakeReading::NotChecked).contains("once PS5's entry is marked ready"));
    assert_eq!(said(&clean), "");
    assert!(said(&left).starts_with("Left open: Function · returns."));
    assert!(!said(&left).contains("could not be read"));
    assert_eq!(said(&unread_clean), words::take_unread("PS4"));
    assert_eq!(
        said(&unread_left),
        format!("{} {}", said(&left), words::take_unread("PS4"))
    );
    let send = |reading| atlas_api::EntrySend {
        holds: Default::default(),
        ready: false,
        there: atlas_api::HereHolds::Nothing,
        needs: vec![],
        reading,
    };
    for reading in [
        TakeReading::NotChecked,
        clean,
        left,
        unread_clean,
        unread_left,
    ] {
        let mut json = serde_json::to_value(send(reading.clone())).unwrap();
        let read = |v: &serde_json::Value| serde_json::from_value(v.clone());
        assert_eq!(read(&json).ok(), Some(send(reading)));
        json.as_object_mut().unwrap().remove("reading");
        assert!(read(&json).is_err(), "{json}");
    }
}
