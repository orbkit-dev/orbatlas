// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! The kernel interfaces one image uses (ATL-88 stage 2): its syscall stubs and the direct calls
//! of them ([`stubs`]), over every function start of the image, exported or not; and every import
//! with its call sites counted by class ([`imports`]).

pub mod imports;
pub mod stubs;
