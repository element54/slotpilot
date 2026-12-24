//! Details other programs keep as XML in a column.

use roxmltree::{Document, Node, ParsingOptions};

/// More than any real one; the parser keeps nodes in one list, so depth
/// alone does no harm.
const MOST_NODES: u32 = 200_000;

/// Reads `text`, without document types and their entities. `None` if it is
/// no XML.
pub(crate) fn parse(text: &str) -> Option<Document<'_>> {
    let options = ParsingOptions {
        allow_dtd: false,
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text.trim_start(), options).ok()
}

/// The elements right below `node` with this name.
pub(crate) fn children<'a, 'i>(
    node: Node<'a, 'i>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |child| child.has_tag_name(name))
}

/// The text of the first element right below `node` with this name.
pub(crate) fn text<'a>(node: Node<'a, '_>, name: &'static str) -> Option<&'a str> {
    let text = children(node, name).next()?.text()?.trim();
    (!text.is_empty()).then_some(text)
}

pub(crate) fn number<T: std::str::FromStr>(node: Node<'_, '_>, name: &'static str) -> Option<T> {
    text(node, name)?.parse().ok()
}

/// An attribute with something in it.
pub(crate) fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    let value = node.attribute(name)?.trim();
    (!value.is_empty()).then_some(value)
}

pub(crate) fn attribute_number<T: std::str::FromStr>(node: Node<'_, '_>, name: &str) -> Option<T> {
    attribute(node, name)?.parse().ok()
}

/// Whether an attribute says `true`.
pub(crate) fn yes(node: Node<'_, '_>, name: &str) -> bool {
    attribute(node, name).is_some_and(|value| value.eq_ignore_ascii_case("true"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deep_long_and_tricky_xml_does_no_harm() {
        let deep = "<a>".repeat(150_000) + &"</a>".repeat(150_000);
        assert!(parse(&deep).is_some());
        assert!(parse(&"<a>".repeat(1_000_000)).is_none());
        let many = format!("<a>{}</a>", "<b/>".repeat(300_000));
        assert!(parse(&many).is_none());
        let entities = r#"<!DOCTYPE a [<!ENTITY b "bbbb">]><a>&b;</a>"#;
        assert!(parse(entities).is_none());
        assert!(parse("").is_none());
        assert!(parse("<a").is_none());
    }

    #[test]
    fn values_are_found_and_empty_ones_are_none() {
        let doc = parse("<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\r\n<i><n> 7 </n><e></e><d a=\"\" b=\"3\"/></i>").unwrap();
        let root = doc.root_element();
        assert_eq!(number::<u32>(root, "n"), Some(7));
        assert_eq!(text(root, "e"), None);
        let d = children(root, "d").next().unwrap();
        assert_eq!(attribute(d, "a"), None);
        assert_eq!(attribute_number::<u32>(d, "b"), Some(3));
        assert_eq!(attribute_number::<u32>(d, "c"), None);
    }
}
