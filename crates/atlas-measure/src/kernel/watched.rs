// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The functions whose call sites the kernel interface scan reads, and how it reads each argument
//! position (ATL-88.22, the plan's K3e; decision-27 D6): written by hand, never added from a
//! measured forwarder (D6b). The libc rows take their positions from FreeBSD's manual pages at the
//! pinned `freebsd-11` commit, each naming its page; on PS5 that prototype is FreeBSD's as expected,
//! not established (decision-27 point 9). The `sceKernel*` and `scePthread*` rows have no prototype
//! source: each of their six argument registers is read as whatever it holds ([`Positions::Any`]),
//! so no prototype nobody measured is written into measured/.
//!
//! The prefixes of the strings listed whatever reads them (decision-27 D5) are here too.

/// How a position is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reading {
    /// A constant, at `bits`.
    Integer { bits: u8 },
    /// The text the pointer points at.
    String,
    /// Entries of `width` bits (32) the pointer points at; `count` is the position that holds how
    /// many.
    IntArray { count: u8, width: u8 },
    /// Which call's result the register holds; a constant there is recorded at `bits` (D10).
    FromCall { bits: u8 },
    /// An ioctl command: an integer at 32 bits, decoded by ioccom where it is written.
    IoctlCommand,
    /// Whatever is established (an `Any` row's positions).
    Any,
}

impl Reading {
    /// The word the record writes for it (atlas-format's `validate::READINGS`).
    pub fn word(self) -> &'static str {
        match self {
            Reading::Integer { .. } => "integer",
            Reading::String => "string",
            Reading::IntArray { .. } => "int-array",
            Reading::FromCall { .. } => "from-call",
            Reading::IoctlCommand => "ioctl-command",
            Reading::Any => "any",
        }
    }
}

/// Which positions a row reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Positions {
    /// Exactly these positions, each with its reading, from the FreeBSD 11 manual page `source`
    /// names (`"open(2)"`), at the pinned `freebsd-11` commit.
    Prototype {
        readings: &'static [(u8, Reading)],
        source: &'static str,
    },
    /// Positions 0..[`ANY_POSITIONS`], each read as whatever is established.
    Any,
}

/// One watched function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Watched {
    pub name: &'static str,
    pub positions: Positions,
}

/// How many positions an `Any` row reads: rdi, rsi, rdx, rcx, r8, r9.
pub const ANY_POSITIONS: u8 = 6;

/// The prefixes a string of an image is listed by (decision-27 D5).
pub const PREFIXES: &[&str] = &["/dev/"];

const I32: Reading = Reading::Integer { bits: 32 };
const I64: Reading = Reading::Integer { bits: 64 };
const FD: Reading = Reading::FromCall { bits: 32 };

const OPEN: Positions = Positions::Prototype {
    readings: &[(0, Reading::String), (1, I32), (2, I32)],
    source: "open(2)",
};
const BY_NAME: Positions = Positions::Prototype {
    readings: &[(0, Reading::String)],
    source: "sysctl(3)",
};

const fn row(name: &'static str, positions: Positions) -> Watched {
    Watched { name, positions }
}

const fn any(name: &'static str) -> Watched {
    row(name, Positions::Any)
}

/// The rows of the plan's 4.6, in decision-27 D6's order.
pub const WATCHED: &[Watched] = &[
    row("open", OPEN),
    row("_open", OPEN),
    row(
        "openat",
        Positions::Prototype {
            readings: &[(0, FD), (1, Reading::String), (2, I32), (3, I32)],
            source: "open(2)",
        },
    ),
    row(
        "ioctl",
        Positions::Prototype {
            readings: &[(0, FD), (1, Reading::IoctlCommand)],
            source: "ioctl(2)",
        },
    ),
    row(
        "sysctl",
        Positions::Prototype {
            readings: &[
                (
                    0,
                    Reading::IntArray {
                        count: 1,
                        width: 32,
                    },
                ),
                (1, I32),
            ],
            source: "sysctl(3)",
        },
    ),
    row("sysctlbyname", BY_NAME),
    row("sysctlnametomib", BY_NAME),
    row(
        "mmap",
        Positions::Prototype {
            readings: &[(0, I64), (1, I64), (2, I32), (3, I32), (4, FD), (5, I64)],
            source: "mmap(2)",
        },
    ),
    row(
        "mprotect",
        Positions::Prototype {
            readings: &[(1, I64), (2, I32)],
            source: "mprotect(2)",
        },
    ),
    row(
        "shm_open",
        Positions::Prototype {
            readings: &[(0, Reading::String), (1, I32), (2, I32)],
            source: "shm_open(2)",
        },
    ),
    row(
        "shm_unlink",
        Positions::Prototype {
            readings: &[(0, Reading::String)],
            source: "shm_open(2)",
        },
    ),
    row(
        "sem_open",
        Positions::Prototype {
            readings: &[(0, Reading::String), (1, I32)],
            source: "sem_open(3)",
        },
    ),
    row(
        "sem_unlink",
        Positions::Prototype {
            readings: &[(0, Reading::String)],
            source: "sem_open(3)",
        },
    ),
    row(
        "socket",
        Positions::Prototype {
            readings: &[(0, I32), (1, I32), (2, I32)],
            source: "socket(2)",
        },
    ),
    any("sceKernelOpen"),
    any("sceKernelCreateSema"),
    any("sceKernelCreateEventFlag"),
    any("sceKernelCreateEqueue"),
    any("sceKernelMapNamedFlexibleMemory"),
    any("sceKernelMapNamedDirectMemory"),
    any("sceKernelSetVirtualRangeName"),
    any("sceKernelMmap"),
    any("sceKernelMapFlexibleMemory"),
    any("sceKernelMapDirectMemory"),
    any("sceKernelMprotect"),
    any("scePthreadMutexInit"),
    any("scePthreadCreate"),
];

/// The positions a row reads, ascending: its prototype's, or 0..6 as [`Reading::Any`].
pub fn readings(w: &Watched) -> Vec<(u8, Reading)> {
    match w.positions {
        Positions::Prototype { readings, .. } => {
            let mut r = readings.to_vec();
            r.sort();
            r
        }
        Positions::Any => (0..ANY_POSITIONS).map(|p| (p, Reading::Any)).collect(),
    }
}

/// The row whose name's NID is `nid` (`atlas_shared::nid(name)`).
pub fn row_of(nid: &str) -> Option<&'static Watched> {
    use std::sync::OnceLock;
    static NIDS: OnceLock<Vec<(String, &'static Watched)>> = OnceLock::new();
    NIDS.get_or_init(|| {
        WATCHED
            .iter()
            .map(|w| (atlas_shared::nid(w.name), w))
            .collect()
    })
    .iter()
    .find(|(n, _)| n == nid)
    .map(|(_, w)| *w)
}
