//! The redesign's blocks (docs/ui/redesign.md 5.2, 5.4), built from the atoms as the stages
//! reach them: [`Confirmation`] (ATL-55.3: what an edit just did, with Undo) and [`Refused`] (a
//! refusal beside the control that caused it, where the control is no field); ATL-55.4's
//! [`StepCard`] (the one next step), [`StepList`] (every step, a click jumps to it) and
//! [`ResultPanel`] (what the generator writes now, changed lines marked); ATL-55.5's [`Shell`]
//! (the top bar and the four fixed columns, the queue folding to its rail); ATL-55.6's [`Queue`]
//! (the groups of a workspace's queue, each row with what is left of it, its scope and search);
//! ATL-55.7's [`CodeView`] (the code, its lines marked, returning what the pointer did),
//! [`TokenMenu`] (a token's menu in fixed groups), [`HoverCard`] and [`EditPanel`] (the panel that
//! names or types something of the code, in the evidence column's place); ATL-55.8's [`ManualPage`]
//! (the manual page section by section, filled in place) and [`FreebsdPage`] (FreeBSD's page on
//! demand, or the ways on where none matches). Like the atoms they
//! take plain data, draw from [`crate::theme::Tokens`] alone and return what the person did; none
//! applies anything, and none names a type of atlas-api.

pub mod byte_map;
pub mod choice_cards;
pub mod code_view;
pub mod confirmation;
pub mod edit_panel;
pub mod evidence;
pub mod field_table;
pub mod freebsd_page;
pub mod hover_card;
pub mod manual_page;
pub mod queue;
pub mod refused;
pub mod result_panel;
pub mod shell;
pub mod step_card;
pub mod step_list;
pub mod token_menu;

pub use byte_map::{ByteAction, ByteCell, ByteMap, CellMark};
pub use choice_cards::{CardField, ChoiceAction, ChoiceCard, ChoiceCards};
pub use code_view::{CodeOutput, CodeToken, CodeView, FindAction, FindBar, RowKind};
pub use confirmation::{Confirmation, ConfirmationTone};
pub use edit_panel::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
pub use evidence::{EvidenceColumn, EvidenceItem};
pub use field_table::{FieldRow, FieldTable, RowMark, TableAction};
pub use freebsd_page::{FreebsdAction, FreebsdPage, FreebsdState, PageRow};
pub use hover_card::{CardRow, CardState, HoverAction, HoverCard};
pub use manual_page::{ManualAction, ManualPage};
pub use queue::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
pub use refused::Refused;
pub use result_panel::{ResultPanel, Status};
pub use shell::{Columns, QueueColumn, Shell, ShellAction, ShellOutput};
pub use step_card::{StepCard, StepCardAction};
pub use step_list::{RowState, StepList, StepRow};
pub use token_menu::{Chosen, MenuAside, MenuGroup, TokenMenu};
