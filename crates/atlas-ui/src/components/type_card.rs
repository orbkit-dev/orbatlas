//! The words of a type's card (ATL-23), which the code view draws with the HoverCard block
//! (ATL-55.7): what kind of structure the Structures view edits it as, a field's head, where it
//! comes from.

use atlas_api::{TypeCard, TypeShape};

/// The kind of structure a card is, where the Structures view edits it (ATL-42): one of the
/// image's annotations/, or an API structure of names/; `None` for any other type.
pub fn editable(card: &TypeCard) -> Option<crate::StructureKind> {
    if !matches!(card.shape, TypeShape::Structure | TypeShape::Union) {
        return None;
    }
    if card.from.contains("annotations/") {
        Some(crate::StructureKind::Image)
    } else if card.from.contains("names/") {
        Some(crate::StructureKind::Api)
    } else {
        None
    }
}

/// The words of a field's line, as the card heads it: `field <name> of <structure>`.
pub fn field_head(name: &str, structure: &str) -> String {
    format!("field {name} of {structure}")
}

/// The words of a card's source line: `from <where>`.
pub fn from_line(from: &str) -> String {
    format!("from {from}")
}
