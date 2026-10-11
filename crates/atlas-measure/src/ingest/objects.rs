// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The data objects a library exports (ATL-59.24, decision-19): each by its NID, its address and,
//! where the image's symbol table gives one, its size, which is what lets a header declare it
//! `extern`. Nothing is run: the table is read as the exports are.

use super::*;

const TASK_OBJECTS: &str = "ATL-59.24";
const M_OBJECT_SIZE: &str = "st_size of the export's symbol in the image's dynamic symbol table \
    (atlas-image's SCE tables), the size the linker recorded for the object";
const A_OBJECT_SIZE: &str = "the linker's word for it, which the toolchain writes from the \
    object's definition: nothing here reads or runs the object, so a symbol given a size other \
    than its definition's would not be told apart";
const NE_OBJECT_SIZE: &str = "the symbol table gives the export st_size 0: its size is not \
    established, and nothing else here measures it";
const NE_OBJECT_TYPE: &str = "a size, not a type: what the bytes hold is a person's choice in \
    names/";

/// The `objects` record of `library`'s exports in `image`, by NID, or `None` where it exports no
/// data object.
pub(super) fn objects_record(image: &SceImage, library: &str) -> Option<Value> {
    let mut out = Map::new();
    for e in image
        .exports
        .iter()
        .filter(|e| !e.is_function && e.library == library)
    {
        let mut record = Map::new();
        record.insert("address".into(), json!(format!("{:#x}", e.address)));
        let mut ne = Map::new();
        ne.insert("type".into(), json!(NE_OBJECT_TYPE));
        if e.size > 0 {
            record.insert(
                "size".into(),
                json!({"bytes": e.size, "method": M_OBJECT_SIZE, "assumes": A_OBJECT_SIZE,
                       "task": TASK_OBJECTS}),
            );
        } else {
            ne.insert("size".into(), json!(NE_OBJECT_SIZE));
        }
        record.insert("not_established".into(), Value::Object(ne));
        out.insert(e.nid.clone(), Value::Object(record));
    }
    (!out.is_empty()).then_some(Value::Object(out))
}
