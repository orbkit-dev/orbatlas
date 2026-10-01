// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The functions this crate's tests assemble, whose answers are known by construction (ps4-abi's
//! probe-fixtures `cases`); the ELF builder and the independent disassembler are atlas-elftest's
//! (decision-12). A vendor's module never enters the repository. None of it uses `atlas_probe`: an
//! expectation the tool under test could produce would prove nothing.
#![allow(dead_code)]

pub mod cases;
