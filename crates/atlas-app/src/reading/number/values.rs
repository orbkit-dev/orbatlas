// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a register or a word of the stack holds while the instructions around a cited one are
//! followed: a few numbers, what the function was given and the arithmetic done on it, or an
//! element of a table. Anything else is [`Kind::Unknown`].

/// The most numbers that one value is followed as.
const MOST: usize = 16;

/// The bits of `bytes` bytes.
pub(super) fn low(bytes: usize) -> u64 {
    match bytes {
        0..=7 => (1 << (8 * bytes)) - 1,
        _ => u64::MAX,
    }
}

/// Where a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// The integer argument of this place, from 0.
    Argument(u8),
    /// The argument passed on the stack at this place, from 0.
    Word(u8),
    /// What lies at this offset of what the integer argument points to.
    Pointed(u8, i64),
    /// What the call at this address returned.
    Returned(u64),
}

/// `(((source & kept) >> shift) + add) & mask`, and above `mask` the sign of it where it is carried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Given {
    pub source: Source,
    pub kept: u64,
    pub shift: u32,
    pub add: u64,
    pub mask: u64,
    /// Up to how many bytes the top bit of `mask` is carried; 0 where zeros are above.
    pub carried: usize,
}

impl Given {
    fn folded(mut self) -> Given {
        if self.add == 0 {
            self.kept &= self.mask.checked_shl(self.shift).unwrap_or(0);
        }
        self
    }

    /// Some bits of one source on one way and others on the other way: what is in both is the same
    /// on each. Whole bytes may be a number with its sign, and are not taken for that.
    fn beside(&self, other: &Given) -> Option<Given> {
        let (a, b) = (self.folded(), other.folded());
        let plain = |g: &Given| g.shift == 0 && g.add == 0;
        let kept = a.kept & b.kept;
        let bytes = [low(1), low(2)].contains(&kept);
        (a.source == b.source && plain(&a) && plain(&b) && !bytes).then_some(Given {
            kept,
            mask: a.mask | b.mask,
            carried: 0,
            ..a
        })
    }

    /// What it is where the source is `value`.
    pub fn of(&self, value: u64) -> u64 {
        let own = ((value & self.kept) >> self.shift).wrapping_add(self.add) & self.mask;
        let sign = self.mask & !(self.mask >> 1);
        match own & sign {
            0 => own,
            _ => own | low(self.carried) & !self.mask,
        }
    }

    /// Its bits of `mask`. The sign goes on where whole bytes that have all of it are left.
    fn masked(self, mask: u64) -> Given {
        let bytes = (1..=8).find(|bytes| mask == low(*bytes));
        let all = self.mask & !mask == 0;
        Given {
            mask: self.mask & mask,
            carried: bytes
                .filter(|_| all)
                .map_or(0, |bytes| self.carried.min(bytes)),
            ..self
        }
        .folded()
    }

    /// The bits of the source that the low `bytes` bytes of it depend on.
    pub fn seen(&self, bytes: usize) -> u64 {
        let mask = match self.add {
            0 => self.mask & low(bytes),
            _ => low(bytes),
        };
        self.kept & mask.checked_shl(self.shift).unwrap_or(0)
    }
}

/// An element of a table: `table + scale * index`, or the one at `table`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Element {
    pub table: u64,
    pub scale: u64,
    pub width: usize,
    pub index: Option<Box<Held>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    Unknown,
    /// Different things that the function was given, by the way the code took: no more is known.
    Mixed,
    /// One of these, in order.
    Numbers(Vec<u64>),
    Given(Given),
    /// An address of the stack, from the stack pointer at the entry of the function that is used.
    Frame(i64),
    Image(u64),
    Element(Element),
}

/// What a value still is of what the cited instruction made: its low `bytes` bytes, their sign
/// carried up to `carried` bytes, and zeros above.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Kept {
    pub bytes: usize,
    pub carried: usize,
}

impl Kept {
    pub fn whole(bytes: usize) -> Kept {
        Kept {
            bytes,
            carried: bytes,
        }
    }

    /// What it is where `number` was made.
    pub fn of(&self, number: u64) -> u64 {
        let own = number & low(self.bytes);
        let sign = self.carried > self.bytes && own >> (8 * self.bytes - 1) == 1;
        match sign {
            true => own | low(self.carried) & !low(self.bytes),
            false => own,
        }
    }

    fn cut(self, bytes: usize) -> Kept {
        match bytes <= self.bytes {
            true => Kept::whole(bytes),
            false => Kept {
                carried: self.carried.min(bytes),
                ..self
            },
        }
    }
}

/// The greatest that an unsigned compare leaves a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Most {
    pub number: u64,
    /// Where the code goes for any other.
    pub other: u64,
    /// The low bytes that were compared; `None` where the value is no more than they.
    pub bytes: Option<usize>,
    /// The jump that goes there, where it is one.
    pub jump: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Held {
    pub kind: Kind,
    /// How many low bytes of the register it is.
    pub bytes: usize,
    pub most: Option<Most>,
    /// Whether it may be what the cited instruction made, or made of that.
    pub cited: bool,
    /// What of that it still is, where nothing but its width was changed.
    pub kept: Option<Kept>,
}

impl From<Kind> for Held {
    fn from(kind: Kind) -> Held {
        Held {
            kind,
            bytes: 8,
            most: None,
            cited: false,
            kept: None,
        }
    }
}

impl Held {
    pub const UNKNOWN: Held = Held {
        kind: Kind::Unknown,
        bytes: 8,
        most: None,
        cited: false,
        kept: None,
    };

    pub fn number(n: u64) -> Held {
        Kind::Numbers(vec![n]).into()
    }

    pub fn given(source: Source) -> Held {
        let all = u64::MAX;
        Kind::Given(Given {
            source,
            kept: all,
            shift: 0,
            add: 0,
            mask: all,
            carried: 0,
        })
        .into()
    }

    pub fn as_number(&self) -> Option<u64> {
        match &self.kind {
            Kind::Numbers(all) if all.len() == 1 => Some(all[0]),
            _ => None,
        }
    }

    /// Its low `bytes` bytes, the rest zero.
    pub fn cut(&self, bytes: usize) -> Held {
        if bytes > self.bytes {
            return Held {
                cited: self.cited,
                ..Held::UNKNOWN
            };
        }
        let mask = low(bytes);
        let kind = match &self.kind {
            Kind::Numbers(all) => numbers(all.iter().map(|n| n & mask)),
            Kind::Given(given) => Kind::Given(given.masked(mask)),
            Kind::Element(e) => Kind::Element(Element {
                width: e.width.min(bytes),
                ..e.clone()
            }),
            Kind::Frame(_) | Kind::Image(_) if bytes < 8 => Kind::Unknown,
            kind => kind.clone(),
        };
        Held {
            kind,
            bytes: 8,
            most: self
                .most
                .filter(|most| most.number <= mask)
                .map(|most| Most {
                    bytes: most.bytes.filter(|compared| *compared < bytes),
                    ..most
                }),
            cited: self.cited,
            kept: self.kept.map(|kept| kept.cut(bytes)),
        }
    }

    /// The low `bytes` bytes of a number with their sign carried up; anything else as [`Self::cut`].
    pub fn extended(&self, bytes: usize) -> Held {
        let mut cut = self.cut(bytes);
        if let Some(kept) = cut.kept.as_mut().filter(|kept| kept.carried == bytes) {
            kept.carried = 8;
        }
        if let Kind::Given(given) = &mut cut.kind {
            if given.mask == low(bytes) || given.carried == bytes {
                given.carried = 8;
            }
        }
        let Kind::Numbers(all) = &cut.kind else {
            let most = cut.most.filter(|most| most.number <= low(bytes) >> 1);
            return Held { most, ..cut };
        };
        let up = 64 - 8 * bytes as u32;
        let kind = numbers(all.iter().map(|n| (((n << up) as i64) >> up) as u64));
        Held { kind, ..cut }
    }

    /// What one of two ways brings. What the function was given stays that where another way brings
    /// something else: on the way that has it, the code asks about it. What a call returned gives
    /// way to an argument.
    pub fn either(&self, other: &Held) -> Held {
        let called = |g: &Given| matches!(g.source, Source::Returned(_));
        let kind = match (&self.kind, &other.kind) {
            (a, b) if a == b => a.clone(),
            (Kind::Mixed, _) | (_, Kind::Mixed) => Kind::Mixed,
            (Kind::Numbers(a), Kind::Numbers(b)) => numbers(a.iter().chain(b).copied()),
            (Kind::Given(a), Kind::Given(b)) => match (called(a), called(b)) {
                (true, false) => Kind::Given(*b),
                (false, true) => Kind::Given(*a),
                _ => a.beside(b).map_or(Kind::Mixed, Kind::Given),
            },
            (Kind::Given(given), _) | (_, Kind::Given(given)) => Kind::Given(*given),
            _ => Kind::Unknown,
        };
        let most = match (self.most, other.most) {
            (Some(a), Some(b)) if (a.other, a.bytes) == (b.other, b.bytes) => Some(Most {
                number: a.number.max(b.number),
                jump: a.jump.filter(|_| a.jump == b.jump),
                ..a
            }),
            _ => None,
        };
        // One way on which the number arrives is enough.
        let kept = match (self.kept, other.kept) {
            (Some(a), Some(b)) => Some(if b.bytes > a.bytes { b } else { a }),
            (a, b) => a.or(b),
        };
        Held {
            kind,
            bytes: self.bytes.min(other.bytes),
            most,
            cited: self.cited || other.cited,
            kept,
        }
    }

    /// Every number of `self` with every one of `other`.
    pub fn with(&self, other: &Held, f: impl Fn(u64, u64) -> u64) -> Kind {
        match (&self.kind, &other.kind) {
            (Kind::Numbers(a), Kind::Numbers(b)) if a.len() * b.len() <= MOST => {
                numbers(a.iter().flat_map(|a| b.iter().map(|b| f(*a, *b))))
            }
            _ => Kind::Unknown,
        }
    }

    /// The sum of `bytes` bytes, of a number or an address and a number; of a parameter too, by one
    /// number.
    pub fn plus(&self, other: &Held, bytes: usize) -> Held {
        let mask = low(bytes);
        let kind = match (&self.kind, &other.kind) {
            (Kind::Numbers(_), Kind::Numbers(_)) => {
                self.with(other, |a, b| a.wrapping_add(b) & mask)
            }
            (Kind::Numbers(_), _) => return other.plus(self, bytes),
            (Kind::Frame(at), _) => match other.as_number() {
                Some(n) if bytes == 8 => Kind::Frame(at.wrapping_add(n as i64)),
                _ => Kind::Unknown,
            },
            (Kind::Image(at), _) => match other.as_number() {
                Some(n) if bytes == 8 => Kind::Image(at.wrapping_add(n)),
                // An entry that is counted from its table.
                None if matches!(other.kind, Kind::Element(_)) => other.kind.clone(),
                _ => Kind::Unknown,
            },
            (Kind::Element(_), Kind::Image(_)) => self.kind.clone(),
            (Kind::Given(given), _) => {
                let given = given.folded();
                let whole = given.add == 0 || given.mask & mask == mask;
                match other.as_number() {
                    Some(n) if whole => Kind::Given(Given {
                        add: given.add.wrapping_add(n) & mask,
                        mask,
                        carried: 0,
                        ..given
                    }),
                    _ => Kind::Unknown,
                }
            }
            _ => Kind::Unknown,
        };
        Held {
            kind,
            cited: self.cited || other.cited,
            // The sum with 0 is the same.
            kept: match (self.as_number(), other.as_number()) {
                (_, Some(0)) => self.kept.map(|kept| kept.cut(bytes)),
                (Some(0), _) => other.kept.map(|kept| kept.cut(bytes)),
                _ => None,
            },
            ..Held::UNKNOWN
        }
    }

    /// Its bits of `mask`.
    pub fn and(&self, mask: u64) -> Held {
        let bytes = (1..=8).find(|bytes| mask == low(*bytes));
        let kind = match &self.kind {
            Kind::Numbers(all) => numbers(all.iter().map(|n| n & mask)),
            Kind::Given(given) => Kind::Given(given.masked(mask)),
            // One bit of anything is one of two numbers.
            _ if mask == 1 => Kind::Numbers(vec![0, 1]),
            _ => Kind::Unknown,
        };
        let kept = self.kept.zip(bytes);
        Held {
            kept: kept.map(|(kept, bytes)| kept.cut(bytes)),
            ..kind.into()
        }
    }

    pub fn shifted(&self, by: u32) -> Held {
        let kind = match &self.kind {
            Kind::Numbers(all) => numbers(all.iter().map(|n| n.checked_shr(by).unwrap_or(0))),
            Kind::Given(given) if given.add == 0 && given.shift + by < 64 => {
                let given = given.folded();
                Kind::Given(Given {
                    shift: given.shift + by,
                    mask: u64::MAX,
                    carried: 0,
                    ..given
                })
            }
            _ => Kind::Unknown,
        };
        kind.into()
    }
}

pub(super) fn numbers(all: impl Iterator<Item = u64>) -> Kind {
    let mut all: Vec<u64> = all.collect();
    all.sort_unstable();
    all.dedup();
    match all.len() {
        1..=MOST => Kind::Numbers(all),
        _ => Kind::Unknown,
    }
}
