//! Temporary image gates shared by the real and recorded API implementations. Keep nested
//! identities intact until their resolvers support an explicit image.

use crate::{BindTarget, Edit, EditTrial, FormFor, Refusal, TrialAsk, TrialOf};

impl BindTarget {
    /// Refuse explicit images before resolving a constant binding's function.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        match self {
            Self::Param { function, .. } | Self::Returns { function } => {
                function.require_base_image()
            }
            Self::Type { .. } | Self::Field { .. } | Self::LibcParam { .. } => Ok(()),
        }
    }
}

impl EditTrial {
    /// Refuse explicit images in the trial's subject and every pending edit.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        if let TrialOf::Code { function } = &self.of {
            function.require_base_image()?;
        }
        self.edits.iter().try_for_each(Edit::require_base_image)
    }
}

impl FormFor {
    /// Refuse explicit images before a source form resolves its function in the base image.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        match self {
            Self::Part { function, .. }
            | Self::Label { function, .. }
            | Self::Global { function, .. }
            | Self::GlobalField { function, .. }
            | Self::OwnValue { function } => function.require_base_image(),
            Self::Local { local, .. } => local.function.require_base_image(),
            Self::Structure { .. }
            | Self::Field { .. }
            | Self::ConstantValue { .. }
            | Self::Binding { .. } => Ok(()),
        }
    }
}

impl TrialAsk {
    /// Refuse explicit images in both the code being previewed and its pending edits.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        self.function().require_base_image()?;
        match self {
            Self::Local { .. } => Ok(()),
            Self::Edits { edit, .. } => edit.require_base_image(),
        }
    }
}

impl Edit {
    /// Refuse explicit images before commands and previews lower identities to base-image
    /// requests. Every batch member and constant binding is checked independently.
    pub fn require_base_image(&self) -> Result<(), Refusal> {
        match self {
            Self::Batch { edits } => edits.iter().try_for_each(Self::require_base_image),
            Self::Local(local) => local.local.function.require_base_image(),
            Self::ReadingOpen { function, .. }
            | Self::FunctionName { function, .. }
            | Self::Param { function, .. }
            | Self::Returns { function, .. }
            | Self::Doc { function, .. }
            | Self::ReturnsDoc { function, .. }
            | Self::Error { function, .. }
            | Self::ErrorName { function, .. }
            | Self::FreebsdPage { function, .. }
            | Self::Arity { function, .. }
            | Self::Variadic { function, .. }
            | Self::NoArguments { function }
            | Self::Carry { function, .. }
            | Self::Paragraph { function, .. }
            | Self::Value { function, .. }
            | Self::SplitLocal { function, .. }
            | Self::ImageStructure { function, .. }
            | Self::Label { function, .. }
            | Self::Global { function, .. }
            | Self::GlobalScalar { function, .. }
            | Self::GlobalVariable { function, .. }
            | Self::Object { function, .. }
            | Self::GlobalInstance { function, .. }
            | Self::GlobalField { function, .. }
            | Self::Restructure { function, .. }
            | Self::SeeAlso { function, .. }
            | Self::Ready { function, .. }
            | Self::Note { function, .. }
            | Self::TakeSuggestion { function, .. }
            | Self::AcceptFlow { function, .. }
            | Self::MergeRanges { function, .. }
            | Self::Take { function, .. }
            | Self::TakeThere { function, .. } => function.require_base_image(),
            Self::ConstantBind { target, .. } | Self::ConstantUnbind { target, .. } => {
                target.require_base_image()
            }
            Self::ConstantMake { bind, .. } => {
                bind.as_ref().map_or(Ok(()), BindTarget::require_base_image)
            }
            Self::ConstantOwn { of, bind, .. } => {
                if let Some(of) = of {
                    of.function().require_base_image()?;
                }
                bind.as_ref().map_or(Ok(()), BindTarget::require_base_image)
            }
            Self::Structure { .. }
            | Self::Field { .. }
            | Self::Split { .. }
            | Self::Merge { .. }
            | Self::ConstantValue { .. }
            | Self::ConstantNew { .. }
            | Self::ConstantKind { .. }
            | Self::ConstantBase { .. }
            | Self::ConstantFrom { .. }
            | Self::ConstantRemoveValue { .. }
            | Self::ConstantRemove { .. }
            | Self::ConstantRename { .. }
            | Self::BindStructure { .. }
            | Self::AddField { .. }
            | Self::Opaque { .. }
            | Self::StructureSize { .. }
            | Self::StructureReady { .. }
            | Self::StructureUnsure { .. }
            | Self::RemoveField { .. }
            | Self::TakeFreebsd { .. }
            | Self::MoveToStructures { .. }
            | Self::Save { .. }
            | Self::Undo
            | Self::Redo
            | Self::Discard => Ok(()),
        }
    }
}
