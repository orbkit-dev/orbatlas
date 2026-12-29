//! ATL-59.10–59.12: cross-references of a library's code. What touches a global (B10), whether
//! any call site of the image calls a function directly (B11), and the C of every function of a
//! library searched (B12). Each is a fact read from the code, with what it was read by; where the
//! analysis cannot classify what it saw, it says so and never guesses.

use serde::{Deserialize, Serialize};

use crate::{FunctionC, FunctionId};

/// Maximum number of measured data accesses in one answer.
pub const MAX_DATA_XREFS: usize = 1000;
pub const DEFAULT_DATA_XREFS: usize = 100;

/// Global accesses overlapping `[address, address + size)` in the selected session's image.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DataXrefsAsk {
    pub library: String,
    pub image: Option<String>,
    pub address: u64,
    pub size: u64,
    pub limit: usize,
}

impl DataXrefsAsk {
    /// Validate the explicit range and bound, returning the exclusive end.
    pub fn end(&self) -> Result<u64, crate::Refusal> {
        let refuse = |field: &str, why: &str| crate::Refusal::Refused {
            field: Some(field.into()),
            why: why.into(),
        };
        if self.size == 0 {
            return Err(refuse("size", "size must be positive"));
        }
        if !(1..=MAX_DATA_XREFS).contains(&self.limit) {
            return Err(refuse("limit", "limit must be between 1 and 1000"));
        }
        self.address
            .checked_add(self.size)
            .ok_or_else(|| refuse("size", "address + size exceeds the u64 address range"))
    }
}

/// The function recorded for an access, named by the same path as Module state.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataXrefFunction {
    pub function: FunctionId,
    pub start: u64,
    pub name: String,
}

/// One measured instruction. A missing function means the measurement records no containing
/// function; no function is invented. Width and kind retain only the recorded facts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataXref {
    pub function: Option<DataXrefFunction>,
    #[serde(flatten)]
    pub access: Touch,
}

/// Bounded global-access evidence, from the measurement, without decoding the image again.
/// `total` counts all overlapping accesses, before applying the limit, ordered by instruction
/// address then data address. Missing measurements refuse rather than claim an empty scan.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataXrefs {
    pub library: String,
    pub platform: String,
    pub firmware: String,
    pub image: String,
    pub start: u64,
    pub end: u64,
    pub total: usize,
    pub accesses: Vec<DataXref>,
    /// The scan's method, assumptions, undecoded functions and any missing facts or truncation.
    pub notes: Vec<String>,
}

/// ATL-59.11: whether the instructions of its image call a function directly: a `call` or a `jmp`
/// to its first byte, from the image's code decoded linearly and from the instructions of every
/// function the image lists. An indirect call (through a register or memory) is not seen here, so
/// `NotCalled` says only that no direct one is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "calls", rename_all = "snake_case")]
pub enum DirectCalls {
    /// `sites` direct calls and jumps of its image reach it.
    Called { sites: usize },
    /// No direct call or jump of its image reaches it; `passed` places of its code pass its
    /// address to a call (ATL-25), the way it may be reached instead.
    NotCalled { passed: usize },
}

/// ATL-59.10: what one instruction does at a global, as measured/'s globals scan (ps4-abi
/// ABI-152) classifies it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TouchKind {
    Read,
    Write,
    /// One instruction both reads and writes it (`add [g], 1`, `lock xadd`).
    ReadWrite,
    /// Its address is taken (`lea`): nothing read or written through it there.
    Address,
    /// An access measured/ records with a kind this API has no word for, as it says it: never
    /// read as one of the others.
    Unclassified {
        measured: String,
    },
}

impl TouchKind {
    /// The kind measured/ writes (`read`, `write`, `read-write`, `address`), any other kept as it
    /// is, unclassified.
    pub fn of_measured(kind: &str) -> TouchKind {
        match kind {
            "read" => TouchKind::Read,
            "write" => TouchKind::Write,
            "read-write" => TouchKind::ReadWrite,
            "address" => TouchKind::Address,
            other => TouchKind::Unclassified {
                measured: other.to_string(),
            },
        }
    }
}

/// One access to the global: the instruction, the address it begins at, how many bytes (none for
/// an address taken), what it does, and what the compiler made it where it did (`stack
/// protector`, ATL-24).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touch {
    pub at: u64,
    pub address: u64,
    pub width: Option<u64>,
    pub kind: TouchKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}

/// One function that touches the global: by identity, as the code view names it, and each of its
/// accesses in address order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Toucher {
    pub function: FunctionId,
    pub name: String,
    pub touches: Vec<Touch>,
}

/// What the bytes looked at are.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "extent", rename_all = "snake_case")]
pub enum Extent {
    /// The variable, or the instance of a structure, a person laid there (`name`).
    Laid { name: String },
    /// No one laid anything there: the bytes the widest access beginning at the address covers,
    /// else the address alone.
    Accessed,
}

/// ATL-59.10 (board `Menus`, "Show every function that touches it"): every function of a library
/// whose code touches a global, from measured/'s globals scan of `image`. ⚠ The scan sees an
/// address its instructions name (RIP-relative, through a slot the relocations fill, or set by an
/// `lea`); an address computed any other way is not seen, so a function absent here may still
/// touch it. `undecoded` are the functions the scan could not decode whole.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Touches {
    /// The address the code names.
    pub address: u64,
    /// The bytes looked at, `[start, end)`, and what they are.
    pub start: u64,
    pub end: u64,
    pub extent: Extent,
    pub functions: Vec<Toucher>,
    /// The module the accesses were read from: `libSceTiny.sprx`.
    pub image: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub undecoded: Vec<FunctionId>,
    /// The scan's record does not say which functions it could not decode, so an empty
    /// `undecoded` says nothing: a scan that found no access is recorded so.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undecoded_unknown: bool,
}

impl Touches {
    /// How many accesses it lists.
    pub fn count(&self) -> usize {
        self.functions.iter().map(|f| f.touches.len()).sum()
    }
}

/// ATL-59.12: a search of the C of every function of a library: the text, matched as the code
/// view's Find matches it ([`finds`]).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FindAsk {
    pub library: String,
    pub text: String,
}

/// Whether Find finds `query` in a token's `text`: the query trimmed, in any case (board
/// `CodePanel`). The one test of a match: the code view's Find in one function and the search of
/// a library both ask it.
pub fn finds(query: &str, text: &str) -> bool {
    let q = query.trim().to_lowercase();
    !q.is_empty() && text.to_lowercase().contains(&q)
}

/// The tokens of `c` Find finds `query` in, by line and token, the lines its folds hide (code the
/// compiler added, ATL-24) left out as the code view leaves them out.
pub fn found_in(c: &FunctionC, query: &str) -> Vec<(usize, usize)> {
    c.lines
        .iter()
        .enumerate()
        .filter(|(i, _)| !c.folds.iter().any(|f| f.hides(*i)))
        .flat_map(|(i, l)| {
            l.tokens
                .iter()
                .enumerate()
                .filter(|(_, t)| finds(query, &t.text))
                .map(move |(j, _)| (i, j))
        })
        .collect()
}

/// One line of a function's C that holds a match: its number in the C, its text, and the tokens
/// matched.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundLine {
    pub line: usize,
    pub text: String,
    pub tokens: Vec<usize>,
}

/// One function whose C holds a match.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundIn {
    pub function: FunctionId,
    pub name: String,
    pub lines: Vec<FoundLine>,
}

/// A library searched: every function whose C holds a match, in address order; how many
/// functions were searched; and those whose C could not be read, which were not searched (why is
/// the decompiler's, precise).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryFound {
    pub ask: FindAsk,
    pub functions: Vec<FoundIn>,
    pub searched: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<(FunctionId, String)>,
}

impl LibraryFound {
    /// How many matches it found.
    pub fn count(&self) -> usize {
        self.functions
            .iter()
            .flat_map(|f| &f.lines)
            .map(|l| l.tokens.len())
            .sum()
    }

    /// The matches of `c` as a search lists them: each line with a match, its text and tokens.
    pub fn lines_of(c: &FunctionC, query: &str) -> Vec<FoundLine> {
        let mut out: Vec<FoundLine> = Vec::new();
        for (i, j) in found_in(c, query) {
            match out.last_mut() {
                Some(l) if l.line == i => l.tokens.push(j),
                _ => out.push(FoundLine {
                    line: i,
                    text: c.lines[i]
                        .tokens
                        .iter()
                        .map(|t| t.text.as_str())
                        .collect::<String>()
                        .trim()
                        .to_string(),
                    tokens: vec![j],
                }),
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CodeLine, Fold, Token, TokenKind};

    fn line(words: &[&str]) -> CodeLine {
        CodeLine {
            tokens: words
                .iter()
                .map(|w| Token {
                    text: (*w).to_string(),
                    kind: TokenKind::Variable,
                    said: None,
                    subject: None,
                    value: None,
                })
                .collect(),
            calls: Vec::new(),
            addresses: Vec::new(),
        }
    }

    /// The query is trimmed and matched in any case; the controls: an empty query finds nothing,
    /// and a token without it is not found.
    #[test]
    fn find_matches_a_token_in_any_case() {
        assert!(finds(" ivar2 ", "iVar2"));
        assert!(finds("Var", "iVar2"));
        assert!(!finds("", "iVar2"));
        assert!(!finds("   ", "iVar2"));
        assert!(!finds("uVar", "iVar2"));
    }

    /// A match on a line a fold hides is left out, as the code view leaves the line out; the
    /// control, the same C with no fold, finds it.
    #[test]
    fn a_folded_line_holds_no_match() {
        let mut c = FunctionC {
            function: FunctionId::base("libSceTiny", "fn_10"),
            name: "fn_10".into(),
            address: 0x10,
            said: None,
            lines: vec![
                line(&["x", " = ", "guard"]),
                line(&["guard", "(", "guard", ")"]),
            ],
            warnings: Vec::new(),
            banner: None,
            image: None,
            values: Vec::new(),
            folds: Vec::new(),
        };
        assert_eq!(vec![(0, 2), (1, 0), (1, 2)], found_in(&c, "GUARD"));
        let found = LibraryFound::lines_of(&c, "guard");
        assert_eq!(2, found.len());
        assert_eq!("guard(guard)", found[1].text);
        assert_eq!(vec![0, 2], found[1].tokens);
        c.folds.push(Fold {
            what: "stack protector".into(),
            line: line(&["…"]),
            at: 1,
            hidden: vec![1],
            dedent: Vec::new(),
            by: 0,
            slot: None,
            role: String::new(),
        });
        assert_eq!(vec![(0, 2)], found_in(&c, "guard"));
    }

    /// measured/'s four kinds are read as theirs; any other is kept unclassified, never read as
    /// one of them.
    #[test]
    fn an_access_kind_measured_does_not_name_stays_unclassified() {
        assert_eq!(TouchKind::Read, TouchKind::of_measured("read"));
        assert_eq!(TouchKind::Write, TouchKind::of_measured("write"));
        assert_eq!(TouchKind::ReadWrite, TouchKind::of_measured("read-write"));
        assert_eq!(TouchKind::Address, TouchKind::of_measured("address"));
        assert_eq!(
            TouchKind::Unclassified {
                measured: "prefetch".into()
            },
            TouchKind::of_measured("prefetch")
        );
        assert_eq!(
            TouchKind::Unclassified {
                measured: String::new()
            },
            TouchKind::of_measured("")
        );
    }
}
