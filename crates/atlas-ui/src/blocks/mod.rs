//! The redesign's blocks (docs/ui/redesign.md 5.2, 5.4), built from the atoms as the stages
//! reach them: [`Confirmation`] (ATL-55.3: what an edit just did, with Undo) and [`Refused`] (a
//! refusal beside the control that caused it, where the control is no field). Like the atoms they
//! take plain data, draw from [`crate::theme::Tokens`] alone and return what the person did; none
//! applies anything, and none names a type of atlas-api.

pub mod confirmation;
pub mod refused;

pub use confirmation::{Confirmation, ConfirmationTone};
pub use refused::Refused;
