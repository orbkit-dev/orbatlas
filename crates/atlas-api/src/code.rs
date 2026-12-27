//! ATL-2.4, the code view: the listing beside the C, where a call leads, the C after a pending
//! name and type tried, the values of a merged variable, and what a global proposes.

use serde::{Deserialize, Serialize};

/// A read in the selected session's library image, independent of function ownership.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyRange {
    pub library: String,
    pub image: Option<String>,
    pub address: u64,
    /// Default 64, capped at 200 instructions. Mutually exclusive with `end`.
    pub count: Option<u32>,
    /// Exclusive address bound; output remains capped at 200 instructions.
    pub end: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyLine {
    pub address: u64,
    /// The ordinary listing's instruction renderer, suitable for a model-reading quote.
    pub instruction: String,
    /// The measured function containing this instruction; None means outside any function.
    pub function_start: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssemblyListing {
    pub library: String,
    pub image: String,
    pub lines: Vec<AssemblyLine>,
    /// Why the listing stopped, including any limit or following function boundary.
    pub note: String,
    pub next_address: Option<u64>,
}

use crate::{CodeLine, FunctionId, LocalId, SourceLine, Storage};

/// The two readings of a function the code view shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    #[default]
    C,
    Listing,
}

/// A line of the listing: its address, where it has one, and its spans as tokens. A line that
/// leads somewhere (a call, a branch) has it as its one call, and its name token is about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListingLine {
    pub address: Option<u64>,
    pub line: CodeLine,
    /// ATL-59.16: the token of `line` its notes start at: before it the instruction, from it on
    /// what the tool read of it (a comment line is all note); and each note's own text, for the
    /// assembly's "what it does" column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note_at: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// The listing from the person's own image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listing {
    pub function: FunctionId,
    /// Every function NID exported at this start, including aliases, sorted. Empty for an
    /// unexported start. Read from the image, independently of names/ and measured exports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<String>,
    pub lines: Vec<ListingLine>,
    /// Why its code is read-only, for a library nothing measures.
    pub banner: Option<String>,
    /// The image the code is read from, as a reading cites it (`libSceTiny.sprx`, a library
    /// nothing measures its store file's `libSceTinyUnmeasured.sprx`): a line of it cited is read
    /// in this image, whichever library the source is for. `None` for a caller corpus's image,
    /// which its library's id names (`CorpusImage::of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// ATL-59.15: the argument registers passed along and no argument.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passed_along: Vec<PassedAlong>,
}

/// ATL-59.15: an argument register above the count a person settled that the function hands on
/// untouched: the run saw its value reach a call or a syscall unmoved (the measurement's flows,
/// ps4-abi ABI-53), saw no use of it in the function itself (its uses, ABI-46), and no measured
/// floor counts it. Measured on the path the run took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassedAlong {
    /// Its register, `rdx`, and its position, from 0.
    pub register: String,
    pub position: u32,
    /// The count of arguments the person settled.
    pub settled: u32,
    /// The instruction it reaches the callee at, the callee's name, and the callee's argument it
    /// arrives as, from 0.
    pub at: u64,
    pub callee: String,
    pub callee_position: u32,
}

/// Where a call or a branch leads: never gone to by the application; the front end goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Followed {
    /// A function: an export, an import of another library, an unexported start.
    Place {
        function: FunctionId,
        message: String,
    },
    /// A branch's target in the same listing.
    Line { line: usize },
}

/// ATL-103: the function of a library's image an address lies in, as `.eh_frame` bounds it, the
/// way a call to its start is followed: what opens it (an export's NID, else `fn_<start>`), the
/// name it goes by (a person's, a label, else `fn_<start>`), where it starts and where it ends.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionAt {
    pub function: FunctionId,
    pub name: String,
    pub start: u64,
    pub end: u64,
}

/// One value of a variable the decompiler merged from several: the register and usepoint a
/// name for it alone is keyed by, the instructions writing it, the first line printing it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedValue {
    pub variable: String,
    pub storage: Option<Storage>,
    pub writes: Vec<String>,
    pub line: usize,
}

/// ATL-45: a use of a definition or of a range of a stack slot: the instruction, what it is
/// (`sysctlnametomib arg0`, `line 12`, `read (8 bytes)`), and the line of the C it is on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitUse {
    pub at: u64,
    pub what: String,
    pub line: Option<usize>,
}

/// ATL-45: one definition of a register local, from the instructions: the instruction writing it,
/// the register, what defines it, its uses, and the tokens of the C printing it. A split of it is
/// keyed by `key` (the register from its first-use address); `decomp` says whether decomp splits
/// it itself or the display shows the name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitDefinition {
    pub at: u64,
    pub register: String,
    pub what: String,
    pub uses: Vec<SplitUse>,
    pub tokens: Vec<(usize, usize)>,
    pub key: Option<Storage>,
    pub decomp: bool,
    /// The type its uses give it, and why.
    pub inferred: Option<(String, String)>,
    /// The name and the type a person gave it, where they did.
    pub name: Option<String>,
    pub ty: Option<String>,
}

/// ATL-45: one range of a stack slot between redefinitions: its first and last instruction, the
/// type its uses give it and why, its uses and tokens; a person's name and type for it, where
/// they gave one (`saved`: the bounds are the person's, approved).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitRange {
    pub from: u64,
    pub to: u64,
    pub inferred: Option<(String, String)>,
    pub uses: Vec<SplitUse>,
    pub tokens: Vec<(usize, usize)>,
    pub name: Option<String>,
    pub ty: Option<String>,
    pub saved: bool,
}

/// ATL-45: a local's split panel, all from the instruction stream: a register local's
/// definitions with their uses, or a stack slot's ranges and the calls its address is passed to.
/// The person groups them into named variables (several may share one) in one edit,
/// [`crate::Edit::SplitLocal`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitPanel {
    pub local: LocalId,
    /// The local as the C names it.
    pub variable: String,
    pub definitions: Vec<SplitDefinition>,
    pub ranges: Vec<SplitRange>,
    /// A stack slot's address passed to calls: each call.
    pub taken: Vec<SplitUse>,
    /// The tokens of it no definition holds.
    pub unplaced: Vec<(usize, usize)>,
    /// Why nothing could be read, where nothing was.
    pub why: Option<String>,
    /// How the C follows a split of this local, in words.
    pub follows: String,
    /// Why 'Split here' is refused for it, where it is: a stack slot whose address is taken, and
    /// what serves it instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused_here: Option<String>,
    /// The source a split is written with, as one line.
    pub source: Option<SourceLine>,
    /// The types offered.
    pub types: Vec<String>,
}

/// ATL-45: one part of a split: a register value by its key (`range` none), or a range of a stack
/// slot `[from, to]` of `storage`, given a name and a type; an empty name takes it back.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SplitPart {
    pub storage: Storage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<(u64, u64)>,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ty: Option<String>,
}

/// The C with pending names tried and put back. The local form keeps its original wire shape.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TrialAsk {
    Local {
        local: LocalId,
        name: String,
        /// As the C declares it: `uint8_t [16]` for an array.
        ty: String,
    },
    Edits {
        function: FunctionId,
        /// The pending choices, grouped into one batch where several are tried.
        edit: Box<crate::Edit>,
    },
}

impl TrialAsk {
    pub fn function(&self) -> &FunctionId {
        match self {
            Self::Local { local, .. } => &local.function,
            Self::Edits { function, .. } => function,
        }
    }
}

/// A measured access to a range of the image's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    pub address: u64,
    pub offset: u64,
    pub width: Option<u64>,
    /// `read`, `write`, `address`.
    pub access: String,
    /// The function making it, by its name.
    pub function: String,
    pub at: u64,
    /// What the compiler made it, where it did: `stack protector`, a read of the guard by the
    /// stack protector of its function (ATL-24).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// What selecting a global proposes, nothing changed: the range a structure over it covers and
/// where it comes from, and the field the widest access there gives.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalProposal {
    pub address: u64,
    pub start: u64,
    pub size: u64,
    /// The person's structure, a measured candidate range, or the address alone, in words.
    pub from: String,
    pub structure: Option<String>,
    pub offset: u64,
    pub width: Option<u64>,
    pub field: Option<String>,
    pub field_type: Option<String>,
    /// How many accesses to the range were measured, and the first of them.
    pub access_count: usize,
    pub accesses: Vec<Access>,
    /// Every measured access touching the bytes the panel names, `[address, address + width)`:
    /// what is measured of them, apart from the range around them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub here: Vec<Access>,
    /// The source a structure over it is written with, as one line.
    pub source: Option<SourceLine>,
    /// The measured candidate range that holds the address, `[start, end)`, inferred from the
    /// accesses around it (ATL-16); `None` where none does.
    #[serde(default)]
    pub candidate: Option<(u64, u64)>,
    /// The single variable a person laid at the address, in annotations/ (ATL-16).
    #[serde(default)]
    pub variable: Option<Variable>,
    /// The data object exported or imported there (ATL-16), named in names/ by its NID.
    #[serde(default)]
    pub object: Option<DataObject>,
    /// The names what the code does with it proposes (ATL-29), each with its fact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<GlobalName>,
    /// The instance of a structure a person laid there (ATL-40): `structure` is its structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<Instance>,
    /// The structures of the image's annotations/, each a type an instance may be placed of
    /// (ATL-40).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub structures: Vec<StructureType>,
    /// Instructions accessing the global's loaded value, read from the image at runtime.
    /// Offsets and widths are access spans, not a choice of field boundaries (ATL-92).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointer: Vec<GlobalPointerAccess>,
}

/// One access through a global, with the load it follows. Addresses belong to the image.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalPointerAccess {
    pub loaded_at: u64,
    pub function: u64,
    pub at: u64,
    pub offset: i64,
    pub width: u64,
    pub kind: crate::TouchKind,
}

/// The widest access at each offset, when ordinary non-overlapping fields can represent them.
pub fn pointer_fields(accesses: &[GlobalPointerAccess]) -> Result<Vec<(u64, u64)>, &'static str> {
    let mut fields = std::collections::BTreeMap::<u64, u64>::new();
    for a in accesses {
        let offset =
            u64::try_from(a.offset).map_err(|_| "a negative offset needs manual typing")?;
        fields
            .entry(offset)
            .and_modify(|w| *w = (*w).max(a.width))
            .or_insert(a.width);
    }
    let mut end = 0;
    for (&offset, &width) in &fields {
        if offset < end {
            return Err("overlapping accesses need manual typing");
        }
        end = offset
            .checked_add(width)
            .ok_or("an access span is too large")?;
    }
    if fields.is_empty() {
        return Err("no accesses through a loaded pointer");
    }
    Ok(fields.into_iter().collect())
}

/// An instance of a structure laid over the image's data (ATL-40): its own name, its first byte,
/// and how many structures it holds one after the other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    pub at: u64,
    pub count: u64,
}

/// A structure of an image's annotations/ (ATL-40): its name, its size and how many fields it
/// names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureType {
    pub name: String,
    pub size: u64,
    pub fields: usize,
}

/// A name proposed for a global from what the code does with it (ATL-29): the name, the fact it
/// rests on, and the one edit that takes it, sourced by a reading of the image where the fact is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalName {
    pub name: String,
    pub fact: String,
    pub edit: crate::Edit,
}

/// A single variable at an address of the image's data: its name, and its type where given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variable {
    pub name: String,
    pub ty: Option<String>,
}

/// A data object an image exports, or imports from another library (ATL-16): a person names it in
/// names/ by its NID ([`crate::Edit::Object`]), and that name wins over ps4libdoc's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataObject {
    pub nid: String,
    /// An import of another library's, not an export of the image shown, and that library where
    /// the image names it: [`crate::Edit::Object`]'s `library`.
    pub imported: bool,
    pub imported_from: Option<String>,
    /// In bytes, where the export's table says.
    pub size: Option<u64>,
    /// As the C prints it, and its type where a person gave one.
    pub name: String,
    pub ty: Option<String>,
    /// Whether the name is a person's, in names/, and where it comes from, in words.
    pub person: bool,
    pub from: String,
    /// The address a reading of it cites.
    pub reading_at: u64,
    /// What its library's header declares of it (decision-19); `None` for an import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<ObjectHeader>,
}

/// An exported object in its library's header (decision-19): declared `extern`, the line as the
/// header writes it, or left out, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "header", rename_all = "snake_case")]
pub enum ObjectHeader {
    Declared { line: String },
    Out { why: String },
}

/// A type the C of `function` names, by the name the decompiler prints it by (ATL-23).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TypeAt {
    pub function: FunctionId,
    pub name: String,
}

/// What a type is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeShape {
    Union,
    Structure,
    /// A typedef: its chain down to a base type.
    Typedef,
    Enum,
    /// Named, through a pointer, with no size and no field.
    Opaque,
    /// One of the decompiler's own types.
    Base,
    /// Nothing the decompiler was told describes it.
    Unknown,
}

/// A field of a structure, as the decompiler is told it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeField {
    pub name: String,
    pub offset: u64,
    pub size: u64,
    /// Its type as the decompiler is told it, an array's count after it.
    pub ty: String,
    /// The type as its source spells it, where that is not `ty`.
    pub spelled: Option<String>,
    /// The type a click on `ty` opens: its name without pointers and counts. `None` for `void`.
    pub link: Option<String>,
}

/// One step of a typedef's chain: a name and the type it names, in the decompiler's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeStep {
    pub name: String,
    pub to: String,
    /// Where this step comes from.
    pub from: String,
}

/// A value of an enum.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnumValue {
    pub name: String,
    pub value: i64,
    /// The person's note on the value (ATL-85), where its set records one: no source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A type's card: what the decompiler was told it is, and where that came from (ATL-23). A type
/// nothing describes says so ([`TypeShape::Unknown`]) and nothing else.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeCard {
    pub name: String,
    pub shape: TypeShape,
    /// Its size in bytes, where it is known; a typedef's, its base type's.
    pub size: Option<u64>,
    /// A structure's fields, in the order of their offsets.
    pub fields: Vec<TypeField>,
    /// A typedef's chain, this one first, down to `base`.
    pub chain: Vec<TypeStep>,
    /// A typedef's base type, and the type a click on it opens.
    pub base: Option<String>,
    /// An enum's values.
    pub values: Vec<EnumValue>,
    /// Where it comes from: names/, annotations/, a FreeBSD header with its line, a constant set,
    /// the decompiler's own; or, for a type nothing describes, that nothing does.
    pub from: String,
    /// Why an opaque type has no layout, where it is one.
    pub why: Option<String>,
    /// The person's note on it (ATL-85), where it is a constant set that records one: no source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl TypeCard {
    /// The field at `offset` named `name`, where it has one.
    pub fn field(&self, offset: u64, name: &str) -> Option<&TypeField> {
        self.fields
            .iter()
            .find(|f| f.offset == offset && f.name == name)
    }
}

/// The type a click on `ty` opens: its name without qualifiers, pointers and an array's count;
/// `None` for `void`, for nothing and for a function pointer, which names no one type (ATL-23).
pub fn type_link(ty: &str) -> Option<String> {
    if ty.contains('(') {
        return None;
    }
    let base = ty.split('[').next().unwrap_or("").replace('*', " ");
    let base = base
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile" | "struct" | "union" | "enum"))
        .collect::<Vec<_>>()
        .join(" ");
    (!base.is_empty() && base != "void").then_some(base)
}

/// The type a variable typed `ty` holds by value, by its name ([`type_link`]): `None` for a
/// pointer and an array, which are as big as they are whatever they name (a pointer to a
/// structure not defined yet is told the decompiler as one), and for nothing. What a variable's
/// type must be a card of for the decompiler to be told it (owner, 2026-10-16).
pub fn held_type(ty: &str) -> Option<String> {
    let ty = ty.trim();
    if ty.contains('*') || ty.contains('[') {
        return None;
    }
    type_link(ty)
}

/// The structure `ty` is one pointer to, by its name: `X` of `struct X *` and of `X *`; `None`
/// for any other type (owner, 2026-10-16). The rule annotations/ reads a variable's type by
/// (`atlas_choices::annotations::pointed`), which atlas-app's tests hold this one equal to.
pub fn pointed_structure(ty: &str) -> Option<&str> {
    let t = ty.trim().strip_suffix('*')?.trim();
    let t = t.strip_prefix("struct ").map_or(t, str::trim);
    let named = !t.is_empty()
        && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !t.starts_with(|c: char| c.is_ascii_digit());
    named.then_some(t)
}

impl TypeCard {
    /// The decompiler is told nothing that lays it out or sizes it (an unknown type, or one known
    /// only through a pointer): a variable of it is told the decompiler as a word of its size.
    pub fn untold(&self) -> bool {
        matches!(self.shape, TypeShape::Unknown | TypeShape::Opaque)
    }
}

impl TypeCard {
    /// The types the card links to: its fields' types and a typedef's base, once each.
    pub fn links(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let all = self
            .fields
            .iter()
            .filter_map(|f| f.link.clone())
            .chain(self.base.as_deref().and_then(type_link));
        for l in all {
            if !out.contains(&l) {
                out.push(l);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A link is the type's name without what qualifies it; the controls, `void` and an empty
    /// spelling, link nowhere.
    #[test]
    fn a_type_links_to_its_name() {
        assert_eq!(Some("int64_t".to_string()), type_link("int64_t"));
        assert_eq!(Some("char".to_string()), type_link("const char *"));
        assert_eq!(Some("uint1".to_string()), type_link("uint1 [4]"));
        assert_eq!(Some("timespec".to_string()), type_link("struct timespec *"));
        assert_eq!(None, type_link("void *"));
        assert_eq!(None, type_link(""));
    }
}

/// A function's summary card (ATL-30): facts of its code already computed, in sections, nothing
/// guessed; each entry leads to the line of its C it is seen on, or to the function it names.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    /// Readable Itanium spelling for display only; the symbol remains unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub demangled: Option<String>,
    pub function: FunctionId,
    pub sections: Vec<SummarySection>,
    /// ATL-59.11: whether a call site of its image calls it directly; `None` where its image's
    /// instructions could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<crate::DirectCalls>,
    /// ATL-100.7 (decision-31): the known functions with the same code, where the identity kind
    /// measures any; shown, never a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same: Option<crate::SameCode>,
}

/// What a section of the card lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SummaryKind {
    /// The globals it writes, by measured/'s accesses.
    Writes,
    Reads,
    /// The syscalls it reaches through a function measured/ says issues one (ABI-5).
    Syscalls,
    /// The ioctls its C decodes (ABI-165).
    Ioctls,
    Strings,
    /// The calls the compiler put `ud2` after: it may not return.
    NoReturn,
    /// Who reaches it in its image: callers, and functions passing it by its address.
    Reached,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummarySection {
    pub kind: SummaryKind,
    pub title: String,
    pub entries: Vec<SummaryEntry>,
}

/// One fact of the card: what, where it is seen, and where a click on it goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryEntry {
    pub text: String,
    pub detail: String,
    /// The line of the function's C it is seen on.
    pub line: Option<usize>,
    /// The function it names, which a click follows to.
    pub function: Option<FunctionId>,
}

/// A person's prototype of an unexported function (ATL-39): its return type and its parameters,
/// in annotations/, this image only; it reaches no header.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InternalPrototype {
    pub returns: String,
    pub params: Vec<crate::Param>,
}

impl InternalPrototype {
    /// As C declares it, under `name`: `int32_t f(void *fn, int32_t x)`, `void f(void)`.
    pub fn declared(&self, name: &str) -> String {
        let params = if self.params.is_empty() {
            "void".to_string()
        } else {
            self.params
                .iter()
                .map(|p| declared(&p.ty, &p.name))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if self.returns.contains('(') {
            // The list stands with the name, inside the function pointer returned.
            return declared(&self.returns, &format!("{name}({params})"));
        }
        format!("{}({params})", declared(&self.returns, name))
    }
}

/// `name` declared with the type `ty`, as C writes it: `const char *path`, and a pointer to a
/// function or an array around the name, `void *(*start)(void *)`, `xunknown1 (*rows) [32]`. ⚠ How it
/// looks only: atlas-choices reads whether the spelling is a type, and atlas-app's tests hold the
/// two to one place for the name.
pub fn declared(ty: &str, name: &str) -> String {
    let (before, after) = around(ty);
    format!("{before}{name}{after}")
}

/// What [`declared`] writes before a name and after it, for a window that inks the parts apart:
/// `const char *` and nothing, `void *(*` and `)(void *)`.
pub fn around(ty: &str) -> (String, String) {
    let ty = ty.trim();
    let Some(open) = ty.find('(') else {
        let gap = if ty.ends_with('*') { "" } else { " " };
        return (format!("{ty}{gap}"), String::new());
    };
    // The name goes where the brackets before it end: after the stars and their qualifiers.
    let inside = |c: char| "(* ".contains(c) || c.is_ascii_alphanumeric() || c == '_';
    let at = ty[open..]
        .find(|c| !inside(c))
        .map_or(ty.len(), |n| open + n);
    let before = ty[..at].trim_end();
    let gap = if before.ends_with(['*', '(']) {
        ""
    } else {
        " "
    };
    (format!("{before}{gap}"), ty[at..].to_string())
}

/// An unexported function as its Name dialog shows it (ATL-39): what annotations/ gives it, what
/// measured/ says of its parameters, how many sites of its image call it, and the names its
/// code's facts propose, each taken in one edit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Internal {
    /// `fn_<address>` of its library.
    pub function: FunctionId,
    pub address: u64,
    /// Its name in annotations/, where a person gave one.
    pub name: Option<String>,
    pub prototype: Option<InternalPrototype>,
    /// A person's description for reading this image, with the sources backing `doc`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<Description>,
    /// The most parameters measured/ allows it, where it measures a ceiling.
    pub ceiling: Option<u32>,
    /// What measured/ says of its parameters, and what it does not, in words.
    pub measured: String,
    /// How many direct calls and jumps of its image reach it.
    pub callers: usize,
    /// The names proposed, each with its fact and its edit (a [`crate::Edit::Label`]).
    pub names: Vec<GlobalName>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    pub text: String,
    pub sources: Vec<crate::Cited>,
}

/// One instruction-backed search through one global's loaded pointer (ATL-93).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerTarget {
    pub library: String,
    pub global: u64,
    pub name: String,
    pub offset: i64,
}

/// One instruction accessing the selected offset. Loads reaching the same site are grouped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerAccess {
    pub function: FunctionId,
    pub name: String,
    pub at: u64,
    pub width: u64,
    pub kind: crate::TouchKind,
}

#[cfg(test)]
mod pointer_field_tests {
    use super::*;

    /// Removing a wide access narrows the field; adding a conflicting or negative access
    /// prevents automatic creation while leaving the evidence intact.
    #[test]
    fn widest_accesses_form_fields_only_when_the_spans_fit() {
        let access = |offset, width| GlobalPointerAccess {
            loaded_at: 0x1000,
            function: 0x1000,
            at: 0x1007,
            offset,
            width,
            kind: crate::TouchKind::Read,
        };
        let mut evidence = vec![access(0x18, 4), access(0x18, 8), access(0x28, 1)];
        assert_eq!(Ok(vec![(0x18, 8), (0x28, 1)]), pointer_fields(&evidence));
        evidence.remove(1);
        assert_eq!(Ok(vec![(0x18, 4), (0x28, 1)]), pointer_fields(&evidence));
        evidence.push(access(0x1a, 8));
        assert_eq!(
            Err("overlapping accesses need manual typing"),
            pointer_fields(&evidence)
        );
        assert_eq!(3, evidence.len());
        evidence.pop();
        evidence.push(access(-8, 4));
        assert_eq!(
            Err("a negative offset needs manual typing"),
            pointer_fields(&evidence)
        );
        assert!(pointer_fields(&[]).is_err());
    }
}
