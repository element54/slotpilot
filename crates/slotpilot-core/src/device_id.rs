//! Ids of track controllers, as the service and the profiles keep them.

/// An OSRP device's `uid` as everyone keeps and compares it: 2–16 hex
/// digits, an even number of them (OSRP section 4.1), in upper case, outer
/// spaces dropped; `None` for anything else.
pub fn normalize_uid(uid: &str) -> Option<String> {
    let uid = uid.trim();
    let valid = (2..=16).contains(&uid.len())
        && uid.len().is_multiple_of(2)
        && uid.bytes().all(|b| b.is_ascii_hexdigit());
    valid.then(|| uid.to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::normalize_uid;

    #[test]
    fn uids_are_kept_in_upper_case_without_outer_spaces() {
        assert_eq!(
            normalize_uid("7C1F0A93D2E4").as_deref(),
            Some("7C1F0A93D2E4")
        );
        assert_eq!(
            normalize_uid(" 7c1f0a93d2e4\n").as_deref(),
            Some("7C1F0A93D2E4")
        );
        assert_eq!(normalize_uid("ab").as_deref(), Some("AB"));
        assert_eq!(
            normalize_uid("0123456789abcdef").as_deref(),
            Some("0123456789ABCDEF")
        );
    }

    #[test]
    fn anything_but_2_to_16_hex_digits_in_pairs_is_no_uid() {
        for wrong in [
            "",
            "  ",
            "A",
            "ABC",
            "0123456789ABCDEF01",
            "7C1F 0A93",
            "7C1G",
            "osrp-7C1F",
            "+7C1F",
        ] {
            assert_eq!(normalize_uid(wrong), None, "{wrong:?}");
        }
    }
}
