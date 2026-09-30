//! What of ps4-abi's abi-core only the session reads (ATL-5.10): the sets of functions
//! ([`sets`]), two versions compared ([`compare`]), the images in the store ([`module_cache`]) and
//! the index of cross-references ([`xrefs`]).

pub mod compare;
pub mod module_cache;
pub mod sets;
pub mod xrefs;
