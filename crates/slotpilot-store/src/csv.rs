//! CSV for spreadsheets (RFC 4180), as every export writes it: fields with
//! a comma, quote or line break are quoted, quotes doubled. Names may come
//! from guests without a login, so a field that a spreadsheet would take
//! for a formula (one beginning with `=`, `+`, `-`, `@`, a tab or a
//! carriage return) gets a `'` in front, unless it is a plain number such
//! as `-1.5`.

/// One field of a CSV line, made safe and quoted if it needs to be.
pub fn csv_field(text: &str) -> String {
    let starts_formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let text = if starts_formula && !is_plain_number(text) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// One CSV line of `fields`, each through [`csv_field`], ended by CRLF.
pub fn csv_row(fields: &[String]) -> String {
    let mut line = fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",");
    line.push_str("\r\n");
    line
}

/// Whether `text` is a number as the exports write them: a sign, digits
/// and maybe a decimal point with more digits.
fn is_plain_number(text: &str) -> bool {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    !whole.is_empty()
        && !fraction.is_empty()
        && whole.bytes().all(|byte| byte.is_ascii_digit())
        && fraction.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_quoted_where_needed() {
        assert_eq!(csv_field("Anna"), "Anna");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("two\nlines"), "\"two\nlines\"");
        assert_eq!(csv_field(""), "");
    }

    #[test]
    fn what_a_spreadsheet_would_take_for_a_formula_is_made_text() {
        assert_eq!(
            csv_field("=HYPERLINK(\"http://x\",\"y\")"),
            "\"'=HYPERLINK(\"\"http://x\"\",\"\"y\"\")\""
        );
        assert_eq!(csv_field("=1+1"), "'=1+1");
        assert_eq!(csv_field("+49 170"), "'+49 170");
        assert_eq!(csv_field("-x"), "'-x");
        assert_eq!(csv_field("-"), "'-");
        assert_eq!(csv_field("@SUM(A1:A9)"), "'@SUM(A1:A9)");
        assert_eq!(csv_field("\t=1"), "'\t=1");
        assert_eq!(csv_field("\r=1"), "\"'\r=1\"");
        assert_eq!(csv_field("-1e5"), "'-1e5");
        assert_eq!(csv_field("-inf"), "'-inf");
        assert_eq!(csv_field("-1."), "'-1.");
        // Numbers stay numbers.
        assert_eq!(csv_field("-1.5"), "-1.5");
        assert_eq!(csv_field("-3"), "-3");
        assert_eq!(csv_field("+2.250"), "+2.250");
        assert_eq!(csv_field("12.5"), "12.5");
        assert_eq!(csv_field("a=b"), "a=b");
    }

    #[test]
    fn a_row_ends_with_crlf() {
        let row = csv_row(&["=x".to_owned(), "1".to_owned(), "a,b".to_owned()]);
        assert_eq!(row, "'=x,1,\"a,b\"\r\n");
    }
}
