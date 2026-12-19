//! Making an uploaded SVG image safe to serve. An SVG is a document that
//! may hold scripts, event handlers, HTML, links and references to other
//! files; a browser opening it on its own (not as an `<img>`) would run or
//! load them. So an SVG is parsed and written again with only what draws:
//! an allow-list of SVG elements and attributes, references only within
//! the image (`#id`) or to an embedded JPEG, PNG or WebP image, and style
//! sheets without `@import` or addresses. Everything else is left out:
//! scripts, `on…` attributes, `foreignObject`, animations (they could set
//! a link), elements and attributes of other namespaces (an editor's
//! notes), comments and processing instructions. A document type with
//! declarations of its own (entities) is refused, as is anything that is
//! no well-formed SVG document.

use std::fmt;
use std::fmt::Write as _;

use roxmltree::{Document, Node, ParsingOptions};

/// The namespace of SVG elements.
const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// The namespace of `xlink:href`.
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
/// The namespace of `xml:space` and `xml:lang`.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// The most nodes (elements, attributes are not counted, texts) an SVG may
/// have: far more than any drawing needs, and a bound on the work.
const MAX_NODES: u32 = 500_000;

/// The SVG elements kept: shapes, text, structure, paint servers, clips,
/// masks, markers, filters and embedded raster images.
const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "title",
    "desc",
    "switch",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "image",
    "style",
    "linearGradient",
    "radialGradient",
    "stop",
    "pattern",
    "clipPath",
    "mask",
    "marker",
    "filter",
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence",
];

/// The attributes kept (without a namespace), besides `href`: geometry,
/// presentation and the settings of the elements above.
const ATTRIBUTES: &[&str] = &[
    "id",
    "class",
    "style",
    "lang",
    "transform",
    "viewBox",
    "preserveAspectRatio",
    "version",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "fx",
    "fy",
    "fr",
    "width",
    "height",
    "d",
    "points",
    "pathLength",
    "dx",
    "dy",
    "rotate",
    "textLength",
    "lengthAdjust",
    "startOffset",
    "method",
    "spacing",
    "side",
    "path",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-opacity",
    "opacity",
    "color",
    "display",
    "visibility",
    "overflow",
    "clip",
    "clip-path",
    "clip-rule",
    "mask",
    "filter",
    "marker-start",
    "marker-mid",
    "marker-end",
    "paint-order",
    "vector-effect",
    "mix-blend-mode",
    "isolation",
    "shape-rendering",
    "text-rendering",
    "image-rendering",
    "color-interpolation",
    "color-interpolation-filters",
    "color-rendering",
    "font",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "text-anchor",
    "text-decoration",
    "dominant-baseline",
    "alignment-baseline",
    "baseline-shift",
    "letter-spacing",
    "word-spacing",
    "writing-mode",
    "direction",
    "unicode-bidi",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "offset",
    "stop-color",
    "stop-opacity",
    "patternUnits",
    "patternContentUnits",
    "patternTransform",
    "clipPathUnits",
    "maskUnits",
    "maskContentUnits",
    "markerUnits",
    "markerWidth",
    "markerHeight",
    "refX",
    "refY",
    "orient",
    "filterUnits",
    "primitiveUnits",
    "in",
    "in2",
    "result",
    "stdDeviation",
    "mode",
    "operator",
    "k1",
    "k2",
    "k3",
    "k4",
    "values",
    "type",
    "tableValues",
    "slope",
    "intercept",
    "amplitude",
    "exponent",
    "offset",
    "flood-color",
    "flood-opacity",
    "lighting-color",
    "radius",
    "baseFrequency",
    "numOctaves",
    "seed",
    "stitchTiles",
    "scale",
    "xChannelSelector",
    "yChannelSelector",
    "order",
    "kernelMatrix",
    "kernelUnitLength",
    "divisor",
    "bias",
    "targetX",
    "targetY",
    "edgeMode",
    "preserveAlpha",
    "surfaceScale",
    "diffuseConstant",
    "specularConstant",
    "specularExponent",
    "azimuth",
    "elevation",
    "z",
    "pointsAtX",
    "pointsAtY",
    "pointsAtZ",
    "limitingConeAngle",
    "media",
    "systemLanguage",
];

/// Why an SVG image was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgError {
    /// Not UTF-8 text.
    NotText,
    /// A document type that declares entities or other things of its own.
    Declarations,
    /// Not well-formed XML, or too large a tree.
    Malformed(String),
    /// The document's root is no SVG `svg` element.
    NotSvg,
}

impl fmt::Display for SvgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SvgError::NotText => write!(f, "the SVG image is not UTF-8 text"),
            SvgError::Declarations => {
                write!(
                    f,
                    "the SVG image declares entities or other things of its own"
                )
            }
            SvgError::Malformed(why) => write!(f, "the SVG image is not well-formed: {why}"),
            SvgError::NotSvg => write!(f, "the image is no SVG drawing"),
        }
    }
}

impl std::error::Error for SvgError {}

/// Whether `bytes` look like an SVG image: text (after a byte order mark
/// and blanks) beginning with `<` that has an `<svg` element. Whether it
/// really is one, [`sanitize`] finds out.
pub fn looks_like_svg(bytes: &[u8]) -> bool {
    let text = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let start = text.iter().position(|byte| !byte.is_ascii_whitespace());
    start.is_some_and(|start| text[start] == b'<')
        && text.windows(4).any(|window| window == b"<svg")
}

/// The SVG image written again with only what draws (see the module).
pub fn sanitize(bytes: &[u8]) -> Result<Vec<u8>, SvgError> {
    let text = std::str::from_utf8(bytes).map_err(|_| SvgError::NotText)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // A document type naming the SVG DTD is common and harmless (it is
    // never loaded); one with declarations of its own is refused.
    if declares_things(text)? {
        return Err(SvgError::Declarations);
    }
    let options = ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options)
        .map_err(|error| SvgError::Malformed(error.to_string()))?;
    let root = document.root_element();
    if !is_svg(root, "svg") {
        return Err(SvgError::NotSvg);
    }
    let mut out = String::with_capacity(text.len().min(1 << 20));
    write_element(root, true, &mut out);
    out.push('\n');
    Ok(out.into_bytes())
}

/// Whether a document type has declarations of its own (`[…]`), or an
/// entity is declared anywhere; an error if a document type never ends.
/// Every `<!DOCTYPE` is looked at, also one in a comment, so none hides.
fn declares_things(text: &str) -> Result<bool, SvgError> {
    if text.contains("<!ENTITY") {
        return Ok(true);
    }
    for (start, _) in text.match_indices("<!DOCTYPE") {
        let mut quote = None;
        let mut ended = false;
        for ch in text[start..].chars() {
            match (quote, ch) {
                (Some(open), _) if ch == open => quote = None,
                (Some(_), _) => {}
                (None, '"' | '\'') => quote = Some(ch),
                (None, '[') => return Ok(true),
                (None, '>') => {
                    ended = true;
                    break;
                }
                _ => {}
            }
        }
        if !ended {
            return Err(SvgError::Malformed(
                "the document type does not end".to_owned(),
            ));
        }
    }
    Ok(false)
}

fn is_svg(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element()
        && node.tag_name().namespace() == Some(SVG_NS)
        && node.tag_name().name() == name
}

/// Writes `node`, an element on the allow-list, with its allowed
/// attributes and children.
fn write_element(node: Node<'_, '_>, root: bool, out: &mut String) {
    let name = node.tag_name().name();
    out.push('<');
    out.push_str(name);
    if root {
        let _ = write!(out, " xmlns=\"{SVG_NS}\"");
    }
    for attribute in node.attributes() {
        let local = attribute.name();
        let value = attribute.value();
        let written = match attribute.namespace() {
            None if local == "href" => safe_href(name, value).then_some("href"),
            None if ATTRIBUTES.contains(&local) => safe_value(value).then_some(local),
            Some(XLINK_NS) if local == "href" => safe_href(name, value).then_some("href"),
            Some(XML_NS) if local == "space" => Some("xml:space"),
            Some(XML_NS) if local == "lang" => Some("xml:lang"),
            _ => None,
        };
        if let Some(written) = written {
            let _ = write!(out, " {written}=\"");
            escape(value, true, out);
            out.push('"');
        }
    }
    let children: Vec<_> = node
        .children()
        .filter(|child| {
            child.is_text()
                || (child.is_element()
                    && child.tag_name().namespace() == Some(SVG_NS)
                    && ELEMENTS.contains(&child.tag_name().name()))
        })
        .collect();
    if children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for child in children {
        if child.is_text() {
            let text = child.text().unwrap_or_default();
            // A style sheet must not load anything; one that might is left
            // out whole.
            if name != "style" || safe_value(text) {
                escape(text, false, out);
            }
        } else {
            write_element(child, false, out);
        }
    }
    let _ = write!(out, "</{name}>");
}

/// Whether a link may stay: one to a part of the image, or an embedded
/// raster image on `<image>`.
fn safe_href(element: &str, value: &str) -> bool {
    let value = value.trim();
    if value.starts_with('#') {
        return element != "image";
    }
    element == "image" && is_embedded_raster(value)
}

/// Whether `value` is a `data:` address of a Base64 JPEG, PNG or WebP image.
fn is_embedded_raster(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    ["image/png", "image/jpeg", "image/jpg", "image/webp"]
        .iter()
        .any(|mime| lower.starts_with(&format!("data:{mime};base64,")))
        && value.split_once(',').is_some_and(|(_, data)| {
            data.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"+/=\r\n\t ".contains(&byte))
        })
}

/// Whether an attribute value or a style sheet loads nothing and runs
/// nothing: every `url(…)` points into the image, and there is no
/// `@import`, script address, CSS escape (which could hide either) or
/// old browser extension.
fn safe_value(value: &str) -> bool {
    let compact: String = value
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    const FORBIDDEN: [&str; 7] = [
        "@import",
        "javascript:",
        "vbscript:",
        "expression(",
        "behavior:",
        "-moz-binding",
        "\\",
    ];
    if FORBIDDEN
        .iter()
        .any(|forbidden| compact.contains(forbidden))
    {
        return false;
    }
    compact.match_indices("url(").all(|(at, _)| {
        let target = compact[at + 4..].trim_start_matches(['"', '\'']);
        target.starts_with('#')
    })
}

/// Escapes text for XML: `&` and `<` always, `>` too, and `"` in
/// attribute values (written in double quotes), with line breaks and tabs
/// there kept as they are.
fn escape(text: &str, attribute: bool, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attribute => out.push_str("&quot;"),
            '\n' if attribute => out.push_str("&#10;"),
            '\r' if attribute => out.push_str("&#13;"),
            '\t' if attribute => out.push_str("&#9;"),
            ch => out.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(svg: &str) -> String {
        String::from_utf8(sanitize(svg.as_bytes()).unwrap()).unwrap()
    }

    /// The sanitized image parses again, as SVG.
    fn reparses(svg: &str) {
        let document = Document::parse(svg).unwrap();
        assert!(is_svg(document.root_element(), "svg"), "{svg}");
    }

    const OPEN: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">"#;

    fn svg(inner: &str) -> String {
        format!("{OPEN}{inner}</svg>")
    }

    #[test]
    fn a_harmless_drawing_keeps_what_it_draws() {
        let drawing = svg(concat!(
            r##"<defs><linearGradient id="g"><stop offset="0" stop-color="#f00"/></linearGradient></defs>"##,
            r##"<rect x="1" y="1" width="8" height="8" fill="url(#g)" style="stroke: url('#g'); stroke-width: 2"/>"##,
            r#"<text x="5" y="5" font-family="sans-serif">GT3 &amp; more</text>"#,
            r##"<use href="#g"/>"##,
        ));
        let cleaned = clean(&drawing);
        reparses(&cleaned);
        assert!(
            cleaned.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">"#)
        );
        for kept in [
            r##"<stop offset="0" stop-color="#f00"/>"##,
            r##"fill="url(#g)""##,
            r##"style="stroke: url('#g'); stroke-width: 2""##,
            "GT3 &amp; more",
            r##"<use href="#g"/>"##,
        ] {
            assert!(cleaned.contains(kept), "{kept} in {cleaned}");
        }
    }

    #[test]
    fn scripts_are_left_out() {
        let cleaned = clean(&svg(
            r#"<script>alert(1)</script><script xlink:href="https://evil.example/x.js" xmlns:xlink="http://www.w3.org/1999/xlink"/><circle r="2"/>"#,
        ));
        reparses(&cleaned);
        assert!(!cleaned.contains("script"), "{cleaned}");
        assert!(!cleaned.contains("alert"), "{cleaned}");
        assert!(cleaned.contains(r#"<circle r="2"/>"#), "{cleaned}");
    }

    #[test]
    fn event_attributes_are_left_out() {
        let cleaned = clean(
            r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><rect onclick="alert(2)" OnMouseOver="alert(3)" width="1"/></svg>"#,
        );
        reparses(&cleaned);
        assert!(!cleaned.to_lowercase().contains("on"), "{cleaned}");
        assert!(!cleaned.contains("alert"), "{cleaned}");
        assert!(cleaned.contains(r#"<rect width="1"/>"#), "{cleaned}");
    }

    #[test]
    fn foreign_objects_animations_and_links_are_left_out() {
        let cleaned = clean(&svg(concat!(
            r#"<foreignObject><body xmlns="http://www.w3.org/1999/xhtml"><iframe src="https://evil.example"/></body></foreignObject>"#,
            r#"<a href="https://evil.example"><rect width="1"/></a>"#,
            r#"<set attributeName="href" to="javascript:alert(1)"/>"#,
            r#"<animate attributeName="fill" values="red"/>"#,
        )));
        reparses(&cleaned);
        for gone in [
            "foreignObject",
            "iframe",
            "evil",
            "<a",
            "set",
            "animate",
            "javascript",
        ] {
            assert!(!cleaned.contains(gone), "{gone} in {cleaned}");
        }
    }

    #[test]
    fn links_out_of_the_image_are_left_out() {
        let cleaned = clean(&svg(concat!(
            r#"<use href="https://evil.example/sprite.svg#a"/>"#,
            r#"<use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="javascript:alert(1)"/>"#,
            r#"<use href=" JavaScript:alert(1)"/>"#,
            r#"<image href="https://evil.example/track.png"/>"#,
            r#"<image href="data:image/svg+xml;base64,PHN2Zy8+"/>"#,
            r#"<image href="file:///etc/passwd"/>"#,
            r##"<image href="#local"/>"##,
        )));
        reparses(&cleaned);
        assert!(!cleaned.contains("href"), "{cleaned}");
    }

    #[test]
    fn embedded_raster_images_and_local_links_stay() {
        let cleaned = clean(&svg(concat!(
            r#"<image width="1" height="1" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="data:image/png;base64,iVBORw0KGgo="/>"#,
            r##"<use xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="#shape"/>"##,
        )));
        reparses(&cleaned);
        assert!(
            cleaned.contains(r#"href="data:image/png;base64,iVBORw0KGgo=""#),
            "{cleaned}"
        );
        assert!(cleaned.contains(r##"<use href="#shape"/>"##), "{cleaned}");
        // A data address with more than Base64 in it is no plain image.
        let cleaned = clean(&svg(
            r#"<image href="data:image/png;base64,iV&quot;);background:url(https://evil.example)"/>"#,
        ));
        assert!(!cleaned.contains("href"), "{cleaned}");
    }

    #[test]
    fn styles_that_load_or_run_something_are_left_out() {
        let cleaned = clean(&svg(concat!(
            r#"<rect width="1" fill="url(https://evil.example/p.svg#x)"/>"#,
            r#"<rect width="2" style="fill: URL( 'http://evil.example' )"/>"#,
            r#"<rect width="3" style="background: u\72l(http://evil.example)"/>"#,
            r#"<rect width="4" filter="url(&quot;//evil.example/f.svg#x&quot;)"/>"#,
            r#"<rect width="5" style="fill: expression(alert(1))"/>"#,
        )));
        reparses(&cleaned);
        assert!(!cleaned.contains("evil"), "{cleaned}");
        assert!(!cleaned.contains("expression"), "{cleaned}");
        assert!(!cleaned.contains("style"), "{cleaned}");
        assert!(cleaned.contains(r#"<rect width="5"/>"#), "{cleaned}");
    }

    #[test]
    fn style_sheets_that_import_or_load_are_emptied() {
        let cleaned = clean(&svg(concat!(
            r#"<style>@import url(https://evil.example/a.css); .a { fill: red }</style>"#,
            r#"<style>@font-face { src: url(https://evil.example/f.woff) }</style>"#,
            r#"<style>.b { fill: url(#g) } .c > .d { fill: blue }</style>"#,
        )));
        reparses(&cleaned);
        assert!(!cleaned.contains("evil"), "{cleaned}");
        assert!(!cleaned.contains("import"), "{cleaned}");
        assert!(
            cleaned.contains("<style>.b { fill: url(#g) } .c &gt; .d { fill: blue }</style>"),
            "{cleaned}"
        );
    }

    #[test]
    fn entity_declarations_are_refused() {
        let laughs = concat!(
            r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY lol "lol">"#,
            r#"<!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">]>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><text>&lol2;</text></svg>"#,
        );
        assert_eq!(sanitize(laughs.as_bytes()), Err(SvgError::Declarations));
        let external = concat!(
            r#"<!DOCTYPE svg [<!ENTITY xxe SYSTEM "file:///etc/passwd">]>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><text>&xxe;</text></svg>"#,
        );
        assert_eq!(sanitize(external.as_bytes()), Err(SvgError::Declarations));
        let hidden = concat!(
            "<!-- <!DOCTYPE svg> -->",
            r#"<!DOCTYPE svg [<!ENTITY a "b">]>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"><text>&a;</text></svg>"#,
        );
        assert_eq!(sanitize(hidden.as_bytes()), Err(SvgError::Declarations));
    }

    #[test]
    fn a_plain_document_type_is_fine_and_left_out() {
        let svg = concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>"#,
            "\n<!-- Generator: an editor -->\n",
            r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape" inkscape:version="1.3"><inkscape:grid/><?xml-stylesheet href="https://evil.example/a.css"?><path d="M0 0L1 1"/></svg>"#,
        );
        let cleaned = clean(svg);
        assert_eq!(
            cleaned,
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0L1 1\"/></svg>\n"
        );
        // An undeclared entity is no well-formed XML.
        let undeclared = r#"<svg xmlns="http://www.w3.org/2000/svg"><text>&nbsp;</text></svg>"#;
        assert!(matches!(
            sanitize(undeclared.as_bytes()),
            Err(SvgError::Malformed(_))
        ));
    }

    #[test]
    fn other_documents_are_refused() {
        assert_eq!(sanitize(b"\xff\xfe<\0s\0"), Err(SvgError::NotText));
        assert!(matches!(
            sanitize(b"<svg xmlns=\"http://www.w3.org/2000/svg\">"),
            Err(SvgError::Malformed(_))
        ));
        // Without the SVG namespace, a browser shows no drawing.
        assert_eq!(sanitize(b"<svg/>"), Err(SvgError::NotSvg));
        assert_eq!(
            sanitize(b"<html xmlns=\"http://www.w3.org/1999/xhtml\"><svg/></html>"),
            Err(SvgError::NotSvg)
        );
    }

    #[test]
    fn values_are_escaped_when_written_again() {
        let cleaned = clean(&svg(
            r#"<text x="1" font-family="a &quot;b&quot; &lt;c&gt;">1 &lt; 2 &amp;&amp; <![CDATA[3 > 2 </text><script>]]></text>"#,
        ));
        reparses(&cleaned);
        assert!(
            cleaned.contains(r#"font-family="a &quot;b&quot; &lt;c&gt;""#),
            "{cleaned}"
        );
        assert!(
            cleaned.contains("1 &lt; 2 &amp;&amp; 3 &gt; 2 &lt;/text&gt;&lt;script&gt;"),
            "{cleaned}"
        );
    }

    /// What an image draws: its elements in order, each with its
    /// attributes, and its texts that are not blank.
    fn drawn(svg: &str) -> Vec<String> {
        let document = Document::parse(svg).unwrap();
        document
            .descendants()
            .filter_map(|node| {
                if node.is_element() {
                    let mut attributes: Vec<_> = node
                        .attributes()
                        .map(|attribute| format!("{}={}", attribute.name(), attribute.value()))
                        .collect();
                    attributes.sort();
                    Some(format!(
                        "<{} {}>",
                        node.tag_name().name(),
                        attributes.join(" ")
                    ))
                } else {
                    node.text()
                        .filter(|text| node.is_text() && !text.trim().is_empty())
                        .map(str::to_owned)
                }
            })
            .collect()
    }

    /// The images of the certificate designs built in, which the UI copies
    /// into a design of one's own by putting them, lose nothing when made
    /// safe, so the copy looks as the design built in.
    #[test]
    fn the_images_of_the_certificate_designs_built_in_are_kept_whole() {
        let folder =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/public/certificates");
        let mut images = 0;
        for design in std::fs::read_dir(&folder).unwrap() {
            for file in std::fs::read_dir(design.unwrap().path()).unwrap() {
                let path = file.unwrap().path();
                if path.extension().is_none_or(|extension| extension != "svg") {
                    continue;
                }
                let original = std::fs::read_to_string(&path).unwrap();
                let cleaned = clean(&original);
                assert_eq!(drawn(&cleaned), drawn(&original), "{}", path.display());
                images += 1;
            }
        }
        assert!(images > 0, "no images in {}", folder.display());
    }

    #[test]
    fn svg_is_told_apart_from_other_files() {
        assert!(looks_like_svg(
            b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>"
        ));
        assert!(looks_like_svg(
            b"\xef\xbb\xbf\n  <?xml version=\"1.0\"?>\n<svg/>"
        ));
        assert!(looks_like_svg(b"<!-- made by hand --><svg/>"));
        assert!(!looks_like_svg(b"<html><body/></html>"));
        assert!(!looks_like_svg(b"GIF89a<svg"));
        assert!(!looks_like_svg(b""));
    }
}
