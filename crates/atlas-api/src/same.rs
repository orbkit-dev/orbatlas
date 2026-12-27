//! ATL-100.7 (decision-31 points 3 and 7): a function shown as the same code as a known one.
//!
//! measured/'s identity kind puts every function of a platform's firmware in its class of the same
//! code, at one of three levels. What a view is told of it is [`SameCode`]: each export of the
//! platform with the same code, its level against this function and, below identical, what
//! differs. A match is evidence, never a name: nothing here names the function, and no edit is
//! offered from it (decision-31 point 3). The same code on the other platform (decision-31 point
//! 7) is read from both platforms' code and never written. It is said in the take across platforms
//! ([`CodeThere`]) and, with its instructions in pairs, by the read a model's client has for it
//! ([`CodePairs`], atl-107.73).

use serde::{Deserialize, Serialize};

use crate::FunctionId;

/// How alike two functions with the same instructions are, best first (the identity kind's
/// levels).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SameLevel {
    /// Every reference names the same thing: the same import, the same export, a function itself
    /// the same, a string of the same text.
    Identical,
    /// Every reference to an import or an export names the same one; the rest (a function nothing
    /// exports, data) is not shown the same.
    SameReferences,
    /// The same instructions; some reference to an import or an export names another.
    SameInstructions,
}

/// What a reference of a function names, as its image says.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SameTarget {
    /// An import: its NID, the library it is imported from, and its name where one is known.
    Import {
        nid: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        library: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// An export of the same image: every NID exported at the address, and a name where one is
    /// known.
    Export {
        nids: Vec<String>,
        address: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// A function nothing exports.
    Function { address: u64 },
    /// A string of a read-only segment.
    String { address: u64 },
    /// Any other address: a global, a table.
    Data { address: u64 },
}

/// A reference that keeps two functions from the level above: the offset of its instruction from
/// the function's start, what it names here (in the function shown) and there (in the other).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SameDifference {
    pub offset: u64,
    pub here: SameTarget,
    pub there: SameTarget,
}

/// One export of the platform with the same code as the function shown.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SameAs {
    /// Its name, where a names file or ps4libdoc gives one for its NID; else none, and its NIDs
    /// say which it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub nids: Vec<String>,
    /// The library measured from its image, where one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<String>,
    /// Its image, by its file's name.
    pub image: String,
    pub address: u64,
    pub level: SameLevel,
    /// Below identical, the references that keep it from the level above.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differs: Vec<SameDifference>,
    /// The function its code view opens, where the project measures its library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opens: Option<FunctionId>,
}

/// The known functions with the same code as a function (decision-31): the exports of the
/// platform's firmware in its class, best level first, and how many other functions of the
/// platform have its instructions. Never a name of its own.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SameCode {
    pub same: Vec<SameAs>,
    /// The other functions of the platform's images with its instructions, not listed: each one
    /// nothing exports, or whose level to this one the measurement does not write.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: u64,
    /// How many distinct NID sets the class's exports are under: more than one, the match is
    /// ambiguous, and it is said so, never chosen between.
    pub nid_sets: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// decision-31 point 7: a function's code on another platform, against this platform's, read from
/// both images when it is asked and never written: its level, or `None` where its instructions are
/// not the same; and below identical, what differs.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodeThere {
    pub level: Option<SameLevel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differs: Vec<SameDifference>,
    /// Every text taken as the same string on both platforms, for a person to see: a table can
    /// begin with bytes that read as one, and nothing past its first NUL is compared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<SameText>,
}

/// A text a function takes the address of on both platforms, taken as the same string: the offset
/// of its instruction from the function's start, and the text's address on each.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SameText {
    pub offset: u64,
    pub here: u64,
    pub there: u64,
    pub text: String,
}

/// atl-107.73: one platform's side of an exported function's code beside the other's: the platform
/// and the firmware its session reads it at, the image as a source names it, and where the function
/// starts, where they are known.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodeSide {
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub firmware: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<String>,
}

/// One instruction as a source of its platform cites it: [`crate::Source::ModelReading`]'s `at`
/// and `insn`, spelled as that platform's listing spells them.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InstructionAt {
    pub at: String,
    pub insn: String,
}

/// The same instruction of the function on both platforms. `differs` where what it refers to is
/// not shown to be the same thing: [`CodeBeside::Paired`]'s `differs` says what each side names.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InstructionPair {
    pub here: InstructionAt,
    pub there: InstructionAt,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub differs: bool,
}

/// What one side's instruction refers to: where it is, what it names, and, where it only takes an
/// address whose bytes read as a text, that text, which need not be a string.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReferenceAt {
    pub at: String,
    pub target: SameTarget,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A reference not shown to be the same on the two platforms.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ReferencePair {
    pub here: ReferenceAt,
    pub there: ReferenceAt,
}

/// How an exported function's code on another platform stands to this platform's.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum CodeBeside {
    /// The same instructions, by [`CodeThere`]'s own comparison: its level, how many instructions
    /// the function has, every reference that differs, every text taken as the same string (its
    /// bytes up to the first NUL alone were compared), and the instructions in pairs, in order.
    /// Fewer pairs than `instructions` where a listing ends before the function does.
    Paired {
        level: SameLevel,
        instructions: u64,
        differs: Vec<ReferencePair>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        texts: Vec<ReferencePair>,
        pairs: Vec<InstructionPair>,
    },
    /// Other instructions: nothing is paired.
    Different,
    /// The other platform's library does not export the function from its base image.
    NotExported { why: String },
    /// The library is not measured on the other platform.
    NotMeasured { why: String },
    /// `platform`'s image is not in the store, or gives no body for the function: the code was not
    /// compared, which says nothing of whether it is the same.
    NotRead { platform: String, why: String },
}

/// atl-107.73: an exported function's code on the session's platform (`here`) beside its code on
/// another the project holds (`there`), read from both images when it is asked, never written.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CodePairs {
    pub function: FunctionId,
    pub here: CodeSide,
    pub there: CodeSide,
    pub code: CodeBeside,
}
