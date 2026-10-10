//! What the Structures, Constants and Module state views share (ATL-2.5, ATL-55.9): one edit
//! made against the revision now, the library they show and the function its image is selected
//! by.

use atlas_api::{Applied, Atlas, Command, Edit, FunctionId, Refusal};

use crate::Selection;

/// One edit made against the revision now.
pub fn send(atlas: &mut dyn Atlas, edit: Edit) -> Result<Applied, Refusal> {
    let against = atlas.revision();
    atlas.command(Command { against, edit })
}

/// The library the views show: the selected function's, else the first function's.
pub fn library(atlas: &dyn Atlas, sel: &Selection) -> Option<String> {
    sel.function
        .as_ref()
        .map(|f| f.library.clone())
        .or_else(|| atlas.functions().first().map(|(f, _)| f.library.clone()))
}

/// The function an edit of the library's module state selects its image by: any export of it.
pub(crate) fn image_of(atlas: &dyn Atlas, library: &str) -> Option<FunctionId> {
    atlas
        .functions()
        .into_iter()
        .map(|(f, _)| f)
        .find(|f| f.library == library)
}
