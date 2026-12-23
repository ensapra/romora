//! How programs seal a sign-in token before they store it, by the name entries use for it.

use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use base64::Engine;
use sha2::{Digest, Sha256};

/// Seals a token for a user name. `portable`: the program runs in portable mode. None when it
/// can't be made on this device.
type Seal = fn(token: &str, user: &str, portable: bool) -> Option<String>;

/// Every seal: `duckstation` fills `{ra.token_duckstation}` (named in `values::RA`).
pub const SEALS: &[(&str, Seal)] = &[("duckstation", |token, user, portable| {
    duckstation_machine_key(portable).map(|key| duckstation_seal(token, user, &key))
})];

/// DuckStation's machine part of the key: nothing in portable mode, `/etc/machine-id` on
/// Linux. None where Romora cannot read what DuckStation would (Windows outside portable
/// mode, which Romora never uses).
fn duckstation_machine_key(portable: bool) -> Option<Vec<u8>> {
    if portable {
        return Some(Vec::new());
    }
    if cfg!(target_os = "linux") {
        return std::fs::read("/etc/machine-id").ok().filter(|k| !k.is_empty());
    }
    None
}

/// DuckStation's `EncryptLoginToken`: SHA-256 of machine key + user name, hashed 100 more
/// times; AES-128-CBC with the first half as key and the second as IV, zero padded, base64.
fn duckstation_seal(token: &str, user: &str, machine_key: &[u8]) -> String {
    let mut key: [u8; 32] = Sha256::new().chain_update(machine_key).chain_update(user.as_bytes()).finalize().into();
    for _ in 0..100 {
        key = Sha256::digest(key).into();
    }
    let cipher = aes::Aes128::new(GenericArray::from_slice(&key[..16]));
    let mut data = token.as_bytes().to_vec();
    data.resize(data.len().div_ceil(16) * 16, 0);
    let mut prev: [u8; 16] = key[16..].try_into().expect("16 bytes");
    for chunk in data.chunks_mut(16) {
        for (b, p) in chunk.iter_mut().zip(prev) {
            *b ^= p;
        }
        let block = GenericArray::from_mut_slice(chunk);
        cipher.encrypt_block(block);
        prev.copy_from_slice(chunk);
    }
    base64::engine::general_purpose::STANDARD.encode(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_tokens_like_duckstation() {
        // Checked with: key = sha256 chain as above, then
        // `openssl enc -aes-128-cbc -nopad -K <key[..16]> -iv <key[16..]>` and base64.
        assert_eq!(duckstation_seal("abcdefghijklmnop", "player", b""), "SGscJDz7RypZ9aN5ohmzog==");
        // Not a multiple of the block size: zero padded to 32 bytes.
        assert_eq!(duckstation_seal("abcdefghijklmnopq", "player", b"machine\n").len(), 44);
        assert_ne!(duckstation_seal("abcdefghijklmnop", "player", b"m"), duckstation_seal("abcdefghijklmnop", "player", b""));
    }

    #[test]
    fn every_seal_is_a_known_placeholder() {
        for (name, _) in SEALS {
            assert!(crate::autosetup::values::RA.contains(&format!("ra.token_{name}").as_str()), "{name}");
        }
    }
}
