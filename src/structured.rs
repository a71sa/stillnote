use serde::{Deserialize, de::IgnoredAny};
use std::{ops::Range, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Syntax {
    Json,
    Xml,
}

impl Syntax {
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.eq_ignore_ascii_case("json") {
            Some(Self::Json)
        } else if ["xml", "svg", "xsl", "xslt", "xaml"]
            .iter()
            .any(|name| ext.eq_ignore_ascii_case(name))
        {
            Some(Self::Xml)
        } else {
            None
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Json => "JSON",
            Self::Xml => "XML",
        }
    }

    pub fn spans(self, text: &str) -> Vec<Span> {
        match self {
            Self::Json => json_tokens(text),
            Self::Xml => xml_tokens(text),
        }
    }

    pub fn format(self, text: &str) -> Result<String, String> {
        if text.len() > 4 * 1024 * 1024 {
            return Err("Formatting is available for documents up to 4 MiB.".into());
        }
        match self {
            Self::Json => format_json(text),
            Self::Xml => format_xml(text),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Token {
    Key,
    String,
    Literal,
    Markup,
    Comment,
}

pub struct Span {
    pub bytes: Range<usize>,
    pub token: Token,
}

fn span(bytes: Range<usize>, token: Token) -> Span {
    Span { bytes, token }
}

fn json_tokens(text: &str) -> Vec<Span> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut cursor = 0;
    while cursor < bytes.len() {
        let start = cursor;
        let kind = match bytes[cursor] {
            value if value.is_ascii_whitespace() => {
                cursor += 1;
                continue;
            }
            b'"' => {
                cursor += 1;
                while let Some(&byte) = bytes.get(cursor) {
                    cursor += 1;
                    if byte == b'"' {
                        break;
                    }
                    if byte == b'\\' && cursor < bytes.len() {
                        cursor += 1;
                    }
                }
                let next = bytes[cursor..]
                    .iter()
                    .find(|byte| !byte.is_ascii_whitespace());
                if next == Some(&b':') {
                    Token::Key
                } else {
                    Token::String
                }
            }
            b'-' | b'0'..=b'9' => {
                cursor += 1;
                while bytes
                    .get(cursor)
                    .is_some_and(|b| matches!(b, b'0'..=b'9' | b'e' | b'E' | b'.' | b'-' | b'+'))
                {
                    cursor += 1;
                }
                Token::Literal
            }
            b't' | b'f' | b'n' => {
                cursor += 1;
                while bytes.get(cursor).is_some_and(u8::is_ascii_alphabetic) {
                    cursor += 1;
                }
                Token::Literal
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                cursor += 1;
                Token::Markup
            }
            _ => {
                cursor += 1;
                continue;
            }
        };
        spans.push(span(start..cursor, kind));
    }
    spans
}

fn format_json(text: &str) -> Result<String, String> {
    // Check the grammar with serde, then reflow the original tokens. This keeps
    // property order, duplicate keys, escape sequences, and number spelling.
    let mut parser = serde_json::Deserializer::from_str(text);
    IgnoredAny::deserialize(&mut parser)
        .and_then(|_| parser.end())
        .map_err(|error| error.to_string())?;
    let tokens = json_tokens(text);
    let mut output = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut previous = "";
    for (index, token) in tokens.iter().enumerate() {
        let raw = &text[token.bytes.clone()];
        match raw {
            "{" | "[" => {
                if depth == 128 {
                    return Err("This JSON is nested too deeply to format.".into());
                }
                output.push_str(raw);
                depth += 1;
                let next = tokens.get(index + 1).map(|item| &text[item.bytes.clone()]);
                if !matches!(next, Some("}" | "]")) {
                    indent(&mut output, depth);
                }
            }
            "}" | "]" => {
                depth -= 1;
                if !matches!(previous, "{" | "[") {
                    indent(&mut output, depth);
                }
                output.push_str(raw);
            }
            "," => {
                output.push(',');
                indent(&mut output, depth);
            }
            ":" => output.push_str(": "),
            _ => output.push_str(raw),
        }
        previous = raw;
        if output.len() > 16 * 1024 * 1024 {
            return Err("The formatted document would exceed 16 MiB.".into());
        }
    }
    Ok(output)
}

fn indent(output: &mut String, depth: usize) {
    output.push('\n');
    output.extend(std::iter::repeat_n(' ', depth * 2));
}

fn tag_end(bytes: &[u8], start: usize) -> usize {
    let mut quote = None;
    for (index, &byte) in bytes.iter().enumerate().skip(start) {
        match quote {
            Some(mark) if mark == byte => quote = None,
            Some(_) => {}
            None if matches!(byte, b'\'' | b'"') => quote = Some(byte),
            None if byte == b'>' => return index + 1,
            _ => {}
        }
    }
    bytes.len()
}

fn xml_tokens(text: &str) -> Vec<Span> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut cursor = 0;
    while let Some(relative) = text[cursor..].find('<') {
        let start = cursor + relative;
        let rest = &text[start..];
        if let Some((prefix, suffix, kind)) = [
            ("<!--", "-->", Token::Comment),
            ("<![CDATA[", "]]>", Token::String),
            ("<?", "?>", Token::Comment),
        ]
        .into_iter()
        .find(|(prefix, _, _)| rest.starts_with(prefix))
        {
            cursor = rest[prefix.len()..]
                .find(suffix)
                .map_or(text.len(), |index| {
                    start + prefix.len() + index + suffix.len()
                });
            spans.push(span(start..cursor, kind));
            continue;
        }
        let end = tag_end(bytes, start + 1);
        let mut name_end = start + 1;
        if bytes.get(name_end) == Some(&b'/') {
            name_end += 1;
        }
        while name_end < end
            && !bytes[name_end].is_ascii_whitespace()
            && !matches!(bytes[name_end], b'>' | b'/')
        {
            name_end += 1;
        }
        spans.push(span(start..name_end, Token::Markup));
        let mut pos = name_end;
        while pos < end {
            let first = pos;
            let token = match bytes[pos] {
                ch if ch.is_ascii_whitespace() => {
                    pos += 1;
                    continue;
                }
                quote @ (b'\'' | b'"') => {
                    pos += 1;
                    while pos < end {
                        pos += 1;
                        if bytes[pos - 1] == quote {
                            break;
                        }
                    }
                    Token::String
                }
                b'=' | b'/' | b'>' => {
                    pos += 1;
                    Token::Markup
                }
                _ => {
                    pos += 1;
                    while pos < end
                        && !bytes[pos].is_ascii_whitespace()
                        && !matches!(bytes[pos], b'=' | b'/' | b'>' | b'\'' | b'"')
                    {
                        pos += 1;
                    }
                    Token::Key
                }
            };
            spans.push(span(first..pos, token));
        }
        cursor = end;
    }
    spans
}

fn format_xml(text: &str) -> Result<String, String> {
    let options = roxmltree::ParsingOptions {
        nodes_limit: 250_000,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options)
        .map_err(|error| error.to_string())?;
    const XML_SPACE: (&str, &str) = ("http://www.w3.org/XML/1998/namespace", "space");
    let mut changes = Vec::<(Range<usize>, usize)>::new();
    let mut preserve_until = 0;
    for element in document.descendants().filter(roxmltree::Node::is_element) {
        let source = element.range();
        if source.start < preserve_until {
            continue;
        }
        let has_literal_text = element
            .children()
            .any(|child| child.is_text() && !text[child.range()].bytes().all(xml_whitespace));
        if element.attribute(XML_SPACE) == Some("preserve") || has_literal_text {
            preserve_until = source.end;
            continue;
        }
        let mut children = element
            .children()
            .filter(|child| !child.is_text())
            .peekable();
        if children.peek().is_none() {
            continue;
        }
        let depth = element
            .ancestors()
            .filter(roxmltree::Node::is_element)
            .take(130)
            .count()
            - 1;
        if depth >= 129 {
            return Err("This XML is nested too deeply to format.".into());
        }
        let opening_end = tag_end(text.as_bytes(), source.start + 1);
        let Some(closing) = text[source.clone()].rfind("</").map(|i| source.start + i) else {
            continue;
        };
        let mut previous = opening_end;
        for child in children {
            let bounds = child.range();
            changes.push((previous..bounds.start, depth + 1));
            previous = bounds.end;
        }
        changes.push((previous..closing, depth));
    }
    let root = document.root_element().range();
    if let Some(declaration) = text
        .strip_prefix("<?xml")
        .and_then(|head| head.find("?>"))
        .map(|end| end + 7)
        && text[declaration..root.start].bytes().all(xml_whitespace)
    {
        changes.push((declaration..root.start, 0));
    }
    changes.sort_unstable_by_key(|(gap, _)| gap.start);
    let mut output = String::with_capacity(text.len());
    let mut previous = 0;
    for (gap, depth) in changes {
        if gap.start < previous
            || gap.end < gap.start
            || !text[gap.clone()].bytes().all(xml_whitespace)
        {
            continue;
        }
        output.push_str(&text[previous..gap.start]);
        indent(&mut output, depth);
        previous = gap.end;
        if output.len() > 16 * 1024 * 1024 {
            return Err("The formatted document would exceed 16 MiB.".into());
        }
    }
    output.push_str(&text[previous..]);
    Ok(output)
}

fn xml_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_keeps_order_duplicates_and_lexical_values() {
        let value = r#"{"z":2.0e+04,"a":"\u00aa","z":[{},true,null,"فارسی"]}"#;
        assert_eq!(
            Syntax::Json.format(value).unwrap(),
            "{\n  \"z\": 2.0e+04,\n  \"a\": \"\\u00aa\",\n  \"z\": [\n    {},\n    true,\n    null,\n    \"فارسی\"\n  ]\n}"
        );
        assert!(Syntax::Json.format("{\"a\": }").is_err());
    }

    #[test]
    fn xml_reflows_markup_and_preserves_literal_and_mixed_content() {
        let sample = r#"<?xml version="1.0"?><root><a b="1 > 0"><item/></a><p>A <b>form</b> word.</p><x xml:space="preserve"><z/><q/></x><![CDATA[ ]]></root>"#;
        let formatted = Syntax::Xml.format(sample).unwrap();
        assert_eq!(formatted, sample.replace("?><", "?>\n<"));
        let elements = "<root><a><item/></a><!-- label --><b/></root>";
        assert_eq!(
            Syntax::Xml.format(elements).unwrap(),
            "<root>\n  <a>\n    <item/>\n  </a>\n  <!-- label -->\n  <b/>\n</root>"
        );
        assert!(Syntax::Xml.format("<a><b></a>").is_err());
        assert!(
            Syntax::Xml
                .format("<!DOCTYPE a SYSTEM 'test'><a/>")
                .is_err()
        );
    }
}
