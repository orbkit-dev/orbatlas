// Copyright (c) 2026 Mikołaj Mikołajczyk
// SPDX-License-Identifier: BSD-2-Clause

//! ATL-84: the C's own spelling of the types of other crates it holds (a local's [`Storage`], a
//! call's [`Jump`]), so that a caller's C can be kept on the person's machine and read back
//! ([`crate::c::Pseudo`] is `Serialize` and `Deserialize` for that alone). Nothing here writes.

use atlas_choices::annotations::{Register, Storage};
use atlas_image::image::Jump;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A [`Storage`] as kept: a register by its name.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum KeptStorage {
    Register { register: String, at: u64 },
    Stack { offset: i64 },
}

fn kept_storage(s: &Storage) -> KeptStorage {
    match *s {
        Storage::Register { register, at } => KeptStorage::Register {
            register: register.name().to_string(),
            at,
        },
        Storage::Stack { offset } => KeptStorage::Stack { offset },
    }
}

fn storage_of<E: serde::de::Error>(k: KeptStorage) -> Result<Storage, E> {
    Ok(match k {
        KeptStorage::Register { register, at } => Storage::Register {
            register: Register::named(&register)
                .ok_or_else(|| E::custom(format!("no register {register}")))?,
            at,
        },
        KeptStorage::Stack { offset } => Storage::Stack { offset },
    })
}

pub(crate) mod storage {
    use super::*;

    pub fn serialize<S: Serializer>(s: &Storage, out: S) -> Result<S::Ok, S::Error> {
        kept_storage(s).serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Storage, D::Error> {
        storage_of(KeptStorage::deserialize(d)?)
    }
}

pub(crate) mod storage_opt {
    use super::*;

    pub fn serialize<S: Serializer>(s: &Option<Storage>, out: S) -> Result<S::Ok, S::Error> {
        s.as_ref().map(kept_storage).serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Storage>, D::Error> {
        Option::<KeptStorage>::deserialize(d)?
            .map(storage_of)
            .transpose()
    }
}

/// A [`Jump`] as kept, field for field.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum KeptJump {
    Local(u64),
    Export {
        address: u64,
        nids: Vec<String>,
    },
    Import {
        nid: String,
        library: Option<String>,
    },
    Function {
        address: u64,
        end: u64,
        callers: usize,
    },
    Address(u64),
}

pub(crate) mod jump_opt {
    use super::*;

    pub fn serialize<S: Serializer>(j: &Option<Jump>, out: S) -> Result<S::Ok, S::Error> {
        j.as_ref()
            .map(|j| match j.clone() {
                Jump::Local(a) => KeptJump::Local(a),
                Jump::Export { address, nids } => KeptJump::Export { address, nids },
                Jump::Import { nid, library } => KeptJump::Import { nid, library },
                Jump::Function {
                    address,
                    end,
                    callers,
                } => KeptJump::Function {
                    address,
                    end,
                    callers,
                },
                Jump::Address(a) => KeptJump::Address(a),
            })
            .serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Jump>, D::Error> {
        Ok(Option::<KeptJump>::deserialize(d)?.map(|k| match k {
            KeptJump::Local(a) => Jump::Local(a),
            KeptJump::Export { address, nids } => Jump::Export { address, nids },
            KeptJump::Import { nid, library } => Jump::Import { nid, library },
            KeptJump::Function {
                address,
                end,
                callers,
            } => Jump::Function {
                address,
                end,
                callers,
            },
            KeptJump::Address(a) => Jump::Address(a),
        }))
    }
}
