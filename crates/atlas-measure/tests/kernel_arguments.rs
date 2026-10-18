// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! A call site's arguments read out of its paths' states (ATL-88.22, the plan's K3e), and the
//! watched table (decision-27 D6): over paths written here in atlas-probe's form, read by `held`,
//! with an image of invented strings and words. Each rule with its control: the same path with what
//! the rule is about taken away or changed.

use std::collections::BTreeMap;

use atlas_image::strings::NoString;
use atlas_measure::kernel::arguments::{
    arguments, read, Bytes, Callee, NotEstablished, Place, Reason, Value, COUNT_MAX,
};
use atlas_measure::kernel::watched::{readings, row_of, Positions, Reading, Watched, WATCHED};
use atlas_probe::values::held::{state_after, State};
use atlas_probe::values::{Addr, Base, Gpr, Op, Operand, Reg, Step};

use Gpr::{Rax, Rbx, Rcx, Rdi, Rdx, Rsi, Rsp, R8};

/// An image of invented bytes: strings and words at addresses, read-only or writable.
#[derive(Default)]
struct Image {
    strings: BTreeMap<u64, &'static str>,
    words: BTreeMap<u64, Vec<u64>>,
    writable: Vec<u64>,
}

impl Bytes for Image {
    fn c_string(&self, address: u64) -> Result<String, NoString> {
        if self.writable.contains(&address) {
            return Err(NoString::Writable);
        }
        match self.strings.get(&address) {
            Some(s) => Ok(s.to_string()),
            None if self.words.contains_key(&address) => Err(NoString::NotAString),
            None => Err(NoString::OutsideImage),
        }
    }
    fn words(&self, address: u64, count: usize, _width: u8) -> Result<Vec<u64>, NoString> {
        if self.writable.contains(&address) {
            return Err(NoString::Writable);
        }
        match self.words.get(&address) {
            Some(w) if w.len() >= count => Ok(w[..count].to_vec()),
            _ => Err(NoString::OutsideImage),
        }
    }
}

const DEV0: u64 = 0x8000;
const SEMA: u64 = 0x8010;
const MIB: u64 = 0x8020;

fn image() -> Image {
    Image {
        strings: BTreeMap::from([(DEV0, "/dev/tinydev0"), (SEMA, "TinySema")]),
        words: BTreeMap::from([(MIB, vec![1, 6, 9])]),
        writable: Vec::new(),
    }
}

/// The address of a path's `i`th instruction.
fn at(i: usize) -> u64 {
    0x2000 + 7 * i as u64
}

/// The state just before the site, after `ops`.
fn state(ops: Vec<Op>) -> State {
    let steps: Vec<Step> = ops
        .into_iter()
        .enumerate()
        .map(|(i, op)| Step { at: at(i), op })
        .collect();
    state_after(&steps)
}

fn r64(g: Gpr) -> Reg {
    Reg::r64(g)
}
fn r32(g: Gpr) -> Reg {
    Reg::r32(g)
}
fn reg(r: Reg) -> Operand {
    Operand::Reg(r)
}
fn imm(v: i64) -> Operand {
    Operand::Imm(v)
}
fn on(base: Gpr, disp: i64) -> Addr {
    Addr {
        base: Some(Base::Gpr(base)),
        index: None,
        disp,
    }
}
fn mem(base: Gpr, disp: i64, bits: u8) -> Operand {
    Operand::Mem {
        addr: on(base, disp),
        bits,
    }
}
fn mov(dst: Operand, src: Operand) -> Op {
    Op::Mov { dst, src }
}
fn lea_rip(dst: Gpr, address: u64) -> Op {
    Op::Lea {
        dst: r64(dst),
        addr: Addr {
            base: Some(Base::Rip),
            index: None,
            disp: address as i64,
        },
    }
}
fn lea(dst: Gpr, base: Gpr, disp: i64) -> Op {
    Op::Lea {
        dst: r64(dst),
        addr: on(base, disp),
    }
}
fn xor32(g: Gpr) -> Op {
    Op::Alu {
        op: atlas_probe::values::Alu::Xor,
        dst: reg(r32(g)),
        src: reg(r32(g)),
    }
}
fn call() -> Op {
    Op::Call { target: None }
}

fn no_calls() -> BTreeMap<u64, Callee> {
    BTreeMap::new()
}

fn open_nid() -> Callee {
    Callee::Import {
        nid: atlas_shared::nid("open"),
        library: Some("libkernel".into()),
        module: Some("libkernel".into()),
    }
}

/// Position `p` of the state read as `r` over the invented image.
fn one(s: &State, p: u8, r: Reading) -> Result<Value, NotEstablished> {
    read(s, p, r, &image(), &no_calls())
}

fn not(reason: Reason) -> Result<Value, NotEstablished> {
    Err(NotEstablished {
        reason,
        index: None,
    })
}

fn not_at(reason: Reason, index: u32) -> Result<Value, NotEstablished> {
    Err(NotEstablished {
        reason,
        index: Some(index),
    })
}

const I32: Reading = Reading::Integer { bits: 32 };
const FD: Reading = Reading::FromCall { bits: 32 };
const MIB_READING: Reading = Reading::IntArray {
    count: 1,
    width: 32,
};

#[test]
fn a_string_position_reads_the_text_it_points_at() {
    let s = state(vec![lea_rip(Rdi, DEV0), mov(reg(r32(Rsi)), imm(2))]);
    assert_eq!(
        one(&s, 0, Reading::String),
        Ok(Value::String {
            text: "/dev/tinydev0".into(),
            address: DEV0
        })
    );
    assert_eq!(one(&s, 1, I32), Ok(Value::Integer { value: 2, bits: 32 }));
    // The control: the same address in a writable segment.
    let mut writable = image();
    writable.writable.push(DEV0);
    assert_eq!(
        read(&s, 0, Reading::String, &writable, &no_calls()),
        not(Reason::Writable { address: DEV0 })
    );
    // An address at which no string reads, or outside the image.
    let s = state(vec![lea_rip(Rdi, MIB)]);
    assert_eq!(
        one(&s, 0, Reading::String),
        not(Reason::NotAString { address: MIB })
    );
    let s = state(vec![lea_rip(Rdi, 0x9_0000)]);
    assert_eq!(
        one(&s, 0, Reading::String),
        not(Reason::OutsideImage { address: 0x9_0000 })
    );
}

#[test]
fn a_string_through_a_copy_reads_the_same() {
    let s = state(vec![lea_rip(Rax, DEV0), mov(reg(r64(Rdi)), reg(r64(Rax)))]);
    assert_eq!(
        one(&s, 0, Reading::String),
        Ok(Value::String {
            text: "/dev/tinydev0".into(),
            address: DEV0
        })
    );
    // The control: a 32-bit copy of the address cuts it.
    let s = state(vec![lea_rip(Rax, DEV0), mov(reg(r32(Rdi)), reg(r32(Rax)))]);
    assert_eq!(
        one(&s, 0, Reading::String),
        not(Reason::Computed { at: at(1) })
    );
}

#[test]
fn a_string_built_in_the_frame_is_stack_at_the_instruction_that_made_it() {
    let s = state(vec![Op::Push { src: reg(r64(Rbx)) }, lea(Rdi, Rsp, 0x10)]);
    assert_eq!(
        one(&s, 0, Reading::String),
        not(Reason::Stack { at: Some(at(1)) })
    );
    // The control: the path given on untouched is the function's own argument.
    let s = state(vec![Op::Push { src: reg(r64(Rbx)) }]);
    assert_eq!(one(&s, 0, Reading::String), not(Reason::Entry));
}

#[test]
fn a_null_or_another_constant_at_a_pointer_is_said_so() {
    assert_eq!(
        one(&state(vec![xor32(Rdi)]), 0, Reading::String),
        not(Reason::Null)
    );
    assert_eq!(
        one(&state(vec![mov(reg(r32(Rdi)), imm(5))]), 0, Reading::String),
        not(Reason::NotAPointer)
    );
    assert_eq!(
        one(
            &state(vec![call(), mov(reg(r64(Rdi)), reg(r64(Rax)))]),
            0,
            Reading::String
        ),
        not(Reason::CallResult { at: at(0) })
    );
}

#[test]
fn an_integer_position_reads_its_constant_at_its_width() {
    let s = state(vec![mov(reg(r64(Rsi)), imm(-1))]);
    assert_eq!(
        one(&s, 1, I32),
        Ok(Value::Integer {
            value: 0xffff_ffff,
            bits: 32
        })
    );
    assert_eq!(
        one(&s, 1, Reading::Integer { bits: 64 }),
        Ok(Value::Integer {
            value: u64::MAX,
            bits: 64
        })
    );
    // The control: a call's result there is call-result.
    let s = state(vec![call(), mov(reg(r32(Rsi)), reg(r32(Rax)))]);
    assert_eq!(one(&s, 1, I32), not(Reason::CallResult { at: at(0) }));
    // An address where an integer is expected (decision-28 point 5).
    let s = state(vec![lea_rip(Rsi, DEV0)]);
    assert_eq!(
        one(&s, 1, I32),
        not(Reason::AnAddress {
            address: Some(DEV0)
        })
    );
    let s = state(vec![lea(Rsi, Rsp, -8)]);
    assert_eq!(one(&s, 1, I32), not(Reason::AnAddress { address: None }));
}

#[test]
fn an_ioctl_command_is_read_at_32_bits() {
    let s = state(vec![mov(reg(r64(Rsi)), imm(0x7_c008_4401))]);
    assert_eq!(
        one(&s, 1, Reading::IoctlCommand),
        Ok(Value::Command { value: 0xc008_4401 })
    );
    // The control: a command loaded from memory is not established.
    let s = state(vec![mov(reg(r32(Rsi)), mem(Rbx, 8, 32))]);
    assert_eq!(
        one(&s, 1, Reading::IoctlCommand),
        not(Reason::Load { at: at(0) })
    );
}

#[test]
fn a_from_call_position_names_the_call_and_its_callee() {
    let ops = vec![
        call(),
        mov(reg(r32(Rbx)), reg(r32(Rax))),
        mov(reg(r32(Rdi)), reg(r32(Rbx))),
        mov(reg(r32(Rsi)), imm(0xc008_4401u32 as i32 as i64)),
    ];
    let s = state(ops);
    let calls = BTreeMap::from([(at(0), open_nid())]);
    assert_eq!(
        read(&s, 0, FD, &image(), &calls),
        Ok(Value::FromCall {
            at: at(0),
            callee: open_nid()
        })
    );
    assert_eq!(
        read(&s, 1, Reading::IoctlCommand, &image(), &calls),
        Ok(Value::Command { value: 0xc008_4401 })
    );
    // The controls: a call the map does not name is indirect; the fd passed in is entry.
    assert_eq!(
        one(&s, 0, FD),
        Ok(Value::FromCall {
            at: at(0),
            callee: Callee::Indirect
        })
    );
    assert_eq!(one(&state(vec![]), 0, FD), not(Reason::Entry));
}

#[test]
fn a_constant_at_a_from_call_position_is_an_integer() {
    // D10: mmap's fd of -1.
    let s = state(vec![mov(reg(r32(R8)), imm(-1))]);
    assert_eq!(
        one(&s, 4, FD),
        Ok(Value::Integer {
            value: 0xffff_ffff,
            bits: 32
        })
    );
    // The control: a load there is load.
    let s = state(vec![mov(reg(r32(R8)), mem(Rbx, 0, 32))]);
    assert_eq!(one(&s, 4, FD), not(Reason::Load { at: at(0) }));
}

/// `mov dword [rsp+8], 1; mov dword [rsp+0xc], 14; lea rdi, [rsp+8]; mov esi, count`.
fn mib_on_stack(count: Operand) -> Vec<Op> {
    vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        mov(mem(Rsp, 0xc, 32), imm(14)),
        lea(Rdi, Rsp, 8),
        mov(reg(r32(Rsi)), count),
    ]
}

#[test]
fn an_int_array_on_the_stack_is_read_entry_by_entry() {
    let s = state(mib_on_stack(imm(2)));
    assert_eq!(
        one(&s, 0, MIB_READING),
        Ok(Value::Array {
            entries: vec![1, 14],
            width: 32,
            place: Place::Stack
        })
    );
    // A count of none reads no entry.
    let s = state(mib_on_stack(imm(0)));
    assert_eq!(
        one(&s, 0, MIB_READING),
        Ok(Value::Array {
            entries: vec![],
            width: 32,
            place: Place::Stack
        })
    );
}

#[test]
fn a_wide_store_covering_whole_entries_is_split_little_endian() {
    // D9: clang's one qword store of a two-entry MIB.
    let wide = |disp: i64| {
        state(vec![
            mov(reg(r64(Rax)), imm(0xe_0000_0001)),
            mov(mem(Rsp, disp, 64), reg(r64(Rax))),
            lea(Rdi, Rsp, 8),
            mov(reg(r32(Rsi)), imm(2)),
        ])
    };
    assert_eq!(
        one(&wide(8), 0, MIB_READING),
        Ok(Value::Array {
            entries: vec![1, 14],
            width: 32,
            place: Place::Stack
        })
    );
    // The control: the same store two bytes off covers the entries across their boundary.
    assert_eq!(
        one(&wide(0xa), 0, MIB_READING),
        not_at(Reason::EntryNotStored, 0)
    );
}

#[test]
fn an_entry_never_stored_is_named_by_its_index() {
    // Entry 0 stored as a word: it covers the entry in part.
    let s = state(vec![
        mov(mem(Rsp, 8, 16), imm(1)),
        mov(mem(Rsp, 0xc, 32), imm(14)),
        lea(Rdi, Rsp, 8),
        mov(reg(r32(Rsi)), imm(2)),
    ]);
    assert_eq!(one(&s, 0, MIB_READING), not_at(Reason::EntryNotStored, 0));
    // Entry 1 never stored.
    let s = state(vec![
        mov(mem(Rsp, 8, 32), imm(1)),
        lea(Rdi, Rsp, 8),
        mov(reg(r32(Rsi)), imm(2)),
    ]);
    assert_eq!(one(&s, 0, MIB_READING), not_at(Reason::EntryNotStored, 1));
}

#[test]
fn an_entry_stored_but_not_constant_gives_its_reason_and_index() {
    let s = state(vec![
        call(),
        mov(mem(Rsp, 8, 32), reg(r32(Rax))),
        mov(mem(Rsp, 0xc, 32), imm(14)),
        lea(Rdi, Rsp, 8),
        mov(reg(r32(Rsi)), imm(2)),
    ]);
    assert_eq!(
        one(&s, 0, MIB_READING),
        not_at(Reason::CallResult { at: at(0) }, 0)
    );
    // The control: the same entry stored as a constant reads.
    assert!(one(&state(mib_on_stack(imm(2))), 0, MIB_READING).is_ok());
}

#[test]
fn an_int_array_in_read_only_data_is_read_there() {
    let s = state(vec![lea_rip(Rdi, MIB), mov(reg(r32(Rsi)), imm(2))]);
    assert_eq!(
        one(&s, 0, MIB_READING),
        Ok(Value::Array {
            entries: vec![1, 6],
            width: 32,
            place: Place::Image { address: MIB }
        })
    );
    // The control: the same words writable.
    let mut writable = image();
    writable.writable.push(MIB);
    assert_eq!(
        read(&s, 0, MIB_READING, &writable, &no_calls()),
        not(Reason::Writable { address: MIB })
    );
}

#[test]
fn a_count_not_constant_or_over_32_is_refused() {
    let passed = state(mib_on_stack(reg(r32(Rdx))));
    assert_eq!(one(&passed, 0, MIB_READING), not(Reason::CountNotConstant));
    let over = state(mib_on_stack(imm(33)));
    assert_eq!(
        one(&over, 0, MIB_READING),
        not(Reason::CountTooLarge { count: 33 })
    );
    // The control: 32 is read (and its entries past the two stored are not stored).
    assert_eq!(COUNT_MAX, 32);
    let top = state(mib_on_stack(imm(32)));
    assert_eq!(one(&top, 0, MIB_READING), not_at(Reason::EntryNotStored, 2));
}

#[test]
fn any_reads_whatever_is_established_at_each_of_six_positions() {
    let s = state(vec![
        lea_rip(Rsi, SEMA),
        mov(reg(r32(Rdx)), imm(1)),
        lea_rip(Rcx, MIB),
        call(),
        mov(reg(r64(R8)), reg(r64(Rax))),
    ]);
    // rsi, rdx and rcx were written before the call, which overwrote them.
    let got: Vec<_> = (0..6).map(|p| one(&s, p, Reading::Any)).collect();
    assert_eq!(
        got,
        vec![
            not(Reason::Call { at: at(3) }),
            not(Reason::Call { at: at(3) }),
            not(Reason::Call { at: at(3) }),
            not(Reason::Call { at: at(3) }),
            Ok(Value::FromCall {
                at: at(3),
                callee: Callee::Indirect
            }),
            not(Reason::Call { at: at(3) }),
        ]
    );
    let s = state(vec![
        lea_rip(Rsi, SEMA),
        mov(reg(r32(Rdx)), imm(1)),
        lea_rip(Rcx, MIB),
    ]);
    let got: Vec<_> = (0..6).map(|p| one(&s, p, Reading::Any)).collect();
    assert_eq!(
        got,
        vec![
            not(Reason::Entry),
            Ok(Value::String {
                text: "TinySema".into(),
                address: SEMA
            }),
            Ok(Value::Integer { value: 1, bits: 64 }),
            Ok(Value::Address { address: MIB }),
            not(Reason::Entry),
            not(Reason::Entry),
        ]
    );
}

#[test]
fn values_and_reasons_are_grouped_and_sum_to_the_paths() {
    let literal = state(vec![lea_rip(Rdi, DEV0), mov(reg(r32(Rsi)), imm(2))]);
    let loaded = state(vec![mov(reg(r64(Rdi)), mem(Rbx, 0, 64))]);
    // Two distinct states, each with how many paths give it (decision-30): the literal one twice,
    // once as a state of two paths.
    let states = vec![(literal.clone(), 1), (loaded, 1), (literal.clone(), 1)];
    let merged = vec![(literal, 2), (states[1].0.clone(), 1)];
    let open = row_of(&atlas_shared::nid("open")).expect("open is watched");
    let args = arguments(&states, &readings(open), &image(), &no_calls());
    assert_eq!(args.len(), 3);
    assert_eq!(
        args[0].values,
        vec![(
            Value::String {
                text: "/dev/tinydev0".into(),
                address: DEV0
            },
            2
        )]
    );
    assert_eq!(
        args[0].not_established,
        vec![(
            NotEstablished {
                reason: Reason::Load { at: at(0) },
                index: None
            },
            1
        )]
    );
    for a in &args {
        let sum: u64 = a.values.iter().map(|v| v.1).sum::<u64>()
            + a.not_established.iter().map(|n| n.1).sum::<u64>();
        assert_eq!(sum, 3, "position {}", a.position);
    }
    // A state given with its count reads as that many paths: the same readings.
    assert_eq!(
        arguments(&merged, &readings(open), &image(), &no_calls()),
        args
    );
    // The control: one state, one path.
    let one_path = arguments(&states[..1], &readings(open), &image(), &no_calls());
    assert_eq!(one_path[0].values[0].1, 1);
}

/// Every position of every row is below 6 and every prototype row names a page, the check run
/// over the table and over a copy broken each way.
fn table_faults(table: &[Watched]) -> Vec<String> {
    let mut faults = Vec::new();
    for w in table {
        if let Positions::Prototype {
            readings: r,
            source,
        } = w.positions
        {
            if source.is_empty() || !source.ends_with(')') {
                faults.push(format!("{}: no page", w.name));
            }
            if r.is_empty() {
                faults.push(format!("{}: no position", w.name));
            }
            for (p, reading) in r {
                if *p > 5 {
                    faults.push(format!("{}: position {p}", w.name));
                }
                if let Reading::IntArray { count, .. } = reading {
                    if !r
                        .iter()
                        .any(|(q, x)| q == count && matches!(x, Reading::Integer { .. }))
                    {
                        faults.push(format!("{}: its count is no integer position", w.name));
                    }
                }
            }
        }
        if readings(w).windows(2).any(|p| p[0].0 >= p[1].0) {
            faults.push(format!("{}: a position twice", w.name));
        }
    }
    faults
}

#[test]
fn every_row_reads_positions_below_6_and_names_its_page() {
    assert_eq!(table_faults(WATCHED), Vec::<String>::new());
    // The controls: a row at position 6, and one with no page.
    let at_6 = [Watched {
        name: "x",
        positions: Positions::Prototype {
            readings: &[(6, I32)],
            source: "x(2)",
        },
    }];
    assert_eq!(table_faults(&at_6), vec!["x: position 6".to_string()]);
    let no_page = [Watched {
        name: "x",
        positions: Positions::Prototype {
            readings: &[(0, I32)],
            source: "",
        },
    }];
    assert_eq!(table_faults(&no_page), vec!["x: no page".to_string()]);
    // An Any row reads six positions.
    let sema = row_of(&atlas_shared::nid("sceKernelCreateSema")).expect("watched");
    assert_eq!(
        readings(sema),
        (0..6).map(|p| (p, Reading::Any)).collect::<Vec<_>>()
    );
}

#[test]
fn the_table_holds_decision_27s_rows() {
    let names: Vec<&str> = WATCHED.iter().map(|w| w.name).collect();
    // atlas-format's validator holds a record's callees to its list: the same, in the same order.
    assert_eq!(names, atlas_format::validate::WATCHED_NAMES);
    let libc = [
        "open",
        "_open",
        "openat",
        "ioctl",
        "sysctl",
        "sysctlbyname",
        "sysctlnametomib",
        "mmap",
        "mprotect",
        "shm_open",
        "shm_unlink",
        "sem_open",
        "sem_unlink",
        "socket",
    ];
    assert_eq!(&names[..libc.len()], libc);
    for w in WATCHED {
        let prototype = matches!(w.positions, Positions::Prototype { .. });
        assert_eq!(prototype, libc.contains(&w.name), "{}", w.name);
        assert_eq!(row_of(&atlas_shared::nid(w.name)), Some(w));
    }
    // The control: a table with a row taken away is not decision-27's.
    let fewer: Vec<&str> = names.iter().copied().filter(|n| *n != "sysctl").collect();
    assert_ne!(fewer, atlas_format::validate::WATCHED_NAMES);
    assert_eq!(row_of(&atlas_shared::nid("read")), None);
    // The limits the validator holds are the scan's.
    assert_eq!(
        atlas_format::validate::STATE_LIMIT,
        atlas_probe::values::paths::STATE_LIMIT as u64
    );
    assert_eq!(
        atlas_format::validate::STRING_MAX,
        atlas_image::strings::STRING_MAX
    );
    let words: Vec<&str> = [
        Reading::Integer { bits: 32 },
        Reading::String,
        MIB_READING,
        FD,
        Reading::IoctlCommand,
        Reading::Any,
    ]
    .iter()
    .map(|r| r.word())
    .collect();
    assert_eq!(words, atlas_format::validate::READINGS);
}

/// The synopsis of `name` in the manual page `source` (`open(2)`) of the pinned FreeBSD 11 tree:
/// each parameter as the page writes it, `...` for a variadic tail.
fn synopsis(tree: &std::path::Path, source: &str, name: &str) -> Result<Vec<String>, String> {
    let (page, section) = source
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
        .ok_or_else(|| format!("{source}: no page(section)"))?;
    let dir = if section == "2" { "sys" } else { "gen" };
    let path = tree.join(format!("lib/libc/{dir}/{page}.{section}"));
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    // libc's own entry point `_open` is open(2)'s.
    let name = name.trim_start_matches('_');
    let line = text
        .lines()
        .find(|l| l.starts_with(&format!(".Fn {name} ")))
        .ok_or_else(|| format!("{source} declares no {name}"))?;
    let rest = &line[format!(".Fn {name} ").len()..];
    let mut params = Vec::new();
    let mut quoted = rest.split('"');
    let mut inside = false;
    for part in quoted.by_ref() {
        if inside {
            params.push(part.to_string());
        } else if part.trim() == "..." {
            params.push("...".into());
        }
        inside = !inside;
    }
    Ok(params)
}

/// Whether the page's parameter at `p` is what the reading reads.
fn fits(params: &[String], p: u8, reading: Reading) -> bool {
    let Some(param) = params
        .get(usize::from(p))
        .or_else(|| params.last().filter(|l| *l == "..."))
    else {
        return false;
    };
    match reading {
        Reading::String => param.contains("char *"),
        Reading::IntArray { .. } => param.contains("int *"),
        Reading::FromCall { .. } => param.starts_with("int ") || param == "...",
        Reading::IoctlCommand => param.contains("long"),
        Reading::Integer { .. } | Reading::Any => true,
    }
}

#[test]
fn every_prototype_rows_page_is_in_the_pinned_freebsd_11() {
    let tree = atlas_testkit::pins::freebsd("11").unwrap_or_else(|e| panic!("{e}"));
    for w in WATCHED {
        let Positions::Prototype {
            readings: r,
            source,
        } = w.positions
        else {
            continue;
        };
        let params = synopsis(&tree, source, w.name).unwrap_or_else(|e| panic!("{e}"));
        for (p, reading) in r {
            assert!(
                fits(&params, *p, *reading),
                "{}: position {p} of {params:?} is no {reading:?}",
                w.name
            );
        }
    }
    // The controls: a page that is not there is not found, and a reading the page contradicts is
    // caught (ioctl's fd read as a string).
    assert!(synopsis(&tree, "nosuchpage(2)", "open").is_err());
    let ioctl = synopsis(&tree, "ioctl(2)", "ioctl").expect("ioctl(2)");
    assert!(!fits(&ioctl, 0, Reading::String));
}
