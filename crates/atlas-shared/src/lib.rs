//! What more than one layer computes, written once (decision-3): a symbol's NID ([`nid`]), Sony's
//! base64 alphabet it is written in ([`SCE_ALPHABET`]), sha256 in hex ([`sha256`], [`sha256_file`]),
//! the export names of a FreeBSD syscall ([`syscall_export_names`]), the bytes a C spelling occupies
//! ([`types`]), an ioctl command as FreeBSD's `ioccom.h` reads it ([`ioccom`]), the SCE values of
//! an ELF ([`sce`]), the platforms a store and a measured file name ([`platforms`]) and git
//! without the GIT_* variables ([`git`]). measured/'s conventions and models are atlas-format's
//! (decision-8). It depends on nothing of ours, and atlas-probe, which holds no platform knowledge,
//! never depends on it.
#![forbid(unsafe_code)]

pub mod git;
pub mod ioccom;
pub mod platforms;
pub mod sce;
pub mod scratch;
pub mod types;

/// Appended to a name before hashing: a public interoperability constant, not a key.
/// Published as `_nidSuffixKey` in OpenOrbis create-fself:
/// <https://github.com/OpenOrbis/create-fself/blob/master/pkg/oelf/OELFGenDynlibData.go#L32-L35>.
const NID_SUFFIX: [u8; 16] = [
    0x51, 0x8d, 0x64, 0xa6, 0x35, 0xde, 0xd8, 0xc1, 0xe6, 0xb0, 0x39, 0xb1, 0xc3, 0xe5, 0x52, 0x30,
];

/// Sony's base64 alphabet, which NIDs and a symbol's library and module ids are written in.
pub const SCE_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-";

/// A symbol's NID: the first 8 bytes of SHA-1(name + suffix), read little-endian, written as 11
/// characters of Sony's base64 alphabet: ten 6-bit digits from the top, then the low 4 bits
/// shifted into an eleventh.
pub fn nid(name: &str) -> String {
    use sha1::{Digest, Sha1};
    let digest = Sha1::new()
        .chain_update(name.as_bytes())
        .chain_update(NID_SUFFIX)
        .finalize();
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    let v = u64::from_le_bytes(first);
    let mut out: String = (0..10)
        .map(|i| char::from(SCE_ALPHABET[((v >> (58 - 6 * i)) & 63) as usize]))
        .collect();
    out.push(char::from(SCE_ALPHABET[((v & 15) << 2) as usize]));
    out
}

/// The export names that are the syscall FreeBSD's `syscalls.master` calls `name`: the name without
/// `sys_` and its leading underscores, bare or after `_`, `__` or `__sys_` (ps4-abi ABI-89). What a
/// kernel-table floor's `corroborated_by` NID must hash from: atlas-external's syscall table names
/// them and atlas-format's validator holds a file to them.
pub fn syscall_export_names(name: &str) -> Vec<String> {
    let core = name
        .strip_prefix("sys_")
        .unwrap_or(name)
        .trim_start_matches('_');
    if core.is_empty() {
        return Vec::new();
    }
    ["", "_", "__", "__sys_"]
        .iter()
        .map(|p| format!("{p}{core}"))
        .collect()
}

/// The sha256 of `bytes`, as 64 lowercase hex digits.
pub fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(bytes))
}

/// The sha256 of the file at `path`, read in pieces (an LLVM archive is over a gigabyte).
pub fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// NIDs ps4libdoc publishes beside their names (ps4-abi's external/ps4libdoc, firmware 9.00): a
    /// value this code did not make.
    #[test]
    fn nids_are_the_ones_ps4libdoc_publishes() {
        assert_eq!(nid("sceKernelLoadStartModule"), "wzvqT4UqKX8");
        assert_eq!(nid("pthread_setprio"), "a2P9wYGeZvc");
        assert_eq!(nid("__stack_chk_guard"), "f7uOxY9mM1U");
    }

    /// The control: the same hash without the suffix is not a NID.
    #[test]
    fn control_a_nid_without_the_suffix_differs() {
        use sha1::{Digest, Sha1};
        let bare = Sha1::digest(b"sceKernelLoadStartModule");
        let v = u64::from_le_bytes(bare[..8].try_into().expect("8 bytes"));
        let wrong: String = (0..10)
            .map(|i| char::from(SCE_ALPHABET[((v >> (58 - 6 * i)) & 63) as usize]))
            .collect();
        assert_ne!(&nid("sceKernelLoadStartModule")[..10], wrong);
    }

    #[test]
    fn sha256_of_nothing_is_the_known_one() {
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_ne!(sha256(b" "), sha256(b""));
    }

    /// A file is hashed as its bytes are; the control, a file one byte longer, is not.
    #[test]
    fn a_file_hashes_as_its_bytes() {
        let path = std::env::temp_dir().join(format!("atlas-shared-{}", std::process::id()));
        std::fs::write(&path, b"abc").expect("write");
        assert_eq!(sha256_file(&path), Ok(sha256(b"abc")));
        std::fs::write(&path, b"abcd").expect("write");
        assert_ne!(sha256_file(&path), Ok(sha256(b"abc")));
        std::fs::remove_file(&path).ok();
        assert!(sha256_file(&path).is_err());
    }
}
