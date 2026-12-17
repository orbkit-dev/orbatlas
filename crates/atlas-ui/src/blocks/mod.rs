//! The redesign's blocks (docs/ui/redesign.md 5.2, 5.4), built from the atoms as the stages
//! reach them: [`Confirmation`] (ATL-55.3: what an edit just did, with Undo) and [`Refused`] (a
//! refusal beside the control that caused it, where the control is no field); ATL-55.4's
//! [`StepCard`] (the one next step), [`StepList`] (every step, a click jumps to it) and
//! [`ResultPanel`] (what the generator writes now, changed lines marked); ATL-55.5's [`Shell`]
//! (the top bar and the four fixed columns, the queue folding to its rail); ATL-55.6's [`Queue`]
//! (the groups of a workspace's queue, each row with what is left of it, its scope and search);
//! ATL-55.7's [`CodeView`] (the code, its lines marked, returning what the pointer did),
//! [`TokenMenu`] (a token's menu in fixed groups), [`HoverCard`] and [`EditPanel`] (the panel that
//! names or types something of the code, in the floating panel); ATL-55.8's [`ManualPage`]
//! (the manual page section by section, filled in place) and [`FreebsdPage`] (FreeBSD's page on
//! demand, or the ways on where none matches); ATL-55.10's [`JobRow`] (a long job in the row it
//! belongs to), [`TallyTable`] (sets and libraries counted), [`InfoCard`] (where something
//! stands and the one thing to do), [`ItemList`] (what a file or a pull request holds),
//! [`FileView`] (a generated file whole), [`CheckList`] (a review's checks) and [`DialogCard`] (a
//! project's dialogs, in the place of their column); ATL-55.11's [`CommandPalette`] (the one box
//! that finds anything), [`ShortcutSheet`] (the keys, and where the old menus went),
//! [`UnsavedList`] and [`AskCard`] (board `Saving`), [`CodeCompare`] and [`CompareList`] (board
//! `Firmware`); [`Prose`] (a manual page's text with the structure mandoc gives it); ATL-55.14's [`SourcePanel`]
//! (board `Source`: "How do you know?", in the floating panel); [`FloatingPanel`] (owner,
//! 2026-10-15: the one window, over every view, every panel that edits is drawn in). Like the
//! atoms they take plain data, draw from [`crate::theme::Tokens`] alone and return what the person
//! did; none applies anything, and none names a type of atlas-api.

pub mod byte_map;
pub mod check_list;
pub mod choice_cards;
pub mod choice_table;
pub mod code_compare;
pub mod code_view;
pub mod compare_list;
pub mod confirmation;
pub mod dialog_card;
pub mod edit_panel;
pub mod evidence;
pub mod field_table;
pub mod file_view;
pub mod firmware_pick;
pub mod floating;
pub mod freebsd_page;
pub mod hover_card;
pub mod info_card;
pub mod item_list;
pub mod job_row;
pub mod manual_page;
pub mod palette;
pub mod prose;
pub mod queue;
pub mod reading_list;
pub mod refused;
pub mod result_panel;
pub mod saving;
pub mod shell;
pub mod shortcut_sheet;
pub mod source_panel;
pub mod step_card;
pub mod step_list;
pub mod tally_table;
pub mod text_area;
pub mod token_menu;

pub use byte_map::{ByteAction, ByteCell, ByteMap, CellMark};
pub use check_list::{CheckList, CheckRow};
pub use choice_cards::{CardField, ChoiceAction, ChoiceCard, ChoiceCards};
pub use code_compare::{CodeCompare, CompareLine};
pub use code_view::{CodeOutput, CodeToken, CodeView, FindAction, FindBar, Notes, RowKind};
pub use compare_list::{CompareList, CompareRow};
pub use confirmation::{Confirmation, ConfirmationTone};
pub use dialog_card::DialogCard;
pub use edit_panel::{EditPanel, PanelAction, PanelField, PanelPart, SourceRow};
pub use evidence::{EvidenceColumn, EvidenceItem};
pub use field_table::{FieldRow, FieldTable, RowMark, TableAction};
pub use file_view::{FileLine, FileView};
pub use firmware_pick::{FirmwarePick, PickAction, PlatformPick, PlatformPicked};
pub use floating::{FloatingOutput, FloatingPanel};
pub use freebsd_page::{FreebsdAction, FreebsdPage, FreebsdState, PageRow};
pub use hover_card::{CardRow, CardState, HoverAction, HoverCard};
pub use info_card::{CardLook, CardOutput, CardPart, InfoCard};
pub use item_list::{ItemList, ListItem, ListSection};
pub use job_row::{JobRow, RowLook, RowOutput};
pub use manual_page::{ManualAction, ManualPage};
pub use palette::{CommandPalette, PaletteOutput, PaletteRow, PaletteSection};
pub use prose::Prose;
pub use queue::{Queue, QueueAction, QueueGroup, QueueRow, QueueScope, RowTone};
pub use refused::Refused;
pub use result_panel::{ResultPanel, Status};
pub use saving::{
    AskButton, AskCard, AskLine, AskLook, AskOutput, UnsavedAction, UnsavedItem, UnsavedList,
};
pub use shell::{Columns, QueueColumn, Shell, ShellAction, ShellOutput};
pub use shortcut_sheet::ShortcutSheet;
pub use source_panel::{
    BackBox, Record, SourceAction, SourceField, SourceLevel, SourceOption, SourcePanel,
    SourceRowItem,
};
pub use step_card::{Side, SideTake, SideTaken, StepCard, StepCardAction};
pub use step_list::{RowState, StepList, StepRow};
pub use tally_table::{CountRow, TallyTable};
pub use text_area::TextArea;
pub use token_menu::{Chosen, MenuAside, MenuGroup, TokenMenu};
