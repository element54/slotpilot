//! Bytes as hex text, and random bytes from the operating system.

use std::fmt::Write;

/// `bytes` as lower-case hex digits, e.g. `"0aff"`.
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// `bytes` as lower-case hex digits, a space between bytes, e.g. `"0a ff"`.
pub fn spaced_hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 3);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            text.push(' ');
        }
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// `N` bytes from the operating system's cryptographic random source.
///
/// # Panics
///
/// If the operating system has no random source, which the service cannot
/// run without.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the OS random number generator works");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_writes_two_lower_case_digits_per_byte() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00, 0x0a, 0xff, 0x5b]), "000aff5b");
    }

    #[test]
    fn spaced_hex_puts_a_space_between_bytes() {
        assert_eq!(spaced_hex(&[]), "");
        assert_eq!(spaced_hex(&[0x0a]), "0a");
        assert_eq!(spaced_hex(&[0x0a, 0xff, 0x00]), "0a ff 00");
    }

    #[test]
    fn random_bytes_differ_between_calls() {
        assert_ne!(random_bytes::<16>(), random_bytes::<16>());
        assert_eq!(random_bytes::<0>(), [0u8; 0]);
    }
}
