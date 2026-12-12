//! Keys and proofs (section 7 of the specification): a protected action
//! (`UPDATE BEGIN`, `BOOTLOADER`, `KEY set` while the device has a key,
//! `KEY clear`, `SET END` with a setting marked `auth=1`) carries a proof,
//! HMAC-SHA256 with the device's key over the nonce `AUTH hmac` gave, the
//! device's uid, a line end and the text of the action. A proof is good for
//! the one action it names, once.

use std::fmt;

use sha2::{Digest, Sha256};

/// Bytes of a key.
pub const KEY_LEN: usize = 32;
/// Bytes of a nonce.
pub const NONCE_LEN: usize = 16;
/// The block size of SHA-256, for HMAC.
const BLOCK: usize = 64;

/// HMAC-SHA256 (RFC 2104) of `message` with `key`.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.map(|b| b ^ byte);
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Bytes as upper-case hex digits.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

/// Hex digits (either case) as bytes; `None` for anything else.
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

/// The upper-case hex SHA-256 of `bytes`, e.g. of a firmware image.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// A device's key: 32 random bytes shared by the device and the host.
#[derive(Clone, PartialEq, Eq)]
pub struct Key([u8; KEY_LEN]);

impl Key {
    pub fn new(bytes: [u8; KEY_LEN]) -> Key {
        Key(bytes)
    }

    /// A new key from the system's cryptographic random source.
    pub fn random() -> Key {
        let mut bytes = [0u8; KEY_LEN];
        getrandom::fill(&mut bytes).expect("the OS random number generator works");
        Key(bytes)
    }

    /// A key given as 64 hex digits, either case.
    pub fn from_hex(text: &str) -> Option<Key> {
        let bytes = from_hex(text.trim())?;
        Some(Key(bytes.try_into().ok()?))
    }

    /// The key as 64 upper-case hex digits, as `KEY set` sends it.
    pub fn to_hex(&self) -> String {
        hex(&self.0)
    }

    pub fn bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for Key {
    /// Never the key itself, so it ends up in no log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(…)")
    }
}

/// A protected action, as its proof names it (section 7.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// `UPDATE BEGIN` of the image with this SHA-256.
    Update {
        sha256: String,
    },
    Bootloader,
    /// `KEY set` of this new key.
    KeySet(Key),
    KeyClear,
    /// `SET END` with these changes collected (`key`, value as sent but
    /// unquoted).
    Set(Vec<(String, String)>),
}

impl Action {
    /// The text the proof covers, each line ending in `\n`.
    pub fn text(&self) -> String {
        match self {
            Action::Update { sha256 } => format!("UPDATE {}\n", sha256.to_ascii_uppercase()),
            Action::Bootloader => "BOOTLOADER\n".into(),
            Action::KeySet(key) => format!("KEY set {}\n", key.to_hex()),
            Action::KeyClear => "KEY clear\n".into(),
            Action::Set(changes) => {
                let mut changes: Vec<&(String, String)> = changes.iter().collect();
                changes.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
                let mut text = String::from("SET\n");
                for (key, value) in changes {
                    text.push_str(&format!("{key}={value}\n"));
                }
                text
            }
        }
    }
}

/// The proof of `action` for the nonce `nonce` of the device `uid`, as 64
/// upper-case hex digits.
pub fn proof(key: &Key, nonce: &[u8], uid: &str, action: &Action) -> String {
    let mut message = nonce.to_vec();
    message.extend_from_slice(uid.as_bytes());
    message.push(b'\n');
    message.extend_from_slice(action.text().as_bytes());
    hex(&hmac_sha256(key.bytes(), &message))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UID: &str = "7C1F0A93D2E4";

    fn key1() -> Key {
        Key::new(std::array::from_fn(|i| i as u8))
    }

    fn key2() -> Key {
        Key::from_hex("f0e1d2c3b4a5968778695a4b3c2d1e0f00112233445566778899aabbccddeeff").unwrap()
    }

    fn nonce(text: &str) -> Vec<u8> {
        from_hex(text).unwrap()
    }

    #[test]
    fn hmac_matches_rfc_4231() {
        let cases: [(Vec<u8>, &[u8], &str); 4] = [
            (
                vec![0x0b; 20],
                b"Hi There",
                "B0344C61D8DB38535CA8AFCEAF0BF12B881DC200C9833DA726E9376C2E32CFF7",
            ),
            (
                b"Jefe".to_vec(),
                b"what do ya want for nothing?",
                "5BDCC146BF60754E6A042426089575C75A003F089D2739839DEC58B964EC3843",
            ),
            (
                vec![0xaa; 20],
                &[0xdd; 50],
                "773EA91E36800E46854DB8EBD09181A72959098B3EF8C122D9635514CED565FE",
            ),
            (
                vec![0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First",
                "60E431591EE0B67F0D8A26AACBF5B77F8E0BC6213728C5140546040F0EE37F54",
            ),
        ];
        for (key, message, expected) in cases {
            assert_eq!(hex(&hmac_sha256(&key, message)), expected);
        }
    }

    #[test]
    fn proofs_match_the_session_vectors() {
        let cases = [
            // settings-auth.txt: one change.
            (
                key1(),
                "9F3C51A2E07B44D1C8A6F2B0915E3D7A",
                Action::Set(vec![("radios".into(), "ble".into())]),
                "00c81c654cb27cd4203b7e21f89e168497e24d15bf6959f8e8210caa5e32510c",
            ),
            // settings-auth.txt: several, sorted by key.
            (
                key1(),
                "D41C8A6F2B0915E3D7A9F3C51A2E07B4",
                Action::Set(vec![
                    ("radios".into(), "wifi".into()),
                    ("beeps".into(), "start,end".into()),
                    ("brightness".into(), "80".into()),
                ]),
                "4359146b28fe49ab421a7472506d4812c5b92fcd6747dbc6deffd9f209c54619",
            ),
            // auth.txt: a new key, proved with the old one.
            (
                key1(),
                "6BC1BEE22E409F96E93D7E117393172A",
                Action::KeySet(key2()),
                "C349ED5A642C175B26A0A299F4DFEDEAEB6E6198069DF4E26B4EEED08BFCF85A",
            ),
            (
                key2(),
                "30C81C46A35CE411E5FBC1191A0A52EF",
                Action::KeyClear,
                "12028e02d56ec6a7c1cfc95c109bc75681246cdc9a61173346cd04e93726b76a",
            ),
            // update.txt.
            (
                key1(),
                "0F1E2D3C4B5A69788796A5B4C3D2E1F0",
                Action::Update {
                    sha256: "00B8E9EBB25905A34F5EE6C2658750E4C7B59B7B2CEA7DB452B8C3D044843F96"
                        .into(),
                },
                "afffbf3a10fbe72b8f08f2593884ab083837b0ff10f7993fe1ef23a6917914d8",
            ),
        ];
        for (key, nonce_hex, action, expected) in cases {
            assert_eq!(
                proof(&key, &nonce(nonce_hex), UID, &action),
                expected.to_ascii_uppercase(),
                "{action:?}"
            );
        }
    }

    #[test]
    fn the_test_image_has_the_sha256_of_the_vectors() {
        let image: Vec<u8> = "OSRP test image, version 0.2.0. "
            .bytes()
            .cycle()
            .take(300)
            .collect();
        assert_eq!(
            sha256_hex(&image),
            "00B8E9EBB25905A34F5EE6C2658750E4C7B59B7B2CEA7DB452B8C3D044843F96"
        );
    }

    #[test]
    fn keys_read_hex_of_either_case_and_never_show_in_debug() {
        assert_eq!(Key::from_hex(&key1().to_hex().to_lowercase()), Some(key1()));
        assert_eq!(Key::from_hex("00"), None);
        assert_eq!(Key::from_hex(&"G".repeat(64)), None);
        assert_eq!(format!("{:?}", key1()), "Key(…)");
        assert_ne!(Key::random(), Key::random());
    }
}
