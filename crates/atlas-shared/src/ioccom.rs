// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! An ioctl command decoded by FreeBSD's `sys/sys/ioccom.h` (ps4-abi ABI-165): its direction, group,
//! number and parameter length, as `_IOR('S', 2, 68)` spells it. Display only: the C shows it as a
//! comment, and nothing is declared from it. The constants are the header's, which a test holds to
//! the pinned tree. Carried from ps4-abi's abi-core/src/ioccom.rs (ATL-5.8, decision-3's amendment),
//! without its serde derive, which nothing used.

/// `sys/sys/ioccom.h`, relative to a FreeBSD tree.
pub const HEADER: &str = "sys/sys/ioccom.h";

/// The header's constants, by the names it defines them under.
pub const IOCPARM_SHIFT: u32 = 13;
pub const IOCPARM_MASK: u32 = (1 << IOCPARM_SHIFT) - 1;
pub const IOC_VOID: u32 = 0x2000_0000;
pub const IOC_OUT: u32 = 0x4000_0000;
pub const IOC_IN: u32 = 0x8000_0000;
pub const IOC_INOUT: u32 = IOC_IN | IOC_OUT;
pub const IOC_DIRMASK: u32 = IOC_VOID | IOC_OUT | IOC_IN;

/// Which way the parameter goes: `_IO`, `_IOWINT`, `_IOR`, `_IOW`, `_IOWR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// No parameter (`_IO`), or an int passed by value (`_IOWINT`, a length).
    Void,
    /// The kernel writes the parameter back to the caller (`_IOR`).
    Out,
    /// The caller passes the parameter in (`_IOW`).
    In,
    /// Both (`_IOWR`).
    InOut,
}

/// One command, decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ioctl {
    pub direction: Direction,
    pub group: u8,
    pub number: u8,
    /// The parameter's length in bytes.
    pub length: u32,
}

/// `command` decoded; `None` where it is no 32-bit command whose direction bits are one of the
/// header's four.
pub fn decode(command: u64) -> Option<Ioctl> {
    let c = u32::try_from(command).ok()?;
    let direction = match c & IOC_DIRMASK {
        IOC_VOID => Direction::Void,
        IOC_OUT => Direction::Out,
        IOC_IN => Direction::In,
        IOC_INOUT => Direction::InOut,
        _ => return None,
    };
    Some(Ioctl {
        direction,
        group: ((c >> 8) & 0xff) as u8,
        number: (c & 0xff) as u8,
        length: (c >> 16) & IOCPARM_MASK,
    })
}

impl Ioctl {
    /// As the header's macros spell it: `_IOR('S', 2, 68)`, `_IO('t', 13)`, `_IOWINT('t', 3)`.
    pub fn text(&self) -> String {
        let group = if self.group.is_ascii_graphic() && self.group != b'\'' {
            format!("'{}'", self.group as char)
        } else {
            format!("{:#x}", self.group)
        };
        let (g, n) = (group, self.number);
        match (self.direction, self.length) {
            (Direction::Void, 0) => format!("_IO({g}, {n})"),
            (Direction::Void, 4) => format!("_IOWINT({g}, {n})"),
            (Direction::Void, len) => format!("_IOC(IOC_VOID, {g}, {n}, {len})"),
            (Direction::Out, len) => format!("_IOR({g}, {n}, {len})"),
            (Direction::In, len) => format!("_IOW({g}, {n}, {len})"),
            (Direction::InOut, len) => format!("_IOWR({g}, {n}, {len})"),
        }
    }

    /// Its direction in words, as the parameter it describes is read: `the kernel writes 68 bytes`.
    pub fn words(&self) -> String {
        let len = self.length;
        match self.direction {
            Direction::Void => "no parameter by pointer".to_string(),
            Direction::Out => format!("the kernel writes {len} byte(s) through it"),
            Direction::In => format!("the kernel reads {len} byte(s) through it"),
            Direction::InOut => format!("the kernel reads and writes {len} byte(s) through it"),
        }
    }
}

/// Whether `text`, the header, defines each constant this module decodes by: each `#define` read
/// and valued as it is written, the check a test holds the pinned tree to. The name of the first
/// that differs, or is missing.
pub fn disagreement(text: &str) -> Option<&'static str> {
    let defined = |name: &str| -> Option<String> {
        text.lines().find_map(|l| {
            let rest = l.trim_start().strip_prefix('#')?.trim_start();
            let rest = rest.strip_prefix("define")?.trim_start();
            let rest = rest.strip_prefix(name)?;
            rest.starts_with([' ', '\t'])
                .then(|| rest.split("/*").next().unwrap_or("").trim().to_string())
        })
    };
    let want: [(&'static str, &str); 5] = [
        ("IOCPARM_SHIFT", "13"),
        ("IOC_VOID", "0x20000000"),
        ("IOC_OUT", "0x40000000"),
        ("IOC_IN", "0x80000000"),
        ("IOC_INOUT", "(IOC_IN|IOC_OUT)"),
    ];
    want.iter()
        .find(|(name, value)| {
            defined(name).is_none_or(|v| v.split_whitespace().collect::<String>() != *value)
        })
        .map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_reads_as_the_headers_macro() {
        let rng = decode(0x4044_5302).expect("a command");
        assert_eq!("_IOR('S', 2, 68)", rng.text());
        assert_eq!(Direction::Out, rng.direction);
        assert_eq!(68, rng.length);
        assert_eq!(
            "_IOWR('i', 5, 32)",
            decode(0xc020_6905).expect("a command").text()
        );
        assert_eq!(
            "_IO('t', 13)",
            decode(0x2000_740d).expect("a command").text()
        );
        // The control: no direction bits, or more than 32 bits, is no command.
        assert_eq!(None, decode(0x0044_5302));
        assert_eq!(None, decode(0x1_4044_5302));
    }

    #[test]
    fn the_constants_are_held_to_the_header_and_a_perturbed_one_is_caught() {
        let header = "#define\tIOCPARM_SHIFT\t13\t\t/* number of bits for ioctl size */\n\
                      #define\tIOC_VOID\t0x20000000\t/* no parameters */\n\
                      #define\tIOC_OUT\t\t0x40000000\t/* copy out parameters */\n\
                      #define\tIOC_IN\t\t0x80000000\t/* copy in parameters */\n\
                      #define\tIOC_INOUT\t(IOC_IN|IOC_OUT)\n";
        assert_eq!(None, disagreement(header));
        assert_eq!(
            Some("IOC_OUT"),
            disagreement(&header.replace("0x40000000", "0x40000001"))
        );
    }
}
