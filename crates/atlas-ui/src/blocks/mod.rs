//! The redesign's blocks (docs/ui/redesign.md 5.2, 5.4), built from the atoms as the stages
//! reach them: [`Confirmation`] (ATL-55.3: what an edit just did, with Undo) and [`Refused`] (a
//! refusal beside the control that caused it, where the control is no field); ATL-55.4's
//! [`StepCard`] (the one next step), [`StepList`] (every step, a click jumps to it) and
//! [`ResultPanel`] (what the generator writes now, changed lines marked); ATL-55.5's [`Shell`]
//! (the top bar and the four fixed columns, the queue folding to its rail). Like the atoms they
//! take plain data, draw from [`crate::theme::Tokens`] alone and return what the person did; none
//! applies anything, and none names a type of atlas-api.

pub mod confirmation;
pub mod refused;
pub mod result_panel;
pub mod shell;
pub mod step_card;
pub mod step_list;

pub use confirmation::{Confirmation, ConfirmationTone};
pub use refused::Refused;
pub use result_panel::{ResultPanel, Status};
pub use shell::{Columns, Queue, Shell, ShellAction, ShellOutput};
pub use step_card::{StepCard, StepCardAction};
pub use step_list::{RowState, StepList, StepRow};
