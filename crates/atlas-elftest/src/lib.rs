// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! What a test needs to build an ELF image and read it back with no platform knowledge
//! (decision-12): images assembled byte by byte, whose answers are known by construction ([`elf`],
//! [`imports`]), and the pinned llvm-objdump as the independent disassembler ([`objdump`]). A
//! dev-dependency only, so atlas-probe's tests use the same builder as every crate above it.
//!
//! ⚠ No word naming a platform, its vendor or its identifiers appears here (atlas-probe's
//! tests/platform_free.rs holds it): whoever knows a platform's layout passes it in.

pub mod elf;
pub mod imports;
pub mod objdump;
