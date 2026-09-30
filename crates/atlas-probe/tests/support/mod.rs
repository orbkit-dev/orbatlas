// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! Test inputs this crate's tests build rather than carry (ps4-abi's probe-fixtures): functions
//! assembled here, whose answers are known by construction, and the independent disassembler. A
//! vendor's module never enters the repository. None of it uses `atlas_probe`: an expectation the
//! tool under test could produce would prove nothing. Each test binary uses part of it.
#![allow(dead_code)]

pub mod cases;
pub mod elf;
pub mod imports;
pub mod objdump;
